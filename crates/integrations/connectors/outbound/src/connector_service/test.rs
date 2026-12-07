use super::*;
use async_trait::async_trait;
use connector_core::model::{
    Account, AccountId, ConnectSession, MacroUserId, ProviderId, ProviderKind,
    Result as ServiceResult, SessionOutcome,
};
use connectors_core::tokens::ConnectorToken;
use http_body_util::Full;

use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use sqlx::PgPool;
use std::sync::Mutex;

mod real_core;

const OWNER: &str = "macro|owner@example.com";
const SERVICE_URL: &str = "http://connector.internal.example:18081";
const APP_ORIGIN: &str = "https://app.example.com";

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(OWNER).unwrap().into_owned()
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

fn provider(id: &str, kind: ProviderKind) -> Provider {
    Provider {
        id: ProviderId(id.to_owned()),
        name: format!("{id} name"),
        kind,
        icon_url: None,
        scopes: Vec::new(),
    }
}

fn catalog() -> Vec<Provider> {
    vec![
        provider("notion-mcp", ProviderKind::Mcp),
        provider("notion", ProviderKind::Api),
        provider("linear", ProviderKind::Api),
        provider("granola-mcp", ProviderKind::Mcp),
        provider("granola", ProviderKind::Api),
        provider("google-mail-mcp", ProviderKind::Mcp),
    ]
}

fn connection(id: &str, provider: &str) -> Connection {
    Connection {
        id: ConnectionId(id.to_owned()),
        user: owner(),
        provider: ProviderId(provider.to_owned()),
        account: Account {
            id: AccountId(format!("{id}-account")),
            label: format!("{id}@example.com"),
        },
        scopes: Vec::new(),
        status: Status::Active,
    }
}

/// What a test told the fake service to answer, and what it was asked.
#[derive(Default)]
struct FakeState {
    providers: Vec<Provider>,
    /// `(session, code)` → the connection confirming it makes.
    confirmable: Vec<(String, String, Connection)>,
    begun: Vec<(ConnectTarget, Url)>,
    disconnected: Vec<String>,
    failing_disconnects: bool,
    /// Connections the service no longer knows: disconnecting them is
    /// `NotFound`.
    gone: Vec<String>,
    /// What disconnecting a connection did to its grant, by id (default
    /// revoked).
    revokes: std::collections::HashMap<String, connector_core::model::RevokeOutcome>,
    proxied: Vec<(String, http::Request<Bytes>)>,
    answer: Option<Result<(u16, Vec<u8>), ServiceError>>,
}

#[derive(Clone, Default)]
struct FakeService(Arc<Mutex<FakeState>>);

impl FakeService {
    fn with_catalog() -> Self {
        let service = Self::default();
        service.state().providers = catalog();
        service
    }

    fn state(&self) -> std::sync::MutexGuard<'_, FakeState> {
        self.0.lock().unwrap()
    }
}

#[async_trait]
impl Connect for FakeService {
    async fn providers(&self) -> ServiceResult<Vec<Provider>> {
        Ok(self.state().providers.clone())
    }

    async fn begin(
        &self,
        _user: &MacroUserId,
        target: ConnectTarget,
        opts: ConnectOptions,
    ) -> ServiceResult<ConnectSession> {
        self.state().begun.push((target, opts.callback_url));
        Ok(ConnectSession {
            id: SessionId("session".to_owned()),
            url: Url::parse("https://connect.example.com/connect/session").unwrap(),
            expires_at: 0,
        })
    }

    async fn session(&self, _user: &MacroUserId, _id: &SessionId) -> ServiceResult<SessionOutcome> {
        Ok(SessionOutcome::Pending)
    }

    async fn confirm(
        &self,
        _user: &MacroUserId,
        id: &SessionId,
        code: &str,
    ) -> ServiceResult<Connection> {
        let mut state = self.state();
        let position = state
            .confirmable
            .iter()
            .position(|(session, expected, _)| *session == id.0 && expected == code)
            .ok_or(ServiceError::NotFound)?;
        Ok(state.confirmable.remove(position).2)
    }
}

#[async_trait]
impl Connections for FakeService {
    async fn list(&self, _user: &MacroUserId) -> ServiceResult<Vec<Connection>> {
        Ok(Vec::new())
    }

    async fn get(&self, _user: &MacroUserId, _id: &ConnectionId) -> ServiceResult<Connection> {
        Err(ServiceError::NotFound)
    }

    async fn disconnect(
        &self,
        _user: &MacroUserId,
        id: &ConnectionId,
    ) -> ServiceResult<connector_core::model::RevokeOutcome> {
        let mut state = self.state();
        if state.failing_disconnects {
            return Err(ServiceError::Unavailable);
        }
        if state.gone.contains(&id.0) {
            return Err(ServiceError::NotFound);
        }
        state.disconnected.push(id.0.clone());
        Ok(state
            .revokes
            .get(&id.0)
            .copied()
            .unwrap_or(connector_core::model::RevokeOutcome::Revoked))
    }
}

