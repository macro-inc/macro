//! Macro's standing with the connector: the client (discovered once, on
//! first use), the client-credentials tokens for its catalog and Grant
//! Management, each grant's access token (refreshed from its sealed refresh
//! token), and the provider catalog.

use super::ConnectorConfig;
use super::grants::{GrantStatus, GrantsRepo};
use connector_client::wire::{OAuthErrorCode, Provider, TokenResponse, VendorRevoke};
use connector_client::{
    CATALOG_SCOPE, ClientOptions, ConnectorClient, Error as ClientError, GRANT_MANAGEMENT_SCOPE,
    GrantId, Secret,
};
use connectors_core::models::VendorRevocation;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A token is used only while this much of its life is left.
const EARLY: Duration = Duration::from_secs(30);

/// How long the provider catalog is reused.
const CATALOG_TTL: Duration = Duration::from_secs(300);

/// Why a grant's access token could not be had.
#[derive(Debug, thiserror::Error)]
pub(crate) enum GrantTokenError {
    /// Macro holds no such grant for the user.
    #[error("no such grant")]
    NotHeld,
    /// The connector refused the refresh: the user must reconnect.
    #[error("the grant must be authorized again")]
    NeedsReauth,
}

/// A token and when it stops being used.
struct Held {
    token: Secret,
    until: Instant,
}

impl Held {
    fn from(answer: &TokenResponse) -> Self {
        Self {
            token: answer.access_token.clone(),
            until: Instant::now() + Duration::from_secs(answer.expires_in).saturating_sub(EARLY),
        }
    }

    fn live(&self) -> Option<Secret> {
        (Instant::now() < self.until).then(|| self.token.clone())
    }
}

/// See the [module docs](self).
pub(crate) struct ConnectorAccess {
    config: ConnectorConfig,
    client: tokio::sync::OnceCell<ConnectorClient>,
    service_tokens: Mutex<HashMap<&'static str, Held>>,
    grant_tokens: Mutex<HashMap<String, Held>>,
    catalog: tokio::sync::Mutex<Option<(Instant, Arc<Vec<Provider>>)>>,
    grants: GrantsRepo,
    /// Follows vendors' redirects for Macro's own API calls.
    redirects: Arc<super::VendorRedirects>,
}

fn client_error(error: ClientError) -> Report {
    Report::new(error).into_dynamic()
}

impl ConnectorAccess {
    /// Access over `config` and `grants`, following vendor redirects under
    /// `redirects`.
    pub(crate) fn new(
        config: ConnectorConfig,
        grants: GrantsRepo,
        redirects: super::VendorRedirects,
    ) -> Self {
        Self {
            config,
            client: tokio::sync::OnceCell::new(),
            service_tokens: Mutex::new(HashMap::new()),
            grant_tokens: Mutex::new(HashMap::new()),
            catalog: tokio::sync::Mutex::new(None),
            grants,
            redirects: Arc::new(redirects),
        }
    }

    pub(crate) fn redirects(&self) -> &super::VendorRedirects {
        &self.redirects
    }

    pub(crate) fn config(&self) -> &ConnectorConfig {
        &self.config
    }

    pub(crate) fn grants(&self) -> &GrantsRepo {
        &self.grants
    }

    /// The client, discovering the connector's metadata on first use. A
    /// failed discovery is tried again on the next call.
    pub(crate) async fn client(&self) -> Result<&ConnectorClient, Report> {
        self.client
            .get_or_try_init(|| async {
                let metadata_url = self
                    .config
                    .api_url
                    .join(".well-known/oauth-authorization-server")
                    .map_err(Report::new)?;
                ConnectorClient::discover(
                    self.config.issuer.as_str().trim_end_matches('/'),
                    Some(metadata_url),
                    &self.config.client_id,
                    self.config.signer.clone(),
                    ClientOptions::default(),
                )
                .await
                .map_err(client_error)
            })
            .await
    }

    /// A client-credentials token for `scope`.
    async fn service_token(&self, scope: &'static str) -> Result<Secret, Report> {
        if let Some(token) = self
            .service_tokens
            .lock()
            .ok()
            .and_then(|held| held.get(scope).and_then(Held::live))
        {
            return Ok(token);
        }
        let answer = self
            .client()
            .await?
            .client_credentials(scope)
            .await
            .map_err(client_error)?;
        if let Ok(mut held) = self.service_tokens.lock() {
            held.insert(scope, Held::from(&answer));
        }
        Ok(answer.access_token)
    }

    /// One real signed login: a client-credentials token for the catalog,
    /// signed with Macro's client key (a fresh one each time, not the
    /// cached token).
    pub(crate) async fn check_login(&self) -> Result<(), Report> {
        self.client()
            .await?
            .client_credentials(CATALOG_SCOPE)
            .await
            .map(|_| ())
            .map_err(client_error)
    }

