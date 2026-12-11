//! The connector as a source: connection rows point to grants whose tokens
//! and status live in `connector_grants`.

use super::access::ConnectorAccess;
use super::apps::{connect_provider, mcp_servers, surfaces_of};
use super::connection::{ConnectorApp, GrantConnection};
use super::flows::{Flow, Flows};
use super::grants::{GrantStatus, StoredGrant};
use crate::connector_connections::{ConnectionRow, ConnectionsRepo};
use connector_client::wire::{
    ConnectionDetail, GrantAction, OAuthErrorCode, Provider as ConnectorProvider,
};
use connector_client::{
    AuthorizationRequest, Error as ClientError, GrantId, Pkce, Secret, random_state,
};
use integrations_core::discovery::product_name;
use integrations_core::models::{
    ConnectRedirect, ConnectStep, ConnectorId, ConnectorKey, Surfaces, VendorRevocation,
};
use integrations_core::ports::{GrantState, SourceRefusal};
use integrations_core::served::ConnectionRef;
use integrations_core::serving::{EndpointName, SourceApp, SourceAppId};
use integrations_core::source::{
    ApiConnection, ApiTraits, ConnectRequest, ConnectTarget, ConnectionChange, Finish, Finished,
    Holders, Provider, Removal, RemoveMode, Source, SourceConnection, SourceId, SourceInfo, UserId,
};
use integrations_outbound::icons;
use mcp_toolset::McpServer;
use rootcause::Report;
use std::collections::{BTreeSet, HashMap};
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
pub fn client_failure(error: ClientError) -> Report {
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

/// The connector's id in `sources.id`.
pub const ID: SourceId = SourceId::new("macro_connect");

/// What the connector declares about itself: Macro holds the grants (Macro
/// is the connector's OAuth client), and its proxy carries raw bodies.
pub const INFO: SourceInfo = SourceInfo {
    id: ID,
    provider: Provider {
        key: "macro",
        name: "Macro",
        third_party: false,
    },
    api: ApiTraits {
        names_account: false,
        downloads: true,
    },
};

/// The provider a source app is connected through: a product
/// (`<provider>/<server>`) is its provider's, any other app is itself.
fn provider_of(app: &SourceAppId) -> SourceAppId {
    provider_of_product(app).unwrap_or_else(|| app.clone())
}

/// The handle a connection through `provider` is kept under.
fn key_of(provider: &str) -> Result<ConnectorKey, Report> {
    Ok(ConnectorKey::App(
        ConnectorId::parse(provider).map_err(Report::new)?,
    ))
}

/// The provider a handle names, or the refusal for a server added by URL.
fn provider_of_key(key: &ConnectorKey) -> Result<&str, Report> {
    match key {
        ConnectorKey::App(app) => Ok(app.as_str()),
        ConnectorKey::Server(_) => Err(refusal(SourceRefusal::Unsupported(key.clone()))),
    }
}

/// The refusal for an app the connector does not serve: unsupported, under
/// the app's key (its provider's, for a product).
fn unsupported(app: &SourceAppId) -> Report {
    ConnectorId::parse(app.as_str())
        .or_else(|_| ConnectorId::parse(provider_of(app).as_str()))
        .map_or_else(
            |_| rootcause::report!("the connector serves no app `{app}`").into_dynamic(),
            |id| refusal(SourceRefusal::Unsupported(ConnectorKey::App(id))),
        )
}

/// The refusal for a connection to `app` the user does not hold.
fn not_found(app: &SourceAppId) -> Report {
    ConnectorId::parse(provider_of(app).as_str()).map_or_else(
        |_| rootcause::report!("no connection to `{app}`").into_dynamic(),
        |id| refusal(SourceRefusal::NotFound(ConnectorKey::App(id))),
    )
}

/// The connector as a [`Source`].
pub struct ConnectorSource {
    access: Arc<ConnectorAccess>,
    repo: ConnectionsRepo,
    flows: Arc<dyn Flows>,
}

impl ConnectorSource {
    /// The source over the connector, its connection rows and its flows.
    pub fn new(access: Arc<ConnectorAccess>, repo: ConnectionsRepo, flows: Arc<dyn Flows>) -> Self {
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
        let key = key_of(&row.provider_id)?;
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
            id: ConnectionRef::new(row.grant_id.clone()),
            apps: SourceAppId::parse(&row.provider_id).into_iter().collect(),
            key,
            name: row.server_name,
            icon: None,
            enabled: row.enabled,
            grant: grant_state,
            auth: None,
            mcp: provided.mcp().then(|| app.clone() as _),
            api: provided.api().then_some(app as Arc<dyn ApiConnection>),
        })
    }

    /// The grant a connect through `provider` acts on, and how: the user's
    /// grant that needs reauthorizing is replaced (a reconnect); a working
    /// grant gets the scopes calls were refused for merged in (a step-up),
    /// so the provider stays one connection and one grant.
    async fn grant_to_reconnect(
        &self,
        user: &UserId,
        provider: &str,
    ) -> Result<Option<(GrantId, GrantAction, Vec<String>)>, Report> {
        let ids: Vec<String> = self
            .repo
            .list(user)
            .await?
            .into_iter()
            .filter(|row| row.provider_id == provider)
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

    /// Push the authorization request (PAR, PKCE), keep the flow under its
    /// `state`, and send the browser to the connector's authorize page.
    #[tracing::instrument(name = "connector.connect", skip_all, fields(app = %app, provider = tracing::field::Empty, reconnect = tracing::field::Empty, action = tracing::field::Empty), err)]
    async fn connect_app(&self, user: &UserId, app: &SourceAppId) -> Result<ConnectStep, Report> {
        let catalog = self.access.providers().await.map_err(connect_failure)?;
        let wanted = provider_of(app);
        let provider =
            connect_provider(wanted.as_str(), &catalog).ok_or_else(|| unsupported(app))?;
        tracing::Span::current().record("provider", provider.id.as_str());

        let client = self.access.client().await.map_err(connect_failure)?;
        let state = random_state();
        let pkce = Pkce::generate();
        // Reconnecting a grant that needs reauthorizing replaces it, and
        // connecting again over a working grant steps it up (the scopes
        // calls were refused for, merged in): either way the connector keeps
        // the grant's id. A first connect asks for a fresh grant.
        let held = self.grant_to_reconnect(user, &provider.id).await?;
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

    /// Redeem the code the redirect carries (RFC 9207's `iss` checked
    /// first), keep the grant's sealed refresh token, and store the
    /// provider's row without deleting other grants. `Ok(None)` for a flow
    /// this source did not start, or one for an account the caller may not
    /// finish: such a flow is left in place.
    #[tracing::instrument(name = "connector.finish_redirect", skip_all, fields(provider = tracing::field::Empty, grant_id = tracing::field::Empty), err)]
    async fn finish_redirect(
        &self,
        redirect: &ConnectRedirect,
        may_finish: Option<&[UserId]>,
    ) -> Result<Option<Finished>, Report> {
        let allowed = |flow: &Flow| {
            may_finish
                .is_none_or(|accounts| accounts.iter().any(|account| account.as_ref() == flow.user))
        };
        // Checked before anything is consumed or redeemed, and again on the
        // flow taken, so a flow swapped in between is never redeemed.
        match self.flows.peek(&redirect.state).await? {
            Some(flow) if allowed(&flow) => {}
            _ => return Ok(None),
        }
        let Some(flow) = self
            .flows
            .take(&redirect.state)
            .await?
            .filter(|flow| allowed(flow))
        else {
            return Ok(None);
        };
        let user = flow.user()?;
        tracing::Span::current().record("provider", flow.provider.as_str());
        let key = key_of(&flow.provider)?;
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
            .put(&user, &grant_id, &flow.provider, &refresh_token)
            .await?;
        self.access.hold(&grant_id, &answer);

        let name = self
            .providers_or_none()
            .await
            .iter()
            .find(|provider| provider.id == flow.provider)
            .map_or_else(|| flow.provider.clone(), |provider| provider.name.clone());
        let row = ConnectionRow {
            user: user.clone(),
            provider_id: flow.provider.clone(),
            server_name: name,
            grant_id: grant_id.as_str().to_owned(),
            enabled: true,
        };
        self.repo.put(&row).await?;
        Ok(Some(Finished { user, key }))
    }

    /// The connection the redirect recorded for `app`'s provider, once its
    /// grant is active; until then not found, so the web keeps polling
    /// while consent is open.
    #[tracing::instrument(name = "connector.returned", skip(self, user), fields(app = %app), err)]
    async fn returned(&self, user: &UserId, app: &SourceAppId) -> Result<Option<Finished>, Report> {
        let provider = provider_of(app);
        let connection = self
            .connections(user)
            .await?
            .into_iter()
            .find(|connection| {
                connection.apps.contains(&provider) && connection.grant == GrantState::Working
            })
            .ok_or_else(|| not_found(app))?;
        Ok(Some(Finished {
            user: user.clone(),
            key: connection.key,
        }))
    }

    /// Delete the provider's grants at the connector, then its rows. Best
    /// effort, a grant the connector couldn't delete counts as failed at the
    /// vendor and the row goes; on account closure, it keeps the rows and
    /// fails.
    async fn remove_revoking(
        &self,
        user: &UserId,
        key: &ConnectorKey,
        mode: RemoveMode,
    ) -> Result<Option<VendorRevocation>, Report> {
        let provider = provider_of_key(key)?;
        let mut outcome = None;
        for row in self
            .repo
            .list(user)
            .await?
            .iter()
            .filter(|row| row.provider_id == provider)
        {
            let deleted = match self.access.delete_grant(&row.grant_id).await {
                Ok(deleted) => deleted,
                Err(error) => match mode {
                    RemoveMode::MustRevoke => return Err(error),
                    RemoveMode::BestEffort => {
                        tracing::warn!(error = ?error, "failed to delete a connector grant; removing its row anyway");
                        Some(VendorRevocation::Failed)
                    }
                },
            };
            outcome = outcome.max(deleted);
        }
        self.repo.delete(user, &[provider]).await?;
        Ok(outcome)
    }
}

/// What a provider's grant reaches, as the catalog names it: each of its
/// MCP servers by display name (Google's `drive`, `docs`, `sheets` as
/// Drive, Docs, Sheets) when it lists several; none for a provider that is
/// one product, whose name already says it.
fn product_names(servers: &[String]) -> Vec<String> {
    match servers.len() {
        0 | 1 => Vec::new(),
        _ => servers.iter().map(|server| product_name(server)).collect(),
    }
}

#[async_trait::async_trait]
impl Source<McpServer> for ConnectorSource {
    fn info(&self) -> SourceInfo {
        INFO
    }

    /// One app per provider (its id), with the REST API where the provider
    /// lists it and each of its MCP servers, and one per provider MCP server
    /// (`<provider>/<server>`, a product such as Google Drive), connected
    /// through the provider's grant.
    #[tracing::instrument(name = "connector.apps", skip_all, fields(apps = tracing::field::Empty), err)]
    async fn apps(&self) -> Result<Vec<SourceApp>, Report> {
        let providers = self.access.providers().await?;
        let mut apps = Vec::new();
        for provider in providers.iter() {
            let Ok(id) = SourceAppId::parse(&provider.id) else {
                continue;
            };
            // Connect's icon for the provider, else a monogram of its name;
            // its products (endpoints of it) show the same.
            let icon = icons::vendor_or_monogram(
                provider.icon_url.as_ref().map(url::Url::as_str),
                &provider.name,
            );
            apps.push(
                SourceApp::new(id, endpoints(provider), icon.clone())
                    .named(Some(provider.name.clone()))
                    .with_products(product_names(&provider.mcp)),
            );
            for server in &provider.mcp {
                let Ok(product) = SourceAppId::parse(&format!("{}/{server}", provider.id)) else {
                    continue;
                };
                let mut product_endpoints = vec![EndpointName::mcp()];
                if provider.api {
                    product_endpoints.push(EndpointName::api());
                }
                apps.push(SourceApp::new(product, product_endpoints, icon.clone()));
            }
        }
        tracing::Span::current().record("apps", apps.len());
        Ok(apps)
    }

    #[tracing::instrument(name = "connector.connections", skip_all, fields(rows = tracing::field::Empty), err)]
    async fn connections(&self, user: &UserId) -> Result<Vec<SourceConnection<McpServer>>, Report> {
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

    /// A provider (or a product, connected through its provider) for the
    /// account the request names, a managed one included; never a server
    /// added by URL.
    async fn connect(&self, request: ConnectRequest<'_>) -> Result<ConnectStep, Report> {
        match request.target {
            ConnectTarget::App(app) => self.connect_app(request.user, app).await,
            ConnectTarget::Server(url) => Err(refusal(SourceRefusal::Unsupported(
                ConnectorKey::Server(url.clone()),
            ))),
        }
    }

    async fn finish(&self, finish: Finish<'_>) -> Result<Option<Finished>, Report> {
        match finish {
            Finish::Redirect {
                redirect,
                may_finish,
            } => self.finish_redirect(redirect, may_finish).await,
            Finish::Returned { user, app } => self.returned(user, app).await,
        }
    }

    #[tracing::instrument(name = "connector.update", skip(self, user, change), fields(key = %key), err)]
    async fn update(
        &self,
        user: &UserId,
        key: &ConnectorKey,
        change: &ConnectionChange,
    ) -> Result<(), Report> {
        let provider = provider_of_key(key)?;
        let changed = match change {
            ConnectionChange::Enabled(enabled) => {
                self.repo.set_enabled(user, &[provider], *enabled).await?
            }
            ConnectionChange::Name(name) => self.repo.rename(user, &[provider], name).await?,
            ConnectionChange::StaticAuth(_) => {
                return Err(refusal(SourceRefusal::Unsupported(key.clone())));
            }
        };
        if changed == 0 {
            return Err(refusal(SourceRefusal::NotFound(key.clone())));
        }
        Ok(())
    }

    #[tracing::instrument(name = "connector.remove", skip(self, user), fields(key = %key, revocation = tracing::field::Empty), err)]
    async fn remove(
        &self,
        user: &UserId,
        key: &ConnectorKey,
        mode: RemoveMode,
    ) -> Result<Removal, Report> {
        let revocation = self.remove_revoking(user, key, mode).await?;
        tracing::Span::current().record("revocation", tracing::field::debug(&revocation));
        Ok(Removal { revocation })
    }
}

/// The users with an enabled row for one of `apps`' providers (a product's
/// holders are its provider's).
#[async_trait::async_trait]
impl Holders for ConnectorSource {
    #[tracing::instrument(name = "connector.holders", skip_all, fields(apps = apps.len()), err)]
    async fn holders(&self, apps: &[SourceAppId]) -> Result<Vec<UserId>, Report> {
        let providers: BTreeSet<SourceAppId> = apps.iter().map(provider_of).collect();
        let providers: Vec<&str> = providers.iter().map(SourceAppId::as_str).collect();
        self.repo.holders(&providers).await
    }
}

/// The provider's MCP servers as endpoints: `mcp` for any, and each by name.
fn endpoints(provider: &ConnectorProvider) -> Vec<EndpointName> {
    let mut endpoints: Vec<EndpointName> = provider
        .mcp
        .iter()
        .filter_map(|server| EndpointName::parse(server).ok())
        .collect();
    if !provider.mcp.is_empty() {
        endpoints.push(EndpointName::mcp());
    }
    if provider.api {
        endpoints.push(EndpointName::api());
    }
    endpoints
}

/// The provider a product source app (`<provider>/<server>`) is one MCP
/// server of.
pub fn provider_of_product(app: &SourceAppId) -> Option<SourceAppId> {
    use nom::Parser as _;
    use nom::bytes::complete::is_not;
    use nom::character::complete::char;
    use nom::combinator::{all_consuming, rest};
    use nom::sequence::separated_pair;

    let parsed: nom::IResult<&str, (&str, &str)> =
        all_consuming(separated_pair(is_not("/"), char('/'), rest)).parse(app.as_str());
    let (_, (provider, server)) = parsed.ok()?;
    if server.is_empty() || server.contains('/') {
        return None;
    }
    SourceAppId::parse(provider).ok()
}
