//! The connector service as a [`Source`]: Macro's hosted connections.
//!
//! The service keeps every grant and makes every call; Macro keeps only its
//! index of a user's connections (`connector_connections`, kept current by
//! the service's events) and asks the service, with a fresh connector token
//! per request, for everything else:
//!
//! - MCP: the connection's proxy root, `<service>/connections/{id}/proxy/`,
//!   is its MCP endpoint. The egress proxy stamps it with a token
//!   ([`McpConnection::upstream`]); chat dials it with a token minted per
//!   request ([`mcp::FreshBearer`]).
//! - REST: [`ApiConnection::call`] goes through the service's proxy with the
//!   app's absolute URL, which the service resolves under the provider's
//!   base URL or refuses.
//! - Connecting: the service's hosted page, which ends at Macro's web
//!   callback; Macro's signed-in web app then confirms the flow.
//!
//! One Macro app can be served by two providers (`notion-mcp` for MCP,
//! `notion` for REST; [`apps`]). The user's connections to one app are
//! answered as one connection: MCP from the best MCP provider connection,
//! the API from the best REST one, so the app shows both surfaces and the
//! resolver still sees one connection per app.

use crate::connector_connections::{
    ConnectionStatus, ConnectorConnectionRow, ConnectorConnectionsRepo, OnExisting,
};
use apps::ProviderCatalog;
use bytes::Bytes;
use chrono::{DateTime, Utc};
use connector_core::model::{
    Body, Caller, ConnectOptions, ConnectTarget, Connection, ConnectionId, Error as ServiceError,
    Provider, ProviderId, RevokeOutcome, Secret, SessionId, Status,
};
use connector_core::ports::inbound::{Connect, Connections, Proxy};
use connectors_core::catalog;
use connectors_core::models::{
    ApiBytesResponse, ApiRequest, ApiResponse, Completed, ConnectCompletion, ConnectStep,
    ConnectSurface, ConnectingFor, ConnectorId, ConnectorKey, Revocation, Surfaces, Upstream,
};
use connectors_core::ports::{
    ApiConnection, GrantState, McpConnection, Source, SourceConnection, SourceKind, SourceRefusal,
};
use connectors_core::tokens::{CallContext, ConnectorTokens, TokenSubject};
use http_body_util::BodyExt as _;
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use rootcause::Report;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::Arc;
use tracing::field::Empty;
use url::Url;

pub(crate) mod apps;
pub(crate) mod events;
pub(crate) mod mcp;

#[cfg(test)]
mod test;

/// The most a text answer ([`ApiConnection::call`]) may be: past this, the
/// call fails rather than hold an unbounded body in memory.
const MAX_TEXT_BODY_BYTES: usize = 32 * 1024 * 1024;

/// Where Macro's web app finishes a hosted connect flow; the service adds
/// `?session=…&confirm=…`.
const WEB_CALLBACK_PATH: [&str; 3] = ["app", "connectors", "callback"];

/// The key kind a catalog app has in the web app's paths.
const APP_KIND: &str = "app";

/// The service's inbound ports, as one object: whatever implements all
/// three (the HTTP client, or the service itself in tests).
pub(crate) trait ConnectorApi: Connect + Connections + Proxy {}

impl<T: Connect + Connections + Proxy + ?Sized> ConnectorApi for T {}

/// The connector service's client mints each request's bearer here: a
/// connector token for the caller, from the same cache as everything else.
pub(crate) struct ClientTokens(pub(crate) Arc<dyn ConnectorTokens>);

#[async_trait::async_trait]
impl connector_client::BearerTokens for ClientTokens {
    async fn token(&self, caller: &Caller) -> Result<Secret, ServiceError> {
        let subject = TokenSubject {
            user: caller.user.clone(),
            agent_id: caller.agent_id,
            agent_session_id: None,
            routine_id: caller.routine_id,
        };
        self.0
            .token(&subject)
            .await
            .map(|token| Secret(token.expose().to_owned()))
            .map_err(|error| {
                tracing::warn!(error = ?error, "could not mint a connector token");
                ServiceError::Unavailable
            })
    }
}