#[async_trait]
impl Proxy for FakeService {
    async fn call(
        &self,
        _user: &MacroUserId,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> ServiceResult<http::Response<Body>> {
        let mut state = self.state();
        state.proxied.push((id.0.clone(), req));
        let (status, body) = state.answer.clone().unwrap_or(Ok((200, b"{}".to_vec())))?;
        Ok(http::Response::builder()
            .status(status)
            .header("x-app", "yes")
            .body(
                Full::new(Bytes::from(body))
                    .map_err(|never| match never {})
                    .boxed_unsync(),
            )
            .unwrap())
    }
}

/// Hands out `token-<n>`, counting mints.
#[derive(Default)]
struct CountingTokens(Mutex<u32>);

#[async_trait]
impl ConnectorTokens for CountingTokens {
    async fn token(&self, _subject: &TokenSubject) -> Result<ConnectorToken, Report> {
        let mut minted = self.0.lock().unwrap();
        *minted += 1;
        Ok(ConnectorToken::new(format!("token-{minted}")))
    }
}

fn source(pool: &PgPool, service: &FakeService) -> ConnectorServiceSource {
    source_ending_at(pool, service, None)
}

/// [`source`], hosted flows ending at `callback_origin` when set.
fn source_ending_at(
    pool: &PgPool,
    service: &FakeService,
    callback_origin: Option<&str>,
) -> ConnectorServiceSource {
    ConnectorServiceSource::new(
        Arc::new(service.clone()),
        Arc::new(CountingTokens::default()),
        ConnectorConnectionsRepo::new(pool.clone()),
        ConnectorServiceSettings {
            service_url: Url::parse(SERVICE_URL).unwrap(),
            app_origin: Url::parse(APP_ORIGIN).unwrap(),
            callback_origin: callback_origin.map(|origin| Url::parse(origin).unwrap()),
        },
        reqwest::Client::new(),
    )
}

async fn store(pool: &PgPool, id: &str, provider: &str, slug: &str) {
    store_at(pool, id, provider, slug, 1).await;
}

/// Stores the connection as the user connected it on `day` of December 2026.
async fn store_at(pool: &PgPool, id: &str, provider: &str, slug: &str, day: u32) {
    let mut row = row_of(
        &owner(),
        &app(slug),
        &connection(id, provider),
        format!("{slug} name"),
    );
    row.connected_at = chrono::TimeZone::with_ymd_and_hms(&Utc, 2026, 12, day, 9, 0, 0).unwrap();
    ConnectorConnectionsRepo::new(pool.clone())
        .upsert(&row, OnExisting::TurnOn)
        .await
        .unwrap()
        .unwrap();
}

fn api_request(url: &str) -> ApiRequest {
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer leaked".parse().unwrap(),
    );
    headers.insert("notion-version", "2022-06-28".parse().unwrap());
    ApiRequest {
        method: http::Method::POST,
        url: url.to_owned(),
        headers,
        body: Some(serde_json::json!({ "query": "x" })),
    }
}

fn refusal_of(error: &Report) -> Option<&SourceRefusal> {
    error.downcast_current_context::<SourceRefusal>()
}

/// An app served by an MCP and a REST provider is one connection with both
/// surfaces, and the same rows always give the same answer.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn one_app_two_providers_is_one_connection_with_both_surfaces(pool: PgPool) {
    let service = FakeService::with_catalog();
    store(&pool, "conn_rest", "notion", "notion").await;
    store_at(&pool, "conn_mcp_b", "notion-mcp", "notion", 2).await;
    store_at(&pool, "conn_mcp_a", "notion-mcp", "notion", 1).await;
    store_at(&pool, "conn_mcp_c", "notion-mcp", "notion", 2).await;
    store(&pool, "conn_linear", "linear", "linear").await;
    let source = source(&pool, &service);

    let connections = source.connections(&owner()).await.unwrap();
    let keys: Vec<_> = connections.iter().map(|c| c.key.clone()).collect();
    assert_eq!(
        keys,
        [
            ConnectorKey::App(app("linear")),
            ConnectorKey::App(app("notion"))
        ]
    );
    let notion = &connections[1];
    assert_eq!(notion.source, SourceKind::ConnectorService);
    assert!(notion.mcp.is_some() && notion.api.is_some());
    // The MCP connection the user connected last leads, the lowest id
    // among those connected at once.
    assert_eq!(notion.source_id, "conn_mcp_b");
    assert_eq!(
        notion.api.as_ref().unwrap().credential_identity(),
        Some("conn_rest")
    );
    // Linear's one REST connection answers both: its token also serves
    // Linear's MCP server.
    let linear = &connections[0];
    assert!(linear.mcp.is_some() && linear.api.is_some());

    // A turned-off or broken account loses to a working one.
    sqlx::query!(
        "UPDATE connector_connections SET status = 'needs_reauth' WHERE connection_id = 'conn_mcp_b'"
    )
    .execute(&pool)
    .await
    .unwrap();
    let again = source.connections(&owner()).await.unwrap();
    assert_eq!(again[1].source_id, "conn_mcp_c");
    assert_eq!(again[1].grant, GrantState::Working);
}