    /// Every provider the connector lists, read at most once per
    /// [`CATALOG_TTL`]. A failed read is not kept.
    #[tracing::instrument(name = "connector.providers", skip_all, fields(cached = tracing::field::Empty), err)]
    pub(crate) async fn providers(&self) -> Result<Arc<Vec<Provider>>, Report> {
        let mut cached = self.catalog.lock().await;
        if let Some((read_at, providers)) = cached.as_ref()
            && read_at.elapsed() < CATALOG_TTL
        {
            tracing::Span::current().record("cached", true);
            return Ok(providers.clone());
        }
        tracing::Span::current().record("cached", false);
        let token = self.service_token(CATALOG_SCOPE).await?;
        let providers = Arc::new(
            self.client()
                .await?
                .providers(&token)
                .await
                .map_err(client_error)?,
        );
        *cached = Some((Instant::now(), providers.clone()));
        Ok(providers)
    }

    /// Keep the access token a code exchange answered with.
    pub(crate) fn hold(&self, grant_id: &GrantId, answer: &TokenResponse) {
        if let Ok(mut held) = self.grant_tokens.lock() {
            held.insert(grant_id.as_str().to_owned(), Held::from(answer));
        }
    }

    /// Stop using the grant's access token (the connector refused it).
    pub(crate) fn drop_token(&self, grant_id: &GrantId) {
        if let Ok(mut held) = self.grant_tokens.lock() {
            held.remove(grant_id.as_str());
        }
    }

    /// An access token for the user's grant, refreshed when none is live.
    /// A refused refresh marks the grant as needing reauthorization.
    #[tracing::instrument(name = "connector.grant_token", skip(self, user), fields(grant_id = %grant_id, refreshed = tracing::field::Empty), err)]
    pub(crate) async fn grant_token(
        &self,
        user: &MacroUserIdStr<'static>,
        grant_id: &GrantId,
    ) -> Result<Secret, Report> {
        if let Some(token) = self
            .grant_tokens
            .lock()
            .ok()
            .and_then(|held| held.get(grant_id.as_str()).and_then(Held::live))
        {
            tracing::Span::current().record("refreshed", false);
            return Ok(token);
        }
        tracing::Span::current().record("refreshed", true);
        let refresh_token = self
            .grants
            .refresh_token(user, grant_id)
            .await?
            .ok_or_else(|| Report::new(GrantTokenError::NotHeld).into_dynamic())?;
        let answer = match self.client().await?.refresh(&refresh_token).await {
            Ok(answer) => answer,
            Err(ClientError::OAuth(OAuthErrorCode::InvalidGrant) | ClientError::NeedsReauth) => {
                self.grants
                    .set_status(grant_id, GrantStatus::NeedsReauth, None)
                    .await?;
                return Err(Report::new(GrantTokenError::NeedsReauth).into_dynamic());
            }
            Err(error) => return Err(client_error(error)),
        };
        if let Some(rotated) = &answer.refresh_token {
            self.grants.rotate(user, grant_id, rotated).await?;
        }
        self.hold(grant_id, &answer);
        Ok(answer.access_token)
    }
}

impl ConnectorAccess {
    /// The grant's status at the connector (Grant Management), `None` for a
    /// grant it no longer has.
    #[tracing::instrument(name = "connector.grant_status", skip(self), err)]
    pub(crate) async fn grant_status(
        &self,
        grant_id: &GrantId,
    ) -> Result<Option<GrantStatus>, Report> {
        let token = self.service_token(GRANT_MANAGEMENT_SCOPE).await?;
        match self.client().await?.grant(&token, grant_id).await {
            Ok(grant) => Ok(Some(match grant.status {
                connector_client::wire::GrantStatus::Active => GrantStatus::Active,
                connector_client::wire::GrantStatus::NeedsReauth => GrantStatus::NeedsReauth,
            })),
            Err(ClientError::NotFound) => Ok(None),
            Err(error) => Err(client_error(error)),
        }
    }

    /// Delete the grant at the connector (Grant Management), then Macro's
    /// copy, and answer what the connector did at the vendor. An invalid grant
    /// id or a grant the connector no longer has is already gone: `None`.
    #[tracing::instrument(name = "connector.delete_grant", skip(self), fields(vendor_revoke = tracing::field::Empty), err)]
    pub(crate) async fn delete_grant(
        &self,
        account_id: &str,
    ) -> Result<Option<VendorRevocation>, Report> {
        let Ok(grant_id) = GrantId::parse(account_id) else {
            return Ok(None);
        };
        let token = self.service_token(GRANT_MANAGEMENT_SCOPE).await?;
        let outcome = match self.client().await?.delete_grant(&token, &grant_id).await {
            Ok(VendorRevoke::Revoked) => Some(VendorRevocation::Revoked),
            Ok(VendorRevoke::NotRevocable) => Some(VendorRevocation::NotRevocable),
            Ok(VendorRevoke::Failed) => Some(VendorRevocation::Failed),
            Err(ClientError::NotFound) => None,
            Err(error) => return Err(client_error(error)),
        };
        tracing::Span::current().record("vendor_revoke", tracing::field::debug(&outcome));
        self.drop_token(&grant_id);
        self.grants.delete(&grant_id).await?;
        Ok(outcome)
    }
}