/// What the source needs besides the service and the table.
pub(crate) struct ConnectorServiceSettings {
    /// The service's private API (`ConnectorServiceUrl`).
    pub(crate) service_url: Url,
    /// The web app's origin (`AppServiceUrl`), where hosted flows end.
    pub(crate) app_origin: Url,
    /// Where hosted flows end instead of `app_origin`: a local stack's
    /// recorder (`CONNECTOR_CALLBACK_ORIGIN`), never set outside one.
    pub(crate) callback_origin: Option<Url>,
}

/// The connector service as a [`Source`].
pub(crate) struct ConnectorServiceSource {
    service: Arc<dyn ConnectorApi>,
    catalog: Arc<ProviderCatalog>,
    tokens: Arc<dyn ConnectorTokens>,
    repo: ConnectorConnectionsRepo,
    settings: Arc<ConnectorServiceSettings>,
    mcp_http: reqwest::Client,
}

impl ConnectorServiceSource {
    /// The source over `service`, minting with `tokens`, indexed in `repo`.
    /// `mcp_http` carries MCP sessions to the service.
    pub(crate) fn new(
        service: Arc<dyn ConnectorApi>,
        tokens: Arc<dyn ConnectorTokens>,
        repo: ConnectorConnectionsRepo,
        settings: ConnectorServiceSettings,
        mcp_http: reqwest::Client,
    ) -> Self {
        let catalog = Arc::new(ProviderCatalog::new(service.clone()));
        Self {
            service,
            catalog,
            tokens,
            repo,
            settings: Arc::new(settings),
            mcp_http,
        }
    }

    /// The catalog this source reads, for the events that share it.
    pub(crate) fn catalog(&self) -> Arc<ProviderCatalog> {
        self.catalog.clone()
    }

    /// The service's catalog, or none when it can't be read: a provider's
    /// surface is then read from its id, so an outage never hides a user's
    /// connections.
    async fn providers_or_none(&self) -> Arc<Vec<Provider>> {
        self.catalog
            .providers()
            .await
            .inspect_err(|error| {
                tracing::warn!(error = ?error, "could not read the connector service's catalog")
            })
            .unwrap_or_default()
    }

    /// Where the hosted flow for `key` sends the browser back: the web app's
    /// callback for the key, and for a managed account, that account too,
    /// at the callback origin when one is set.
    pub(crate) fn callback_url(
        &self,
        app: &ConnectorId,
        account: Option<&MacroUserIdStr<'static>>,
    ) -> Result<Url, Report> {
        let mut url = self
            .settings
            .callback_origin
            .as_ref()
            .unwrap_or(&self.settings.app_origin)
            .clone();
        url.set_query(None);
        url.set_fragment(None);
        {
            let mut segments = url
                .path_segments_mut()
                .map_err(|()| rootcause::report!("the web app's origin can't take a path"))?;
            segments.clear();
            segments.extend(WEB_CALLBACK_PATH);
            segments.push(APP_KIND).push(app.as_str());
        }
        // The account is one segment, every reserved character escaped
        // (`macro|someone@example.com` → `macro%7Csomeone%40example.com`).
        if let Some(account) = account {
            let encoded: String =
                url::form_urlencoded::byte_serialize(account.as_ref().as_bytes()).collect();
            let path = format!("{}/{encoded}", url.path());
            url.set_path(&path);
        }
        Ok(url)
    }