/// A user with no rows needs no catalog read; one whose catalog read fails
/// still gets their connections, surfaces read from provider ids.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn connections_survive_a_catalog_outage(pool: PgPool) {
    let service = FakeService::default();
    store(&pool, "conn_mcp", "notion-mcp", "notion").await;
    let connections = source(&pool, &service).connections(&owner()).await.unwrap();
    assert_eq!(connections.len(), 1);
    assert!(connections[0].mcp.is_some() && connections[0].api.is_none());
}

/// What the service serves comes from its catalog: both surfaces where
/// both kinds of provider serve the app.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn supports_reads_the_catalog(pool: PgPool) {
    let source = source(&pool, &FakeService::with_catalog());
    assert_eq!(
        source.supports(&app("notion")).await.unwrap(),
        Some(Surfaces::new(true, true))
    );
    // Linear's REST provider serves its MCP server too.
    assert_eq!(
        source.supports(&app("linear")).await.unwrap(),
        Some(Surfaces::new(true, true))
    );
    assert_eq!(
        source.supports(&app("gmail")).await.unwrap(),
        Some(Surfaces::new(true, false))
    );
    assert_eq!(source.supports(&app("asana")).await.unwrap(), None);
}

/// Connecting starts the app's provider at the service and sends the
/// browser back to the web app's callback for the key.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn start_connect_begins_at_the_apps_provider(pool: PgPool) {
    let service = FakeService::with_catalog();
    let source = source(&pool, &service);

    let step = source
        .start_connect(
            &owner(),
            &ConnectorKey::App(app("notion")),
            ConnectingFor::Themselves,
            None,
        )
        .await
        .unwrap();
    let ConnectStep::OpenUrl(url) = step;
    assert_eq!(url.as_str(), "https://connect.example.com/connect/session");
    source
        .start_connect(
            &owner(),
            &ConnectorKey::App(app("granola")),
            ConnectingFor::ManagedAccount,
            None,
        )
        .await
        .unwrap();

    let begun = service.state().begun.clone();
    assert_eq!(
        begun,
        [
            (
                ConnectTarget::Provider(ProviderId("notion-mcp".to_owned())),
                Url::parse("https://app.example.com/app/connectors/callback/app/notion").unwrap()
            ),
            (
                ConnectTarget::Provider(ProviderId("granola".to_owned())),
                Url::parse(
                    "https://app.example.com/app/connectors/callback/app/granola/macro%7Cowner%40example.com"
                )
                .unwrap()
            ),
        ]
    );

    let missing = source
        .start_connect(
            &owner(),
            &ConnectorKey::App(app("asana")),
            ConnectingFor::Themselves,
            None,
        )
        .await
        .unwrap_err();
    assert!(matches!(
        refusal_of(&missing),
        Some(SourceRefusal::Unsupported(_))
    ));
}

/// Marks the user's connection `id` as needing reauthorization, as the
/// service's `StatusChanged` event does.
async fn needs_reauth(pool: &PgPool, id: &str) {
    ConnectorConnectionsRepo::new(pool.clone())
        .apply_event(
            &format!("reauth-{id}"),
            1,
            &crate::connector_connections::EventChange::StatusChanged {
                user: owner(),
                connection_id: id.to_owned(),
                status: ConnectionStatus::NeedsReauth,
            },
        )
        .await
        .unwrap();
}

/// The provider each `start_connect` call began at, in order.
fn begun_providers(service: &FakeService) -> Vec<String> {
    service
        .state()
        .begun
        .iter()
        .map(|(target, _)| match target {
            ConnectTarget::Provider(provider) => provider.0.clone(),
            ConnectTarget::McpServer(url) => url.to_string(),
        })
        .collect()
}

async fn connect_notion(source: &ConnectorServiceSource, surface: Option<ConnectSurface>) {
    source
        .start_connect(
            &owner(),
            &ConnectorKey::App(app("notion")),
            ConnectingFor::Themselves,
            surface,
        )
        .await
        .unwrap();
}

/// Reconnecting (no surface) a connection that needs reauthorizing begins
/// at that connection's own provider, not the app's default: a REST-only
/// Notion connection reconnects through `notion`; with both, the dead one
/// is reconnected; a working connection and an asked surface keep the usual
/// pick.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn reconnect_begins_at_the_dead_connections_provider(pool: PgPool) {
    let service = FakeService::with_catalog();
    let source = source(&pool, &service);

    // A working REST-only connection: connecting adds the default, MCP.
    store(&pool, "conn_rest", "notion", "notion").await;
    connect_notion(&source, None).await;
    // Dead, it is reconnected through its own provider.
    needs_reauth(&pool, "conn_rest").await;
    connect_notion(&source, None).await;
    // An asked surface still wins.
    connect_notion(&source, Some(ConnectSurface::Mcp)).await;
    assert_eq!(
        begun_providers(&service),
        ["notion-mcp", "notion", "notion-mcp"]
    );

    // MCP and REST both held, only the REST one dead: the REST one.
    store_at(&pool, "conn_mcp", "notion-mcp", "notion", 2).await;
    service.state().begun.clear();
    connect_notion(&source, None).await;
    // MCP dead, REST working again: the MCP one.
    store(&pool, "conn_rest", "notion", "notion").await;
    needs_reauth(&pool, "conn_mcp").await;
    connect_notion(&source, None).await;
    connect_notion(&source, Some(ConnectSurface::Api)).await;
    assert_eq!(
        begun_providers(&service),
        ["notion", "notion-mcp", "notion"]
    );
}

