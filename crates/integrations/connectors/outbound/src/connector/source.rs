//! The connector as a source: connection rows point to grants whose tokens
//! and status live in `connector_grants`.

use super::access::ConnectorAccess;
use super::apps::{app_of, connect_provider, mcp_servers, surfaces, surfaces_of};
use super::connection::{ConnectorApp, GrantConnection};
use super::flows::{Flow, Flows};
use super::grants::{GrantStatus, StoredGrant};
use crate::app_directory::connector::{ConnectorAppCatalog, ConnectorCatalogApp};
use crate::connector_connections::{ConnectionRow, ConnectionsRepo, Revocation};
use connector_client::wire::{
    ConnectionDetail, GrantAction, OAuthErrorCode, Provider as ConnectorProvider,
};
use connector_client::{
    AuthorizationRequest, Error as ClientError, GrantId, Pkce, Secret, random_state,
};
use connectors_core::catalog;
use connectors_core::models::{
    ConnectRedirect, ConnectStep, ConnectorId, ConnectorKey, Surfaces, VendorRevocation,
};
use connectors_core::ports::{
    ApiConnection, GrantState, Source, SourceConnection, SourceKind, SourceRefusal,
};
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use rootcause::Report;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use upstream_error::{UpstreamError, UpstreamFailure};

#[cfg(test)]
mod test;

fn refusal(refusal: SourceRefusal) -> Report {
    Report::new(refusal).into_dynamic()
}

/// How users are told the connector is down: "… is temporarily unavailable.
/// Try again in a few minutes."
const CONNECT_SERVICE: &str = "The app connection service";

/// [`connect_failure`] of a connector call's own error.
pub(crate) fn client_failure(error: ClientError) -> Report {
    connect_failure(Report::new(error).into_dynamic())
}

/// A connect that failed on a connector call, as what it means to the user:
/// an outage while the connector is down or pacing Macro, a fresh connect
/// when the user's consent was declined or went stale, and Macro's own
/// settings when the connector refused how it was asked. Anything else stays
/// as it was.
fn connect_failure(report: Report) -> Report {
    enum Meaning {
        Outage(UpstreamFailure),
        ConnectAgain,
        Misconfigured,
    }
    let meaning = report
        .iter_reports()
        .find_map(|report| report.downcast_current_context::<ClientError>())
        .and_then(|error| match error {
            ClientError::Unavailable => Some(Meaning::Outage(UpstreamFailure::Unavailable)),
            ClientError::RateLimited { retry_after_secs } => {
                Some(Meaning::Outage(UpstreamFailure::RateLimited {
                    retry_after: Some(Duration::from_secs(*retry_after_secs)),
                }))
            }
            ClientError::OAuth(OAuthErrorCode::InvalidGrant | OAuthErrorCode::AccessDenied) => {
                Some(Meaning::ConnectAgain)
            }
            ClientError::OAuth(_) | ClientError::Invalid(_) => Some(Meaning::Misconfigured),
            ClientError::NotFound
            | ClientError::NeedsReauth
            | ClientError::MissingScope { .. }
            | ClientError::InvalidToken => None,
        });
    match meaning {
        Some(Meaning::Outage(failure)) => report
            .context(UpstreamError {
                service: CONNECT_SERVICE,
                failure,
            })
            .into_dynamic(),
        Some(Meaning::ConnectAgain) => report
            .context(SourceRefusal::RefusedConnect(
                "the consent was declined or expired".into(),
            ))
            .into_dynamic(),
        Some(Meaning::Misconfigured) => report.context(SourceRefusal::Misconfigured).into_dynamic(),
        None => report,
    }
}

/// The catalog app a key names, or the refusal for a server added by URL.
fn app_of_key(key: &ConnectorKey) -> Result<&ConnectorId, Report> {
    match key {
        ConnectorKey::App(app) => Ok(app),
        ConnectorKey::Server(_) => Err(refusal(SourceRefusal::Unsupported(key.clone()))),
    }
}

/// The connector as a [`Source`].
pub(crate) struct ConnectorSource {
    access: Arc<ConnectorAccess>,
    repo: ConnectionsRepo,
    flows: Arc<dyn Flows>,
}

impl ConnectorSource {
    pub(crate) fn new(
        access: Arc<ConnectorAccess>,
        repo: ConnectionsRepo,
        flows: Arc<dyn Flows>,
    ) -> Self {
        Self {
            access,
            repo,
            flows,
        }
    }