    /// The user's rows for `app`, by every slug it is stored under.
    async fn rows_for(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Vec<ConnectorConnectionRow>, Report> {
        let slugs = catalog::slugs_of(app);
        Ok(self
            .repo
            .list(user)
            .await?
            .into_iter()
            .filter(|row| slugs.contains(&row.app_slug.as_str()))
            .collect())
    }

    /// One app's rows answered as one connection.
    fn connection(
        &self,
        app: ConnectorId,
        rows: &[ConnectorConnectionRow],
        providers: &[Provider],
    ) -> Option<SourceConnection<McpServer>> {
        let (mcp_row, api_row) = counted(rows, providers);
        let primary = mcp_row.or(api_row)?;
        let key = ConnectorKey::App(app);
        // Without an MCP provider connection, a REST one whose token also
        // serves the vendor's MCP server (Linear, Google Drive) answers MCP through it.
        let mcp_over_api = match mcp_row {
            Some(_) => None,
            None => api_row.and_then(|row| {
                apps::api_mcp_server(&connector_core::model::ProviderId(row.provider_id.clone()))
                    .map(|server| (row, server))
            }),
        };

        let handle = |row: &ConnectorConnectionRow, mcp_server: Option<Url>| {
            Arc::new(ServiceConnection {
                service: self.service.clone(),
                tokens: self.tokens.clone(),
                settings: self.settings.clone(),
                mcp_http: self.mcp_http.clone(),
                user: row.user.clone(),
                connection_id: ConnectionId(row.connection_id.clone()),
                key: key.clone(),
                mcp_server,
            })
        };

        Some(SourceConnection {
            source: SourceKind::ConnectorService,
            key: key.clone(),
            source_id: primary.connection_id.clone(),
            name: primary.name.clone(),
            account_label: Some(primary.account_label.clone())
                .filter(|label| !label.trim().is_empty()),
            enabled: rows.iter().any(|row| row.enabled),
            grant: match primary.status {
                ConnectionStatus::Active => GrantState::Working,
                ConnectionStatus::NeedsReauth => GrantState::Dead,
            },
            mcp: mcp_row
                .map(|row| handle(row, None))
                .or_else(|| mcp_over_api.map(|(row, server)| handle(row, Some(server))))
                .map(|handle| handle as Arc<dyn McpConnection<McpServer>>),
            api: api_row.map(|row| handle(row, None) as Arc<dyn ApiConnection>),
        })
    }

    /// Store the connection the service just confirmed, turned on, and say
    /// whether this inserted its row (rather than its `Connected` event).
    async fn store(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        connection: &Connection,
        providers: &[Provider],
    ) -> Result<bool, Report> {
        let name = providers
            .iter()
            .find(|provider| provider.id == connection.provider)
            .map_or_else(|| app.as_str().to_owned(), |provider| provider.name.clone());
        let row = row_of(user, app, connection, name);
        let (_, inserted) = self
            .repo
            .upsert_reporting_insert(&row, OnExisting::TurnOn)
            .await?
            .ok_or_else(|| rootcause::report!("the connection id is another user's"))?;
        Ok(inserted)
    }

    /// Confirm the hosted flow `session` with its one-time `code`, store
    /// the connection it made, and answer it, announced when this stored it
    /// first. The connection is stored under its provider's app, as its
    /// `Connected` event stores it, even when that isn't `app` (the user
    /// finished another of their own flows): the service has stored it by
    /// then, and the session doesn't say its app before it is confirmed.
    #[tracing::instrument(name = "connector_service.confirm", skip_all, fields(app = %app, connection_id = Empty), err)]
    pub(crate) async fn confirm(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        session: &str,
        code: &str,
    ) -> Result<Completed<SourceConnection<McpServer>>, Report> {
        let key = ConnectorKey::App(app.clone());
        let connection = self
            .service
            .confirm(user, &SessionId(session.to_owned()), code)
            .await
            .map_err(|error| match error {
                ServiceError::NotFound | ServiceError::Invalid(_) => {
                    refusal(SourceRefusal::NotFound(key.clone()))
                }
                other => Report::new(other).into_dynamic(),
            })?;
        tracing::Span::current().record("connection_id", connection.id.0.as_str());
        let providers = self.providers_or_none().await;
        let Some(connected) = apps::app_of(&connection.provider) else {
            return Err(rootcause::report!(
                "the confirmed connection's provider is no app"
            ));
        };
        let announce = self
            .store(user, &connected, &connection, &providers)
            .await?;

        let connection = self
            .connection(
                connected.clone(),
                &self.rows_for(user, &connected).await?,
                &providers,
            )
            .ok_or_else(|| rootcause::report!("the stored connection disappeared"))?;
        Ok(Completed {
            connection,
            announce,
        })
    }

    /// Disconnect each of the user's connections to the app at the service,
    /// then delete its row, and say what became of the grants at the app.
    /// A disconnect the service didn't answer keeps that row and fails: the
    /// grant may still be alive there, and only the row lets the user (or
    /// a retry) disconnect it. A connection the service no longer knows
    /// goes, but its grant counts as not revocable: nobody saw it revoked.
    async fn remove_revoking(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<Revocation, Report> {
        let app = app_of(key)?;
        let rows = self.rows_for(user, app).await?;
        if rows.is_empty() {
            return Err(refusal(SourceRefusal::NotFound(key.clone())));
        }
        let mut revocation = Revocation::Revoked;
        for row in rows {
            let removed = match self
                .service
                .disconnect(user, &ConnectionId(row.connection_id.clone()))
                .await
            {
                Ok(outcome) => revocation_of(outcome),
                Err(ServiceError::NotFound) => Revocation::NotRevocable,
                Err(error) => return Err(Report::new(error).into_dynamic()),
            };
            revocation = revocation.and(removed);
            self.repo.delete(user, &row.connection_id).await?;
        }
        Ok(revocation)
    }
}

/// What the service did to a grant, as the connectors say it.
fn revocation_of(outcome: RevokeOutcome) -> Revocation {
    match outcome {
        RevokeOutcome::Revoked => Revocation::Revoked,
        RevokeOutcome::NotRevocable => Revocation::NotRevocable,
        RevokeOutcome::Failed => Revocation::Failed,
    }
}

/// A row's place among one app's: enabled first, then working, then the
/// one the user connected most recently, so connecting another account
/// moves the app onto it; then by id, so the answer never depends on row
/// order.
fn rank(row: &ConnectorConnectionRow) -> (bool, bool, Reverse<DateTime<Utc>>, &str) {
    (
        !row.enabled,
        row.status != ConnectionStatus::Active,
        Reverse(row.connected_at),
        row.connection_id.as_str(),
    )
}

/// The rows one app's connection is answered from: its best MCP provider
/// row and its best REST provider row ([`rank`]).
fn counted<'rows>(
    rows: &'rows [ConnectorConnectionRow],
    providers: &[Provider],
) -> (
    Option<&'rows ConnectorConnectionRow>,
    Option<&'rows ConnectorConnectionRow>,
) {
    let best = |mcp: bool| {
        rows.iter()
            .filter(|row| {
                apps::is_mcp(
                    &connector_core::model::ProviderId(row.provider_id.clone()),
                    providers,
                ) == mcp
            })
            .min_by(|left, right| rank(left).cmp(&rank(right)))
    };
    (best(true), best(false))
}

/// The provider a connect that asks for no surface reconnects: the one of
/// the app's counted connection that needs reauthorizing (its MCP one when
/// both do), so Reconnect revives that connection, under its id, rather
/// than add one through the app's default provider. `None` when neither
/// needs it, or its provider has left the catalog.
fn reconnecting(rows: &[ConnectorConnectionRow], providers: &[Provider]) -> Option<ProviderId> {
    let (mcp_row, api_row) = counted(rows, providers);
    [mcp_row, api_row]
        .into_iter()
        .flatten()
        .find(|row| row.status == ConnectionStatus::NeedsReauth)
        .map(|row| ProviderId(row.provider_id.clone()))
        .filter(|provider| providers.iter().any(|listed| listed.id == *provider))
}

/// The row a confirmed connection is stored as.
pub(crate) fn row_of(
    user: &MacroUserIdStr<'static>,
    app: &ConnectorId,
    connection: &Connection,
    name: String,
) -> ConnectorConnectionRow {
    ConnectorConnectionRow {
        connection_id: connection.id.0.clone(),
        user: user.clone(),
        provider_id: connection.provider.0.clone(),
        app_slug: app.as_str().to_owned(),
        account_label: connection.account.label.clone(),
        status: status_of(connection.status),
        enabled: true,
        name,
        connected_at: Utc::now(),
    }
}

/// The table's status for the service's.
pub(crate) fn status_of(status: Status) -> ConnectionStatus {
    match status {
        Status::Active => ConnectionStatus::Active,
        Status::NeedsReauth => ConnectionStatus::NeedsReauth,
    }
}

/// The catalog app a key names, or the refusal for a server added by URL.
fn app_of(key: &ConnectorKey) -> Result<&ConnectorId, Report> {
    match key {
        ConnectorKey::App(app) => Ok(app),
        ConnectorKey::Server(_) => Err(refusal(SourceRefusal::Unsupported(key.clone()))),
    }
}

fn refusal(refusal: SourceRefusal) -> Report {
    Report::new(refusal).into_dynamic()
}

#[async_trait::async_trait]
impl Source<McpServer> for ConnectorServiceSource {
    fn kind(&self) -> SourceKind {
        SourceKind::ConnectorService
    }