/// A dead connection whose provider the catalog no longer lists is
/// connected again through the app's default provider.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn reconnecting_a_delisted_provider_takes_the_default(pool: PgPool) {
    let service = FakeService::with_catalog();
    service
        .state()
        .providers
        .retain(|provider| provider.id.0 != "notion");
    let source = source(&pool, &service);
    store(&pool, "conn_rest", "notion", "notion").await;
    needs_reauth(&pool, "conn_rest").await;

    connect_notion(&source, None).await;

    assert_eq!(begun_providers(&service), ["notion-mcp"]);
}

/// A managed account's callback names the account as one path segment.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn managed_callback_names_the_account(pool: PgPool) {
    let source = source(&pool, &FakeService::default());
    assert_eq!(
        source
            .callback_url(&app("notion"), Some(&owner()))
            .unwrap()
            .as_str(),
        "https://app.example.com/app/connectors/callback/app/notion/macro%7Cowner%40example.com"
    );
}

/// A local stack's callback origin takes the flow's end in place of the
/// app origin, plain http on loopback included; begin is sent it.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn a_callback_origin_takes_the_flows_end(pool: PgPool) {
    for origin in ["http://localhost:4123", "http://127.0.0.1:4123"] {
        let service = FakeService::with_catalog();
        let source = source_ending_at(&pool, &service, Some(origin));

        assert_eq!(
            source
                .callback_url(&app("notion"), Some(&owner()))
                .unwrap()
                .as_str(),
            format!("{origin}/app/connectors/callback/app/notion/macro%7Cowner%40example.com")
        );
        connect_notion(&source, None).await;
        let begun = service.state().begun.clone();
        assert_eq!(
            begun
                .iter()
                .map(|(_, url)| url.as_str())
                .collect::<Vec<_>>(),
            [format!("{origin}/app/connectors/callback/app/notion")]
        );
    }
}

/// Confirming stores the connection, turned on, and answers it; a wrong
/// code stores nothing, and another app's flow stores that app.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn confirm_stores_the_connection(pool: PgPool) {
    let service = FakeService::with_catalog();
    service.state().confirmable.extend([
        (
            "session".to_owned(),
            "code".to_owned(),
            connection("conn_new", "notion-mcp"),
        ),
        (
            "other".to_owned(),
            "code".to_owned(),
            connection("conn_linear", "linear"),
        ),
    ]);
    let source = source(&pool, &service);

    let wrong = source
        .confirm(&owner(), &app("notion"), "session", "wrong")
        .await
        .unwrap_err();
    assert!(matches!(
        refusal_of(&wrong),
        Some(SourceRefusal::NotFound(_))
    ));

    // Without the browser's completion nothing is recorded.
    let unconfirmed = source
        .complete_connect(&owner(), &app("notion"), None)
        .await
        .unwrap_err();
    assert!(matches!(
        refusal_of(&unconfirmed),
        Some(SourceRefusal::NotFound(_))
    ));

    let connected = source
        .complete_connect(
            &owner(),
            &app("notion"),
            Some(&ConnectCompletion {
                session: "session".to_owned(),
                confirm: "code".to_owned(),
            }),
        )
        .await
        .unwrap();
    assert!(connected.announce);
    let connected = connected.connection;
    assert_eq!(connected.source_id, "conn_new");
    assert!(connected.enabled && connected.mcp.is_some());
    let stored = ConnectorConnectionsRepo::new(pool.clone())
        .list(&owner())
        .await
        .unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].name, "notion-mcp name");
    assert_eq!(stored[0].account_label, "conn_new@example.com");

    // Another of the user's flows, brought back to Notion's completion:
    // the service stored it under Linear, and so does Macro, as its
    // `Connected` event would; the answer is the Linear connection.
    let other = source
        .confirm(&owner(), &app("notion"), "other", "code")
        .await
        .unwrap();
    assert!(other.announce);
    assert_eq!(other.connection.key, ConnectorKey::App(app("linear")));
    assert_eq!(other.connection.source_id, "conn_linear");
    let mut stored: Vec<_> = ConnectorConnectionsRepo::new(pool)
        .list(&owner())
        .await
        .unwrap()
        .into_iter()
        .map(|row| (row.app_slug, row.connection_id))
        .collect();
    stored.sort();
    assert_eq!(
        stored,
        [
            ("linear".to_owned(), "conn_linear".to_owned()),
            ("notion".to_owned(), "conn_new".to_owned())
        ]
    );
}