    /// The catalog, or none when it can't be read: a connection's surface
    /// is then read from its provider's id, so an outage hides nothing.
    async fn providers_or_none(&self) -> Arc<Vec<ConnectorProvider>> {
        self.access
            .providers()
            .await
            .inspect_err(
                |error| tracing::warn!(error = ?error, "could not read the connector's catalog"),
            )
            .unwrap_or_default()
    }

    fn connection(
        &self,
        row: ConnectionRow,
        grant: Option<&StoredGrant>,
        catalog: &[ConnectorProvider],
    ) -> Result<SourceConnection<McpServer>, Report> {
        let app = ConnectorId::parse(&row.provider_id).map_err(Report::new)?;
        let key = ConnectorKey::App(app);
        // A surviving row with no grant needs reconnecting.
        let mcp_servers = grant
            .map(|grant| mcp_servers(&grant.provider_id, catalog))
            .unwrap_or_default();
        let provider = grant
            .map(|grant| grant.provider_id.clone())
            .unwrap_or_default();
        let (grant_state, provided) = match grant {
            Some(grant) => (
                match grant.status {
                    GrantStatus::Active if grant.wants_step_up => GrantState::NeedsScope,
                    GrantStatus::Active => GrantState::Working,
                    GrantStatus::NeedsReauth => GrantState::Dead,
                },
                surfaces_of(&grant.provider_id, catalog),
            ),
            None => (GrantState::Dead, Surfaces::new(true, false)),
        };
        let grant_id = GrantId::parse(row.grant_id.clone()).map_err(Report::new)?;
        let app = Arc::new(ConnectorApp(Arc::new(GrantConnection::new(
            self.access.clone(),
            row.user.clone(),
            grant_id,
            key.clone(),
            provider,
            mcp_servers,
        ))));
        Ok(SourceConnection {
            source: SourceKind::ConnectV2,
            key,
            source_id: row.provider_id,
            name: row.server_name,
            enabled: row.enabled,
            grant: grant_state,
            mcp: provided.mcp().then(|| app.clone() as _),
            api: provided.api().then_some(app as Arc<dyn ApiConnection>),
        })
    }

    /// The grant a connect to `app` through `provider` acts on, and how:
    /// the user's grant that needs reauthorizing is replaced (a reconnect);
    /// a working grant gets the scopes calls were refused for merged in (a
    /// step-up), so the provider stays one connection and one grant.
    async fn grant_to_reconnect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        provider: &str,
    ) -> Result<Option<(GrantId, GrantAction, Vec<String>)>, Report> {
        let slugs = catalog::slugs_of(app);
        let ids: Vec<String> = self
            .repo
            .list(user)
            .await?
            .into_iter()
            .filter(|row| slugs.contains(&row.provider_id.as_str()))
            .map(|row| row.grant_id)
            .collect();
        if ids.is_empty() {
            return Ok(None);
        }
        let grants: Vec<StoredGrant> = self
            .access
            .grants()
            .of_user(user, &ids)
            .await?
            .into_iter()
            .filter(|grant| grant.provider_id == provider)
            .collect();
        if let Some(dead) = grants
            .iter()
            .find(|grant| grant.status == GrantStatus::NeedsReauth)
        {
            return Ok(Some((
                dead.grant_id.clone(),
                GrantAction::Replace,
                Vec::new(),
            )));
        }
        Ok(grants
            .into_iter()
            .next()
            .map(|grant| (grant.grant_id, GrantAction::Merge, grant.wanted_scopes)))
    }

    async fn remove_revoking(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        revocation: Revocation,
    ) -> Result<Option<VendorRevocation>, Report> {
        let app = app_of_key(key)?;
        let slugs = catalog::slugs_of(app);
        let mut outcome = None;
        for row in self
            .repo
            .list(user)
            .await?
            .iter()
            .filter(|row| slugs.contains(&row.provider_id.as_str()))
        {
            // Best effort, a grant the connector couldn't delete counts as
            // failed at the vendor and the row goes; required, it keeps the
            // rows and fails.
            let deleted = match self.access.delete_grant(&row.grant_id).await {
                Ok(deleted) => deleted,
                Err(error) => {
                    revocation.settle(Err(error), "connector_grant")?;
                    Some(VendorRevocation::Failed)
                }
            };
            outcome = outcome.max(deleted);
        }
        self.repo.delete(user, &slugs).await?;
        Ok(outcome)
    }
}

#[async_trait::async_trait]
impl Source<McpServer> for ConnectorSource {
    fn kind(&self) -> SourceKind {
        SourceKind::ConnectV2
    }