    /// The user's connections from the table, one per app; their status is
    /// what the service's events last said.
    #[tracing::instrument(name = "connector_service.connections", skip_all, err)]
    async fn connections(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<SourceConnection<McpServer>>, Report> {
        let rows = self.repo.list(user).await?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let providers = self.providers_or_none().await;

        let mut by_app: BTreeMap<ConnectorId, Vec<ConnectorConnectionRow>> = BTreeMap::new();
        for row in rows {
            // A row under a slug that is not one cannot be any app; skip it
            // rather than fail every other connection.
            match ConnectorId::parse(&row.app_slug) {
                Ok(app) => by_app.entry(app).or_default().push(row),
                Err(error) => tracing::warn!(error = ?error, "skipping a malformed connector row"),
            }
        }
        Ok(by_app
            .into_iter()
            .filter_map(|(app, rows)| self.connection(app, &rows, &providers))
            .collect())
    }

    /// From the service's catalog, cached.
    #[tracing::instrument(name = "connector_service.supports", skip(self), fields(app = %app), err)]
    async fn supports(&self, app: &ConnectorId) -> Result<Option<Surfaces>, Report> {
        Ok(apps::surfaces(app, &self.catalog.providers().await?))
    }

    #[tracing::instrument(name = "connector_service.holders", skip(self), fields(app = %app), err)]
    async fn holders(&self, app: &ConnectorId) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        self.repo.holders(&catalog::slugs_of(app)).await
    }