/// When the service's `Connected` event stored the connection first, the
/// browser's completion still confirms and answers it, but doesn't announce
/// it again: the event did.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn confirming_a_connection_its_event_stored_does_not_announce_it(pool: PgPool) {
    let service = FakeService::with_catalog();
    let made = connection("conn_new", "notion-mcp");
    service
        .state()
        .confirmable
        .push(("session".to_owned(), "code".to_owned(), made.clone()));
    let events = events::RepoServiceEvents::new(
        ConnectorConnectionsRepo::new(pool.clone()),
        Arc::new(ProviderCatalog::new(Arc::new(service.clone()))),
    );
    let effect = connectors_core::service_events::ServiceEvents::apply(
        &events,
        "event-1",
        1,
        connectors_core::service_events::ServiceEvent::Connected {
            user: owner(),
            connection_id: made.id.0.clone(),
            provider_id: made.provider.0.clone(),
            account_label: made.account.label.clone(),
            working: true,
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        effect,
        connectors_core::service_events::EventEffect::Connected { .. }
    ));

    let completed = source(&pool, &service)
        .complete_connect(
            &owner(),
            &app("notion"),
            Some(&ConnectCompletion {
                session: "session".to_owned(),
                confirm: "code".to_owned(),
            }),
        )
        .await
        .unwrap();

    assert!(!completed.announce);
    assert_eq!(completed.connection.source_id, "conn_new");
}

/// A REST call goes through the service's proxy with the app's absolute
/// URL, its headers but never an `Authorization`, and its JSON body.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn calls_go_through_the_proxy(pool: PgPool) {
    let service = FakeService::with_catalog();
    store(&pool, "conn_rest", "notion", "notion").await;
    let source = source(&pool, &service);
    let api = source.connections(&owner()).await.unwrap()[0]
        .api
        .clone()
        .unwrap();
    assert!(api.downloads_bytes());

    let response = api
        .call(api_request("https://api.notion.com/v1/search?x=1"))
        .await
        .unwrap();
    assert_eq!(response.status, http::StatusCode::OK);
    assert_eq!(response.body, "{}");
    assert_eq!(response.headers["x-app"], "yes");

    let (connection_id, sent) = service.state().proxied.remove(0);
    assert_eq!(connection_id, "conn_rest");
    assert_eq!(sent.method(), http::Method::POST);
    assert_eq!(
        sent.uri().to_string(),
        "https://api.notion.com/v1/search?x=1"
    );
    assert!(sent.headers().get(http::header::AUTHORIZATION).is_none());

    // A default port is dropped: the service refuses an explicit one.
    api.call(api_request("https://api.notion.com:443/v1/users"))
        .await
        .unwrap();
    let (_, sent_again) = service.state().proxied.remove(0);
    assert_eq!(
        sent_again.uri().to_string(),
        "https://api.notion.com/v1/users"
    );
    assert_eq!(sent.headers()["notion-version"], "2022-06-28");
    assert_eq!(
        sent.headers()[http::header::CONTENT_TYPE],
        "application/json"
    );
    assert_eq!(sent.body().as_ref(), br#"{"query":"x"}"#);
}

/// The service's refusals become the source's; its pacing a 429.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn service_errors_map_to_refusals(pool: PgPool) {
    let service = FakeService::with_catalog();
    store(&pool, "conn_rest", "notion", "notion").await;
    let source = source(&pool, &service);
    let api = source.connections(&owner()).await.unwrap()[0]
        .api
        .clone()
        .unwrap();
    let url = "https://api.notion.com/v1/users/me";

    service.state().answer = Some(Err(ServiceError::NeedsReauth(ConnectionId(
        "conn_rest".to_owned(),
    ))));
    let error = api.call(api_request(url)).await.unwrap_err();
    assert!(matches!(
        refusal_of(&error),
        Some(SourceRefusal::NeedsReauth(_))
    ));

    service.state().answer = Some(Err(ServiceError::RateLimited {
        retry_after_secs: 7,
    }));
    let paced = api.call(api_request(url)).await.unwrap();
    assert_eq!(paced.status, http::StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(paced.retry_after(), Some(std::time::Duration::from_secs(7)));

    service.state().answer = Some(Err(ServiceError::Unavailable));
    let error = api.call(api_request(url)).await.unwrap_err();
    assert!(matches!(
        refusal_of(&error),
        Some(SourceRefusal::Unavailable(_))
    ));

    service.state().answer = Some(Err(ServiceError::MissingScope {
        needed: vec![connector_core::model::Scope("search:read".to_owned())],
    }));
    let error = api.call_bytes(api_request(url), 16).await.unwrap_err();
    assert_eq!(
        refusal_of(&error),
        Some(&SourceRefusal::MissingScope {
            key: ConnectorKey::App(app("notion")),
            needed: vec!["search:read".to_owned()],
        })
    );
}

