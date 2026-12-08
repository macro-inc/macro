//! The connector as a [`Source`]: rows with `provider = 'connect'` in
//! `pipedream_mcp_connections`, each naming one of Macro's grants at the
//! connector (`account_id`), whose refresh token and status live in
//! `connector_grants`.

use super::access::ConnectorAccess;
use super::apps::{api_mcp_server, app_of, connect_provider, surfaces, surfaces_of};
use super::connection::{ConnectorApp, GrantConnection};
use super::flows::{Flow, Flows};
use super::grants::{GrantStatus, StoredGrant};
use crate::hosted_connections::{
    Grant, HostedRepo, HostedRow, Provider, Revocation, RevokeGrant, revoke_replaced,
};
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

#[cfg(test)]
mod test;

fn refusal(refusal: SourceRefusal) -> Report {
    Report::new(refusal).into_dynamic()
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
    repo: HostedRepo,
    flows: Arc<dyn Flows>,
    /// Revokes a Pipedream grant a connector connection replaced; `None`
    /// where Pipedream is not configured.
    pipedream_grants: Option<Arc<dyn RevokeGrant>>,
}

impl ConnectorSource {
    pub(crate) fn new(
        access: Arc<ConnectorAccess>,
        repo: HostedRepo,
        flows: Arc<dyn Flows>,
        pipedream_grants: Option<Arc<dyn RevokeGrant>>,
    ) -> Self {
        Self {
            access,
            repo,
            flows,
            pipedream_grants,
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
        row: HostedRow,
        grant: Option<&StoredGrant>,
        catalog: &[ConnectorProvider],
    ) -> Result<SourceConnection<McpServer>, Report> {
        let app = ConnectorId::parse(&row.app_slug).map_err(Report::new)?;
        let key = ConnectorKey::App(app);
        // A row with no grant here is an old Macro Connect connection.
        let mcp_server = grant.and_then(|grant| api_mcp_server(&grant.provider_id, catalog));
        let (grant_state, provided) = match grant {
            Some(grant) => (
                match grant.status {
                    GrantStatus::Active => GrantState::Working,
                    GrantStatus::NeedsReauth => GrantState::Dead,
                },
                surfaces_of(&grant.provider_id, catalog),
            ),
            None => (GrantState::Dead, Surfaces::new(true, false)),
        };
        let grant_id = GrantId::parse(row.account_id.clone()).map_err(Report::new)?;
        let app = Arc::new(ConnectorApp(Arc::new(GrantConnection::new(
            self.access.clone(),
            row.user.clone(),
            grant_id,
            key.clone(),
            mcp_server,
        ))));
        Ok(SourceConnection {
            source: SourceKind::Connect,
            key,
            source_id: row.app_slug,
            name: row.server_name,
            enabled: row.enabled,
            grant: grant_state,
            mcp: provided.mcp().then(|| app.clone() as _),
            api: provided.api().then_some(app as Arc<dyn ApiConnection>),
        })
    }

    /// The grant the user holds for `app` through `provider`, if any.
    async fn held_grant(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        provider: &str,
    ) -> Result<Option<GrantId>, Report> {
        let slugs = catalog::slugs_of(app);
        let ids: Vec<String> = self
            .repo
            .list(user)
            .await?
            .into_iter()
            .filter(|row| slugs.contains(&row.app_slug.as_str()))
            .map(|row| row.account_id)
            .collect();
        if ids.is_empty() {
            return Ok(None);
        }
        Ok(self
            .access
            .grants()
            .of_user(user, &ids)
            .await?
            .into_iter()
            .find(|grant| grant.provider_id == provider)
            .map(|grant| grant.grant_id))
    }

    /// Delete a grant a reconnect gave up on, best effort: an abandoned
    /// grant left behind only costs the connector a row.
    async fn abandon(&self, grant_id: &GrantId) {
        let _ = self
            .access
            .delete_grant(grant_id.as_str())
            .await
            .inspect_err(
                |error| tracing::warn!(error = ?error, "could not delete an abandoned grant"),
            );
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
            .filter(|row| slugs.contains(&row.app_slug.as_str()))
        {
            // Best effort, a grant the connector couldn't delete counts as
            // failed at the vendor and the row goes; required, it keeps the
            // rows and fails.
            let deleted = match self.access.delete_grant(&row.account_id).await {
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
        SourceKind::Connect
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
        let ids: Vec<String> = rows.iter().map(|row| row.account_id.clone()).collect();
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
                let grant = grants.get(&row.account_id);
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

    #[tracing::instrument(skip(self), fields(app = %app), err)]
    async fn holders(&self, app: &ConnectorId) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        self.repo.holders(&catalog::slugs_of(app)).await
    }

    /// Push the authorization request (PAR, PKCE), keep the flow under its
    /// `state`, and send the browser to the connector's authorize page.
    #[tracing::instrument(name = "connector.start_connect", skip(self, user), fields(key = %key, provider = tracing::field::Empty, reconnect = tracing::field::Empty), err)]
    async fn start_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<ConnectStep, Report> {
        let app = app_of_key(key)?;
        let catalog = self.access.providers().await?;
        let provider = connect_provider(app, &catalog)
            .ok_or_else(|| refusal(SourceRefusal::Unsupported(key.clone())))?;
        tracing::Span::current().record("provider", provider.id.as_str());

        let client = self.access.client().await?;
        let state = random_state();
        let pkce = Pkce::generate();
        // A reconnect replaces the grant the user already holds for the app
        // through this provider, so the connector keeps its id.
        let held = self.held_grant(user, app, &provider.id).await?;
        let details = [ConnectionDetail::provider(provider.id.clone())];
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
        if let Some(grant_id) = &held {
            match client
                .push_authorization_request(&request(
                    redirect_uri,
                    &state,
                    &pkce.challenge,
                    &details,
                    Some((grant_id, GrantAction::Replace)),
                ))
                .await
            {
                Ok(answer) => {
                    pushed = Some(answer);
                    replacing = Some(grant_id.clone());
                }
                // The connector no longer takes the grant: a fresh one, and
                // the abandoned one goes.
                Err(ClientError::OAuth(OAuthErrorCode::InvalidGrantId)) => {
                    tracing::info!(
                        "the connector no longer takes the held grant; asking for a new one"
                    );
                    self.abandon(grant_id).await;
                }
                Err(error) => return Err(Report::new(error).into_dynamic()),
            }
        }
        let pushed = match pushed {
            Some(pushed) => pushed,
            None => client
                .push_authorization_request(&request(
                    redirect_uri,
                    &state,
                    &pkce.challenge,
                    &details,
                    None,
                ))
                .await
                .map_err(|error| Report::new(error).into_dynamic())?,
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
    /// sealed refresh token, and store the row for the app, replacing (and
    /// revoking) whatever the user held for it.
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
        let client = self.access.client().await?;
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
            // reconnect replaces: that grant is abandoned, and connecting
            // again asks for a fresh one.
            Err(ClientError::OAuth(OAuthErrorCode::InvalidGrantId)) => {
                if let Some(abandoned) = flow
                    .replacing
                    .as_deref()
                    .and_then(|id| GrantId::parse(id.to_owned()).ok())
                {
                    self.abandon(&abandoned).await;
                }
                return Err(refusal(SourceRefusal::RefusedConnect(
                    "that is a different account than the one connected before; connect again to use it"
                        .into(),
                )));
            }
            Err(error) => return Err(Report::new(error).into_dynamic()),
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
        let row = HostedRow {
            user: user.clone(),
            app_slug: app.as_str().to_owned(),
            server_name: name,
            account_id: grant_id.as_str().to_owned(),
            enabled: true,
        };
        let replaced = self.repo.replace(&row, &catalog::slugs_of(&app)).await?;
        let kept = Grant {
            provider: Provider::Connect,
            account_id: row.account_id.clone(),
        };
        revoke_replaced(user, &kept, replaced, |provider| match provider {
            Provider::Connect => Some(self.access.clone() as Arc<dyn RevokeGrant>),
            Provider::Pipedream => self.pipedream_grants.clone(),
        })
        .await;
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

/// The apps the connector serves, for the native catalog.
pub(crate) struct ConnectorCatalog(pub(crate) Arc<ConnectorAccess>);

#[async_trait::async_trait]
impl crate::app_directory::native::ConnectCatalog for ConnectorCatalog {
    async fn apps(&self) -> Result<Vec<crate::app_directory::native::ConnectCatalogApp>, Report> {
        let providers = self.0.providers().await?;
        let mut apps: Vec<crate::app_directory::native::ConnectCatalogApp> = Vec::new();
        for provider in providers.iter() {
            let Some(app) = app_of(&provider.id) else {
                continue;
            };
            // One entry per app, named by the provider a connect goes through.
            if connect_provider(&app, &providers).is_none_or(|chosen| chosen.id != provider.id) {
                continue;
            }
            apps.push(crate::app_directory::native::ConnectCatalogApp {
                ids: vec![app],
                replaces_hosted: false,
                name: provider.name.clone(),
                description: None,
                icon_url: provider.icon_url.as_ref().map(ToString::to_string),
            });
        }
        Ok(apps)
    }
}