    /// The service's hosted connect page for the app's provider, ending at
    /// the web app's callback. Asked for no surface while the user's
    /// connection to the app needs reauthorizing, that connection's provider
    /// ([`reconnecting`]); otherwise [`apps::connect_provider`]'s.
    #[tracing::instrument(name = "connector_service.start_connect", skip(self, user), fields(key = %key, provider = Empty, reconnect = Empty), err)]
    async fn start_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        connecting: ConnectingFor,
        surface: Option<ConnectSurface>,
    ) -> Result<ConnectStep, Report> {
        let app = app_of(key)?;
        let providers = self.catalog.providers().await?;
        let dead = match surface {
            Some(_) => None,
            None => {
                let rows = self.rows_for(user, app).await?;
                reconnecting(&rows, &providers)
            }
        };
        let dead_found = dead.is_some();
        let provider = dead
            .or_else(|| apps::connect_provider(app, &providers, surface))
            .ok_or_else(|| refusal(SourceRefusal::Unsupported(key.clone())))?;
        let span = tracing::Span::current();
        span.record("provider", provider.0.as_str());
        span.record("reconnect", dead_found);

        let session = self
            .service
            .begin(
                user,
                ConnectTarget::Provider(provider),
                ConnectOptions {
                    scopes: Vec::new(),
                    callback_url: self.callback_url(
                        app,
                        (connecting == ConnectingFor::ManagedAccount).then_some(user),
                    )?,
                },
            )
            .await
            .map_err(Report::new)?;
        Ok(ConnectStep::OpenUrl(session.url))
    }