/// Downloads keep the body's bytes, and stop reading past the limit.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn downloads_are_bounded(pool: PgPool) {
    let service = FakeService::with_catalog();
    store(&pool, "conn_rest", "notion", "notion").await;
    let source = source(&pool, &service);
    let api = source.connections(&owner()).await.unwrap()[0]
        .api
        .clone()
        .unwrap();
    let url = "https://api.notion.com/v1/files/1";

    service.state().answer = Some(Ok((200, vec![0, 159, 146, 150])));
    let read = api.call_bytes(api_request(url), 4).await.unwrap();
    assert_eq!(read.body, [0, 159, 146, 150]);
    assert!(!read.over_limit);

    let over = api.call_bytes(api_request(url), 3).await.unwrap();
    assert!(over.over_limit);
    assert!(over.body.is_empty());
}

/// The egress proxy is given the connection's proxy root and a fresh token.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn upstream_is_the_proxy_root_with_a_token(pool: PgPool) {
    store(&pool, "conn_mcp", "notion-mcp", "notion").await;
    let source = source(&pool, &FakeService::with_catalog());
    let mcp = source.connections(&owner()).await.unwrap()[0]
        .mcp
        .clone()
        .unwrap();

    let upstream = mcp.upstream(&CallContext::default()).await.unwrap();
    assert_eq!(
        upstream.url().as_str(),
        "http://connector.internal.example:18081/connections/conn_mcp/proxy/"
    );
    assert_eq!(upstream.bearer(), Some("token-1"));
    assert!(upstream.is_macro_service());
    assert_eq!(
        mcp.upstream(&CallContext::default())
            .await
            .unwrap()
            .bearer(),
        Some("token-2")
    );
}

/// The egress proxy's upstream carries the calling agent and session: two
/// agents of one user get distinct tokens, each naming its agent and
/// session, and a repeat call in one session reuses its cached token.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn upstream_tokens_carry_the_calling_agent_and_session(pool: PgPool) {
    use crate::connector_tokens::{
        Clock as _, SigningConnectorTokens, SystemClock, connector_token_audience,
    };
    use connector_token::{PemSigner, PublicKey, Verifier, generate_keypair};
    use macro_env::Environment;
    use uuid::Uuid;

    const ISSUER: &str = "authentication-service-local.example.com";
    let pair = generate_keypair().unwrap();
    let audience = connector_token_audience(Environment::Local);
    let verifier = Verifier::new(
        ISSUER,
        audience,
        &[PublicKey {
            kid: "local".to_owned(),
            pem: pair.public_pem.clone(),
        }],
    )
    .unwrap();
    let tokens = SigningConnectorTokens::new(
        PemSigner::from_pkcs8_pem("local", &pair.private_pem).unwrap(),
        ISSUER,
        audience,
        Arc::new(SystemClock),
    );
    store(&pool, "conn_mcp", "notion-mcp", "notion").await;
    let source = ConnectorServiceSource::new(
        Arc::new(FakeService::with_catalog()),
        Arc::new(tokens),
        ConnectorConnectionsRepo::new(pool.clone()),
        ConnectorServiceSettings {
            service_url: Url::parse(SERVICE_URL).unwrap(),
            app_origin: Url::parse(APP_ORIGIN).unwrap(),
            callback_origin: None,
        },
        reqwest::Client::new(),
    );
    let mcp = source.connections(&owner()).await.unwrap()[0]
        .mcp
        .clone()
        .unwrap();
    let context = |agent: Uuid, session: Uuid| CallContext {
        agent_id: Some(agent),
        agent_session_id: Some(session),
        routine_id: None,
    };
    let (first, second) = (
        context(Uuid::now_v7(), Uuid::now_v7()),
        context(Uuid::now_v7(), Uuid::now_v7()),
    );

    let first_bearer = mcp
        .upstream(&first)
        .await
        .unwrap()
        .bearer()
        .unwrap()
        .to_owned();
    let second_bearer = mcp
        .upstream(&second)
        .await
        .unwrap()
        .bearer()
        .unwrap()
        .to_owned();

    assert_ne!(first_bearer, second_bearer);
    for (bearer, context) in [(&first_bearer, first), (&second_bearer, second)] {
        let now = SystemClock.now();
        let claims = verifier.verify(bearer, now).unwrap();
        assert_eq!(claims.sub, owner());
        assert_eq!(claims.agent_id, context.agent_id);
        assert_eq!(claims.agent_session_id, context.agent_session_id);
        assert_eq!(claims.routine_id, None);
    }
    assert_eq!(
        mcp.upstream(&first).await.unwrap().bearer(),
        Some(first_bearer.as_str())
    );
}