    #[tracing::instrument(name = "connector.connections", skip_all, fields(rows = tracing::field::Empty), err)]
    async fn connections(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<SourceConnection<McpServer>>, Report> {
        let rows = self.repo.list(user).await?;
        tracing::Span::current().record("rows", rows.len());
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<String> = rows.iter().map(|row| row.grant_id.clone()).collect();
        let grants: HashMap<String, StoredGrant> = self
            .access
            .grants()
            .of_user(user, &ids)
            .await?
            .into_iter()
            .map(|grant| (grant.grant_id.as_str().to_owned(), grant))
            .collect();
        let catalog = self.providers_or_none().await;
        // A malformed row must not fail every other connection.
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let grant = grants.get(&row.grant_id);
                self.connection(row, grant, &catalog)
                    .inspect_err(|error| tracing::warn!(error = ?error, "skipping a malformed connector row"))
                    .ok()
            })
            .collect())
    }

    #[tracing::instrument(name = "connector.supports", skip(self), fields(app = %app), err)]
    async fn supports(&self, app: &ConnectorId) -> Result<Option<Surfaces>, Report> {
        Ok(surfaces(app, &self.access.providers().await?))
    }

    #[tracing::instrument(name = "connector.provider_of", skip(self), fields(app = %app, provider = tracing::field::Empty), err)]
    async fn provider_of(&self, app: &ConnectorId) -> Result<Option<ConnectorId>, Report> {
        let catalog = self.access.providers().await?;
        let provider = catalog::provider_of_product(
            app,
            catalog
                .iter()
                .map(|provider| (provider.id.as_str(), provider.mcp.as_slice())),
        );
        if let Some(provider) = &provider {
            tracing::Span::current().record("provider", provider.as_str());
        }
        Ok(provider)
    }

    /// The app's holders, and with them a product's provider's (rule 10):
    /// `google_drive`'s include `google`'s. The catalog is read only when
    /// someone holds a provider the app could be a product of.
    #[tracing::instrument(skip(self), fields(app = %app, provider = tracing::field::Empty), err)]
    async fn holders(&self, app: &ConnectorId) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        let mut slugs = catalog::slugs_of(app);
        let candidates = catalog::product_provider_ids(app);
        let provider =
            match candidates.is_empty() || self.repo.holders(&candidates).await?.is_empty() {
                true => None,
                false => self.provider_of(app).await?,
            };
        if let Some(provider) = &provider {
            tracing::Span::current().record("provider", provider.as_str());
            slugs.push(provider.as_str());
        }
        self.repo.holders(&slugs).await
    }

    /// Push the authorization request (PAR, PKCE), keep the flow under its
    /// `state`, and send the browser to the connector's authorize page.
    #[tracing::instrument(name = "connector.start_connect", skip(self, user), fields(key = %key, provider = tracing::field::Empty, reconnect = tracing::field::Empty, action = tracing::field::Empty), err)]
    async fn start_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<ConnectStep, Report> {
        let app = app_of_key(key)?;
        let catalog = self.access.providers().await.map_err(connect_failure)?;
        let provider = connect_provider(app, &catalog)
            .ok_or_else(|| refusal(SourceRefusal::Unsupported(key.clone())))?;
        tracing::Span::current().record("provider", provider.id.as_str());

        let client = self.access.client().await.map_err(connect_failure)?;
        let state = random_state();
        let pkce = Pkce::generate();
        // Reconnecting a grant that needs reauthorizing replaces it, and
        // connecting again over a working grant steps it up (the scopes
        // calls were refused for, merged in): either way the connector keeps
        // the grant's id. A first connect asks for a fresh grant.
        let held = self.grant_to_reconnect(user, app, &provider.id).await?;
        let mut detail = ConnectionDetail::provider(provider.id.clone());
        if let Some((_, GrantAction::Merge, wanted)) = &held {
            detail.scopes = wanted.clone();
        }
        let details = [detail];
        let fresh_details = [ConnectionDetail::provider(provider.id.clone())];
        fn request<'a>(
            redirect_uri: &'a url::Url,
            state: &'a Secret,
            challenge: &'a str,
            details: &'a [ConnectionDetail],
            grant: Option<(&'a GrantId, GrantAction)>,
        ) -> AuthorizationRequest<'a> {
            AuthorizationRequest {
                redirect_uri,
                state,
                code_challenge: challenge,
                authorization_details: details,
                grant,
            }
        }
        let redirect_uri = &self.access.config().redirect_uri;
        let mut replacing = None;
        let mut pushed = None;
        if let Some((grant_id, action, _)) = &held {
            tracing::Span::current().record("action", action.as_str());
            match client
                .push_authorization_request(&request(
                    redirect_uri,
                    &state,
                    &pkce.challenge,
                    &details,
                    Some((grant_id, *action)),
                ))
                .await
            {
                Ok(answer) => {
                    pushed = Some(answer);
                    replacing = Some(grant_id.clone());
                }
                // The connector no longer takes the grant: ask for a fresh one,
                // leaving the old grant as it is.
                Err(ClientError::OAuth(OAuthErrorCode::InvalidGrantId)) => {
                    tracing::info!(
                        "the connector no longer takes the grant to reconnect; asking for a new one"
                    );
                }
                Err(error) => return Err(client_failure(error)),
            }
        }
        let pushed = match pushed {
            Some(pushed) => pushed,
            None => client
                .push_authorization_request(&request(
                    redirect_uri,
                    &state,
                    &pkce.challenge,
                    &fresh_details,
                    None,
                ))
                .await
                .map_err(client_failure)?,
        };
        tracing::Span::current().record("reconnect", replacing.is_some());
        self.flows
            .save(
                &state,
                &Flow {
                    user: user.as_ref().to_owned(),
                    app: app.as_str().to_owned(),
                    provider: provider.id.clone(),
                    verifier: pkce.verifier.expose().to_owned(),
                    replacing: replacing.map(|grant| grant.as_str().to_owned()),
                },
            )
            .await?;
        let mut url = client.authorize_url(&pushed.request_uri);
        if let Some(origin) = &self.access.config().authorize_origin {
            url = origin
                .join(&url[url::Position::BeforePath..])
                .map_err(|error| Report::new(error).into_dynamic())?;
        }
        Ok(ConnectStep::OpenUrl(url))
    }

    async fn redirect_account(
        &self,
        state: &str,
    ) -> Result<Option<MacroUserIdStr<'static>>, Report> {
        self.flows
            .peek(state)
            .await?
            .map(|flow| flow.user())
            .transpose()
    }

    /// Redeem the code (RFC 9207's `iss` checked first), keep the grant's
    /// sealed refresh token, and store the app row without deleting other grants.
    #[tracing::instrument(name = "connector.finish_connect", skip_all, fields(app = tracing::field::Empty, grant_id = tracing::field::Empty), err)]
    async fn finish_redirect(
        &self,
        user: &MacroUserIdStr<'static>,
        redirect: &ConnectRedirect,
    ) -> Result<ConnectorId, Report> {
        let flow = self
            .flows
            .take(&redirect.state)
            .await?
            .filter(|flow| flow.user == user.as_ref())
            .ok_or_else(|| refusal(SourceRefusal::UnknownConnect))?;
        let app = ConnectorId::parse(&flow.app).map_err(Report::new)?;
        tracing::Span::current().record("app", app.as_str());
        let client = self.access.client().await.map_err(connect_failure)?;
        if redirect.iss.as_deref() != Some(client.issuer()) {
            return Err(refusal(SourceRefusal::RefusedConnect(
                "the redirect names another issuer".into(),
            )));
        }
        if let Some(error) = &redirect.error {
            return Err(refusal(SourceRefusal::RefusedConnect(error.clone())));
        }
        let code = redirect
            .code
            .as_deref()
            .ok_or_else(|| refusal(SourceRefusal::RefusedConnect("no code".into())))?;

        let answer = client
            .exchange_code(
                &Secret::new(code),
                &Secret::new(flow.verifier.as_str()),
                &self.access.config().redirect_uri,
            )
            .await;
        let answer = match answer {
            Ok(answer) => answer,
            // The user consented as another vendor account than the grant a
            // reconnect replaces. That grant is left untouched: it is still
            // theirs, and still needs reauthorizing.
            Err(ClientError::OAuth(OAuthErrorCode::InvalidGrantId)) => {
                return Err(refusal(SourceRefusal::RefusedConnect(
                    "you signed in as a different account than the one this connection was made with; reconnect with that account, or disconnect it first to use another"
                        .into(),
                )));
            }
            Err(error) => return Err(client_failure(error)),
        };
        let grant_id = answer
            .grant_id
            .clone()
            .ok_or_else(|| rootcause::report!("the token answer names no grant"))?;
        tracing::Span::current().record("grant_id", grant_id.as_str());
        let refresh_token = answer
            .refresh_token
            .clone()
            .ok_or_else(|| rootcause::report!("the token answer has no refresh token"))?;
        self.access
            .grants()
            .put(user, &grant_id, &flow.provider, &refresh_token)
            .await?;
        self.access.hold(&grant_id, &answer);

        let name = self
            .providers_or_none()
            .await
            .iter()
            .find(|provider| provider.id == flow.provider)
            .map_or_else(|| app.as_str().to_owned(), |provider| provider.name.clone());
        let row = ConnectionRow {
            user: user.clone(),
            provider_id: app.as_str().to_owned(),
            server_name: name,
            grant_id: grant_id.as_str().to_owned(),
            enabled: true,
        };
        self.repo.put(&row).await?;
        Ok(app)
    }

    /// The connection the redirect recorded, once its grant is active; until
    /// then not found, so the web keeps polling while consent is open.
    #[tracing::instrument(name = "connector.complete_connect", skip(self, user), fields(app = %app), err)]
    async fn complete_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<SourceConnection<McpServer>, Report> {
        let key = ConnectorKey::App(app.clone());
        self.connections(user)
            .await?
            .into_iter()
            .find(|connection| connection.key == key && connection.grant == GrantState::Working)
            .ok_or_else(|| refusal(SourceRefusal::NotFound(key)))
    }

    #[tracing::instrument(skip(self, user), fields(key = %key), err)]
    async fn set_enabled(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        enabled: bool,
    ) -> Result<(), Report> {
        let app = app_of_key(key)?;
        let changed = self
            .repo
            .set_enabled(user, &catalog::slugs_of(app), enabled)
            .await?;
        if changed == 0 {
            return Err(refusal(SourceRefusal::NotFound(key.clone())));
        }
        Ok(())
    }

    #[tracing::instrument(skip(self, user, name), fields(key = %key), err)]
    async fn rename(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        name: &str,
    ) -> Result<(), Report> {
        let app = app_of_key(key)?;
        let changed = self
            .repo
            .rename(user, &catalog::slugs_of(app), name)
            .await?;
        if changed == 0 {
            return Err(refusal(SourceRefusal::NotFound(key.clone())));
        }
        Ok(())
    }

    /// Delete the grants at the connector, then the rows. Deleting there is
    /// best effort, so a failure never strands the row.
    #[tracing::instrument(skip(self, user), fields(key = %key), err)]
    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<(), Report> {
        self.remove_revoking(user, key, Revocation::BestEffort)
            .await
            .map(|_| ())
    }

    /// As `remove`, answering what the connector did at the vendor.
    #[tracing::instrument(skip(self, user), fields(key = %key), err)]
    async fn remove_reporting(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<Option<VendorRevocation>, Report> {
        self.remove_revoking(user, key, Revocation::BestEffort)
            .await
    }

    /// As `remove`, but a failed deletion at the connector keeps the rows.
    #[tracing::instrument(skip(self, user), fields(key = %key), err)]
    async fn close(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<(), Report> {
        self.remove_revoking(user, key, Revocation::Required)
            .await
            .map(|_| ())
    }
}

/// What a provider's grant reaches, as the catalog names it: each of its
/// MCP servers by display name (Google's `drive`, `docs`, `sheets` as
/// Drive, Docs, Sheets) when it lists several; none for a provider that is
/// one product, whose name already says it.
fn product_names(servers: &[String]) -> Vec<String> {
    match servers.len() {
        0 | 1 => Vec::new(),
        _ => servers
            .iter()
            .map(|server| catalog::product_name(server))
            .collect(),
    }
}

/// The apps the connector serves, for the catalog of a user on ConnectV2:
/// one per provider, whatever products its client covers.
pub(crate) struct ConnectorCatalog(pub(crate) Arc<ConnectorAccess>);

#[async_trait::async_trait]
impl ConnectorAppCatalog for ConnectorCatalog {
    async fn apps(&self) -> Result<Vec<ConnectorCatalogApp>, Report> {
        let providers = self.0.providers().await?;
        let mut apps: Vec<ConnectorCatalogApp> = Vec::new();
        for provider in providers.iter() {
            let Some(app) = app_of(&provider.id) else {
                continue;
            };
            apps.push(ConnectorCatalogApp {
                ids: vec![app],
                name: provider.name.clone(),
                description: None,
                icon_url: provider.icon_url.as_ref().map(ToString::to_string),
                products: product_names(&provider.mcp),
                surfaces: surfaces_of(&provider.id, &providers),
            });
        }
        Ok(apps)
    }
}