    /// Confirm the hosted flow the browser brought back and store what it
    /// connected. Without a completion, only answers what is already
    /// stored: nothing is recorded that the service hasn't confirmed for
    /// this user.
    #[tracing::instrument(name = "connector_service.complete_connect", skip(self, user, completion), fields(app = %app), err)]
    async fn complete_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        completion: Option<&ConnectCompletion>,
    ) -> Result<Completed<SourceConnection<McpServer>>, Report> {
        if let Some(completion) = completion {
            return self
                .confirm(user, app, &completion.session, &completion.confirm)
                .await;
        }
        let rows = self.rows_for(user, app).await?;
        let providers = self.providers_or_none().await;
        // Stored by its `Connected` event, which announced it.
        self.connection(app.clone(), &rows, &providers)
            .map(|connection| Completed {
                connection,
                announce: false,
            })
            .ok_or_else(|| refusal(SourceRefusal::NotFound(ConnectorKey::App(app.clone()))))
    }

    #[tracing::instrument(name = "connector_service.set_enabled", skip(self, user), fields(key = %key), err)]
    async fn set_enabled(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        enabled: bool,
    ) -> Result<(), Report> {
        let app = app_of(key)?;
        let changed = self
            .repo
            .set_enabled(user, &catalog::slugs_of(app), enabled)
            .await?;
        if changed == 0 {
            return Err(refusal(SourceRefusal::NotFound(key.clone())));
        }
        Ok(())
    }

    #[tracing::instrument(name = "connector_service.rename", skip(self, user, name), fields(key = %key), err)]
    async fn rename(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        name: &str,
    ) -> Result<(), Report> {
        let app = app_of(key)?;
        let changed = self
            .repo
            .rename(user, &catalog::slugs_of(app), name)
            .await?;
        if changed == 0 {
            return Err(refusal(SourceRefusal::NotFound(key.clone())));
        }
        Ok(())
    }

    /// Disconnect at the service, then delete the rows; a failed disconnect
    /// keeps its row and fails.
    #[tracing::instrument(name = "connector_service.remove", skip(self, user), fields(key = %key), err)]
    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<Revocation, Report> {
        self.remove_revoking(user, key).await
    }

    /// As `remove`.
    #[tracing::instrument(name = "connector_service.close", skip(self, user), fields(key = %key), err)]
    async fn close(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<(), Report> {
        self.remove_revoking(user, key).await.map(|_| ())
    }
}

/// One connection at the service, used for MCP or for its app's API.
struct ServiceConnection {
    service: Arc<dyn ConnectorApi>,
    tokens: Arc<dyn ConnectorTokens>,
    settings: Arc<ConnectorServiceSettings>,
    mcp_http: reqwest::Client,
    user: MacroUserIdStr<'static>,
    connection_id: ConnectionId,
    key: ConnectorKey,
    /// The vendor MCP server this REST connection's token also serves
    /// ([`apps::api_mcp_server`]); `None` for an MCP provider's connection,
    /// whose proxy root is its MCP endpoint.
    mcp_server: Option<Url>,
}

impl ServiceConnection {
    /// Where MCP goes, and the headers that take it there: the proxy root
    /// for an MCP provider's connection; for a REST one serving its vendor's
    /// MCP server, the server's path under the proxy, sent to the server's
    /// origin by the service's base-URL override.
    fn mcp_endpoint(&self) -> Result<(Url, http::HeaderMap), Report> {
        let root = self.proxy_root()?;
        let Some(server) = &self.mcp_server else {
            return Ok((root, http::HeaderMap::new()));
        };
        let mut url = root;
        {
            let mut segments = url
                .path_segments_mut()
                .map_err(|()| rootcause::report!("the connector service URL can't take a path"))?;
            segments.pop_if_empty();
            if let Some(path) = server.path_segments() {
                segments.extend(path);
            }
        }
        let origin = http::HeaderValue::from_str(&server.origin().ascii_serialization())
            .map_err(Report::new)?;
        let mut headers = http::HeaderMap::new();
        headers.insert(
            http::HeaderName::from_static(connector_client::BASE_URL_OVERRIDE),
            origin,
        );
        Ok((url, headers))
    }