/// Removing disconnects each of the app's connections at the service, then
/// deletes the rows.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn remove_disconnects_then_deletes(pool: PgPool) {
    let service = FakeService::with_catalog();
    store(&pool, "conn_mcp", "notion-mcp", "notion").await;
    store(&pool, "conn_rest", "notion", "notion").await;
    store(&pool, "conn_linear", "linear", "linear").await;
    let source = source(&pool, &service);
    let repo = ConnectorConnectionsRepo::new(pool.clone());

    // The app's two grants: one revoked, one the provider can't revoke.
    service.state().revokes.insert(
        "conn_rest".to_owned(),
        connector_core::model::RevokeOutcome::NotRevocable,
    );
    let notion = source
        .remove(&owner(), &ConnectorKey::App(app("notion")))
        .await
        .unwrap();
    assert_eq!(notion, Revocation::NotRevocable);
    assert_eq!(service.state().disconnected, ["conn_mcp", "conn_rest"]);
    assert_eq!(repo.list(&owner()).await.unwrap().len(), 1);

    let linear = ConnectorKey::App(app("linear"));
    assert_eq!(
        source.remove(&owner(), &linear).await.unwrap(),
        Revocation::Revoked
    );
    assert!(repo.list(&owner()).await.unwrap().is_empty());

    let gone = source.remove(&owner(), &linear).await.unwrap_err();
    assert!(matches!(
        refusal_of(&gone),
        Some(SourceRefusal::NotFound(_))
    ));
}

/// A disconnect the service didn't answer keeps the row and fails, removing
/// and closing alike, so the grant is never left alive at the service with
/// nothing in Macro to disconnect it by; a retry with the service back
/// removes it and reports the service's outcome.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn a_failed_disconnect_keeps_the_row(pool: PgPool) {
    let service = FakeService::with_catalog();
    store(&pool, "conn_linear", "linear", "linear").await;
    let source = source(&pool, &service);
    let repo = ConnectorConnectionsRepo::new(pool.clone());
    let linear = ConnectorKey::App(app("linear"));

    service.state().failing_disconnects = true;
    assert!(source.remove(&owner(), &linear).await.is_err());
    assert!(source.close(&owner(), &linear).await.is_err());
    let listed = source.connections(&owner()).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].source_id, "conn_linear");

    service.state().failing_disconnects = false;
    service.state().revokes.insert(
        "conn_linear".to_owned(),
        connector_core::model::RevokeOutcome::Failed,
    );
    assert_eq!(
        source.remove(&owner(), &linear).await.unwrap(),
        Revocation::Failed
    );
    assert_eq!(service.state().disconnected, ["conn_linear"]);
    assert!(repo.list(&owner()).await.unwrap().is_empty());
}

/// A connection the service no longer knows goes, but nobody saw its grant
/// revoked: Macro can't vouch for it.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn a_connection_gone_at_the_service_is_not_revocable(pool: PgPool) {
    let service = FakeService::with_catalog();
    store(&pool, "conn_linear", "linear", "linear").await;
    service.state().gone.push("conn_linear".to_owned());
    let source = source(&pool, &service);

    assert_eq!(
        source
            .remove(&owner(), &ConnectorKey::App(app("linear")))
            .await
            .unwrap(),
        Revocation::NotRevocable
    );
    assert!(
        ConnectorConnectionsRepo::new(pool)
            .list(&owner())
            .await
            .unwrap()
            .is_empty()
    );
}

/// Toggles and names apply to every connection of the app; holders are the
/// users with one turned on.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn toggles_names_and_holders(pool: PgPool) {
    let service = FakeService::with_catalog();
    store(&pool, "conn_mcp", "notion-mcp", "notion").await;
    store(&pool, "conn_rest", "notion", "notion").await;
    let source = source(&pool, &service);
    let notion = ConnectorKey::App(app("notion"));

    assert_eq!(source.holders(&app("notion")).await.unwrap(), [owner()]);
    source.rename(&owner(), &notion, "Work").await.unwrap();
    source.set_enabled(&owner(), &notion, false).await.unwrap();
    let connection = &source.connections(&owner()).await.unwrap()[0];
    assert_eq!(connection.name, "Work");
    assert!(!connection.enabled);
    assert!(source.holders(&app("notion")).await.unwrap().is_empty());

    let linear = ConnectorKey::App(app("linear"));
    let missing = source
        .set_enabled(&owner(), &linear, true)
        .await
        .unwrap_err();
    assert!(matches!(
        refusal_of(&missing),
        Some(SourceRefusal::NotFound(_))
    ));
}