    /// The connection's proxy root, its MCP endpoint.
    fn proxy_root(&self) -> Result<Url, Report> {
        let mut url = self.settings.service_url.clone();
        url.set_query(None);
        url.set_fragment(None);
        {
            let mut segments = url
                .path_segments_mut()
                .map_err(|()| rootcause::report!("the connector service URL can't take a path"))?;
            segments
                .pop_if_empty()
                .push("connections")
                .push(&self.connection_id.0)
                .push("proxy")
                .push("");
        }
        Ok(url)
    }

    fn subject(&self, context: &CallContext) -> TokenSubject {
        TokenSubject::acting(self.user.clone(), *context)
    }

    /// The service's answer to `request`, or the refusal its error means.
    async fn send(&self, request: ApiRequest) -> Result<http::Response<Body>, CallOutcome> {
        let span = tracing::Span::current();
        // Parsed and printed again, so a default port (`:443`) the service
        // would refuse is dropped.
        let url = Url::parse(&request.url)
            .map_err(|error| CallOutcome::Failed(Report::new(error).into_dynamic()))?;
        let mut outgoing = http::Request::builder()
            .method(request.method)
            .uri(url.as_str());
        if let Some(headers) = outgoing.headers_mut() {
            headers.extend(request.headers);
            headers.remove(http::header::AUTHORIZATION);
        }
        let body = match request.body {
            Some(json) => {
                if let Some(headers) = outgoing.headers_mut() {
                    headers.insert(
                        http::header::CONTENT_TYPE,
                        http::HeaderValue::from_static("application/json"),
                    );
                }
                Bytes::from(
                    serde_json::to_vec(&json)
                        .map_err(|error| CallOutcome::Failed(Report::new(error).into_dynamic()))?,
                )
            }
            None => Bytes::new(),
        };
        let outgoing = outgoing
            .body(body)
            .map_err(|error| CallOutcome::Failed(Report::new(error).into_dynamic()))?;
        if let Some(host) = outgoing.uri().host() {
            span.record("host", host);
        }

        match self
            .service
            .call(&self.user, &self.connection_id, outgoing)
            .await
        {
            Ok(response) => {
                span.record("status", response.status().as_u16());
                Ok(response)
            }
            Err(error) => {
                span.record("error_kind", error_kind(&error));
                Err(match error {
                    ServiceError::NeedsReauth(_) => {
                        CallOutcome::Failed(refusal(SourceRefusal::NeedsReauth(self.key.clone())))
                    }
                    ServiceError::NotFound => {
                        CallOutcome::Failed(refusal(SourceRefusal::NotFound(self.key.clone())))
                    }
                    ServiceError::MissingScope { needed } => {
                        CallOutcome::Failed(refusal(SourceRefusal::MissingScope {
                            key: self.key.clone(),
                            needed: needed.into_iter().map(|scope| scope.0).collect(),
                        }))
                    }
                    ServiceError::Unavailable => {
                        CallOutcome::Failed(refusal(SourceRefusal::Unavailable(self.key.clone())))
                    }
                    ServiceError::RateLimited { retry_after_secs } => {
                        CallOutcome::RateLimited { retry_after_secs }
                    }
                    other => CallOutcome::Failed(Report::new(other).into_dynamic()),
                })
            }
        }
    }
}

/// Why the service didn't hand back the app's answer.
enum CallOutcome {
    /// The service paced the call: answered as the app's own 429.
    RateLimited {
        /// How long to wait.
        retry_after_secs: u64,
    },
    /// Anything else.
    Failed(Report),
}

/// A 429 with `Retry-After`, standing for the service pacing a call.
fn rate_limited(retry_after_secs: u64) -> (http::StatusCode, http::HeaderMap) {
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::RETRY_AFTER,
        http::HeaderValue::from(retry_after_secs),
    );
    (http::StatusCode::TOO_MANY_REQUESTS, headers)
}

/// The kind of a service error, for spans: never its message.
fn error_kind(error: &ServiceError) -> &'static str {
    match error {
        ServiceError::NotFound => "not_found",
        ServiceError::NeedsReauth(_) => "needs_reauth",
        ServiceError::MissingScope { .. } => "missing_scope",
        ServiceError::RateLimited { .. } => "rate_limited",
        ServiceError::Invalid(_) => "invalid",
        ServiceError::Unavailable => "unavailable",
    }
}