/// Linear's REST connection also answers MCP: its token serves Linear's MCP
/// server, which the service's proxy reaches by its base-URL override. The
/// upstream is the server's path under the proxy, with the override stamped
/// beside the token; a REST connection whose token serves no MCP server
/// (Notion's) answers no MCP.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn a_rest_connection_serving_mcp_reaches_it_through_the_override(pool: PgPool) {
    store(&pool, "conn_linear", "linear", "linear").await;
    store(&pool, "conn_rest", "notion", "notion").await;
    let source = source(&pool, &FakeService::with_catalog());
    let connections = source.connections(&owner()).await.unwrap();
    let held = |slug: &str| {
        connections
            .iter()
            .find(|connection| connection.key == ConnectorKey::App(app(slug)))
            .unwrap()
    };

    let linear = held("linear");
    assert!(linear.api.is_some());
    assert_eq!(
        linear.account_label.as_deref(),
        Some("conn_linear@example.com"),
        "the account the service named for it"
    );
    let upstream = linear
        .mcp
        .clone()
        .unwrap()
        .upstream(&CallContext::default())
        .await
        .unwrap();
    assert_eq!(
        upstream.url().as_str(),
        "http://connector.internal.example:18081/connections/conn_linear/proxy/mcp"
    );
    assert_eq!(
        upstream.headers().get(connector_client::BASE_URL_OVERRIDE),
        Some(&http::HeaderValue::from_static("https://mcp.linear.app"))
    );
    assert!(upstream.is_macro_service());
    assert_eq!(
        source.supports(&app("linear")).await.unwrap(),
        Some(Surfaces::new(true, true))
    );

    assert!(held("notion").mcp.is_none());
}

/// Dialing Linear in process opens the session at the server's path under
/// the proxy, with the override and a connector token on the request.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn dialing_a_rest_connection_serving_mcp_sends_the_override(pool: PgPool) {
    use axum::routing::post;

    let (sender, received) = tokio::sync::oneshot::channel();
    let sender = Arc::new(Mutex::new(Some(sender)));
    let router = axum::Router::new().route(
        "/connections/conn_linear/proxy/mcp",
        post(move |headers: http::HeaderMap| async move {
            let read = |name: &str| {
                headers
                    .get(name)
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned)
            };
            if let Some(sender) = sender.lock().unwrap().take() {
                let _ = sender.send((
                    read("authorization"),
                    read(connector_client::BASE_URL_OVERRIDE),
                ));
            }
            http::StatusCode::UNAUTHORIZED
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    store(&pool, "conn_linear", "linear", "linear").await;
    let source = ConnectorServiceSource::new(
        Arc::new(FakeService::with_catalog()),
        Arc::new(CountingTokens::default()),
        ConnectorConnectionsRepo::new(pool.clone()),
        ConnectorServiceSettings {
            service_url: Url::parse(&format!("http://127.0.0.1:{port}")).unwrap(),
            app_origin: Url::parse(APP_ORIGIN).unwrap(),
            callback_origin: None,
        },
        reqwest::Client::new(),
    );
    let mcp = source.connections(&owner()).await.unwrap()[0]
        .mcp
        .clone()
        .unwrap();

    assert!(mcp.dial().await.is_err());
    let (authorization, base) = received.await.unwrap();
    assert_eq!(authorization.as_deref(), Some("Bearer token-1"));
    assert_eq!(base.as_deref(), Some("https://mcp.linear.app"));
}

/// An in-process session's requests carry the trace of the span that
/// dialed it: rmcp sends from its own task, so the proxy span would
/// otherwise start a trace of its own.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn dialing_carries_the_dialers_trace_context(pool: PgPool) {
    use axum::routing::post;
    use opentelemetry::trace::{TraceContextExt as _, TracerProvider as _};
    use tracing::Instrument as _;
    use tracing_opentelemetry::OpenTelemetrySpanExt as _;
    use tracing_subscriber::layer::SubscriberExt as _;

    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder().build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let _subscriber = tracing::subscriber::set_default(subscriber);
    tracing::callsite::rebuild_interest_cache();

    let (sender, received) = tokio::sync::oneshot::channel();
    let sender = Arc::new(Mutex::new(Some(sender)));
    let router = axum::Router::new().route(
        "/connections/conn_mcp/proxy/",
        post(move |headers: http::HeaderMap| async move {
            if let Some(sender) = sender.lock().unwrap().take() {
                let _ = sender.send(
                    headers
                        .get("traceparent")
                        .and_then(|value| value.to_str().ok())
                        .map(str::to_owned),
                );
            }
            http::StatusCode::UNAUTHORIZED
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    store(&pool, "conn_mcp", "notion-mcp", "notion").await;
    let source = ConnectorServiceSource::new(
        Arc::new(FakeService::with_catalog()),
        Arc::new(CountingTokens::default()),
        ConnectorConnectionsRepo::new(pool.clone()),
        ConnectorServiceSettings {
            service_url: Url::parse(&format!("http://127.0.0.1:{port}")).unwrap(),
            app_origin: Url::parse(APP_ORIGIN).unwrap(),
            callback_origin: None,
        },
        reqwest::Client::new(),
    );
    let mcp = source.connections(&owner()).await.unwrap()[0]
        .mcp
        .clone()
        .unwrap();

    let span = tracing::info_span!("chat");
    let trace_id = span.context().span().span_context().trace_id().to_string();
    assert!(mcp.dial().instrument(span).await.is_err());

    let traceparent = received.await.unwrap().expect("the request is traced");
    assert!(
        traceparent.contains(&trace_id),
        "{traceparent} in {trace_id}"
    );
}