/// Read `body` up to `limit` bytes: `None` when it is longer.
async fn read_limited(mut body: Body, limit: usize) -> Result<Option<Bytes>, Report> {
    let mut read = Vec::new();
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|_| rootcause::report!("reading the app's answer failed"))?;
        if let Ok(data) = frame.into_data() {
            if read.len().saturating_add(data.len()) > limit {
                return Ok(None);
            }
            read.extend_from_slice(&data);
        }
    }
    Ok(Some(Bytes::from(read)))
}

#[async_trait::async_trait]
impl McpConnection<McpServer> for ServiceConnection {
    async fn dial(&self) -> Result<McpServer, Report> {
        let client = mcp::FreshBearer::new(
            self.mcp_http.clone(),
            self.tokens.clone(),
            self.subject(&CallContext::default()),
        );
        let (url, headers) = self.mcp_endpoint()?;
        mcp::dial(client, &url, headers).await
    }

    #[tracing::instrument(name = "connector_service.upstream", skip_all, fields(connection_id = %self.connection_id.0), err)]
    async fn upstream(&self, context: &CallContext) -> Result<Upstream, Report> {
        let token = self.tokens.token(&self.subject(context)).await?;
        let (url, headers) = self.mcp_endpoint()?;
        Ok(Upstream::macro_service(
            url,
            token.expose().to_owned(),
            headers,
        ))
    }
}

#[async_trait::async_trait]
impl ApiConnection for ServiceConnection {
    /// The service's id for the connection: one account, so a caller can
    /// tell when a later call would read another one.
    fn credential_identity(&self) -> Option<&str> {
        Some(&self.connection_id.0)
    }

    fn downloads_bytes(&self) -> bool {
        true
    }

    #[tracing::instrument(
        name = "connector_service.call",
        skip_all,
        fields(connection_id = %self.connection_id.0, method = %request.method, host = Empty, status = Empty, error_kind = Empty),
        err
    )]
    async fn call(&self, request: ApiRequest) -> Result<ApiResponse, Report> {
        let response = match self.send(request).await {
            Ok(response) => response,
            Err(CallOutcome::RateLimited { retry_after_secs }) => {
                let (status, headers) = rate_limited(retry_after_secs);
                return Ok(ApiResponse {
                    status,
                    headers,
                    body: String::new(),
                });
            }
            Err(CallOutcome::Failed(error)) => return Err(error),
        };
        let (parts, body) = response.into_parts();
        let body = read_limited(body, MAX_TEXT_BODY_BYTES)
            .await?
            .ok_or_else(|| {
                rootcause::report!("the app's answer is over {MAX_TEXT_BODY_BYTES} bytes")
            })?;
        Ok(ApiResponse {
            status: parts.status,
            headers: parts.headers,
            body: String::from_utf8_lossy(&body).into_owned(),
        })
    }

    #[tracing::instrument(
        name = "connector_service.call_bytes",
        skip_all,
        fields(connection_id = %self.connection_id.0, method = %request.method, host = Empty, status = Empty, error_kind = Empty, limit),
        err
    )]
    async fn call_bytes(
        &self,
        request: ApiRequest,
        limit: u64,
    ) -> Result<ApiBytesResponse, Report> {
        let response = match self.send(request).await {
            Ok(response) => response,
            Err(CallOutcome::RateLimited { retry_after_secs }) => {
                let (status, headers) = rate_limited(retry_after_secs);
                return Ok(ApiBytesResponse {
                    status,
                    headers,
                    body: Vec::new(),
                    over_limit: false,
                });
            }
            Err(CallOutcome::Failed(error)) => return Err(error),
        };
        let (parts, body) = response.into_parts();
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let read = read_limited(body, limit).await?;
        Ok(ApiBytesResponse {
            status: parts.status,
            headers: parts.headers,
            over_limit: read.is_none(),
            body: read.map(Vec::from).unwrap_or_default(),
        })
    }
}
