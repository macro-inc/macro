use super::*;
use chrono::{TimeDelta, Utc};
use integrations_outbound::app_metadata::ShippedMetadata;
use integrations_outbound::hosted_apps::MacroAppIds;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use sqlx::PgPool;
use url::Url;

const USER: &str = "macro|owner@example.com";

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(USER).unwrap().into_owned()
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

/// The toolkit `slug`.
fn toolkit(slug: &str) -> SourceAppId {
    SourceAppId::parse(slug).unwrap()
}

/// Start connecting the toolkit `slug`.
async fn connect(composio: &ComposioSource, slug: &str) -> Result<ConnectStep, Report> {
    composio
        .connect(ConnectRequest {
            user: &user(),
            target: ConnectTarget::App(&toolkit(slug)),
            connecting: integrations_core::models::ConnectingFor::Themselves,
        })
        .await
}

/// The user's return from Composio's page for the toolkit `slug`, and the
/// connection it recorded.
async fn complete(
    composio: &ComposioSource,
    slug: &str,
) -> Result<SourceConnection<McpServer>, Report> {
    let finished = composio
        .finish(Finish::Returned {
            user: &user(),
            app: &toolkit(slug),
        })
        .await?
        .expect("Composio answers a return");
    assert_eq!(finished.user, user());
    Ok(composio
        .connections(&user())
        .await?
        .into_iter()
        .find(|connection| connection.key == finished.key)
        .expect("the recorded connection is listed"))
}

fn listed(id: &str, minutes_ago: i64) -> ListedAccount {
    ListedAccount {
        id: id.to_owned(),
        auth_config_id: "ac_notion".to_owned(),
        status: AccountStatus::Active,
        created_at: Utc::now() - TimeDelta::minutes(minutes_ago),
    }
}

/// Composio as far as the source needs it: the accounts it lists, their
/// statuses, and what was deleted, minted and ended through it.
#[derive(Default)]
struct FakeComposio {
    /// The account a connect link names as the one it makes.
    link_account: Option<&'static str>,
    listed: Vec<ListedAccount>,
    /// Each account's status; `None` reads as Composio being down.
    statuses: Option<HashMap<String, AccountStatus>>,
    /// Whether deleting an account fails, as Composio being down would.
    delete_down: bool,
    /// Whether a session's server refuses it (else it fails to open for
    /// another reason).
    dial_refused: bool,
    status_reads: Mutex<usize>,
    deleted: Mutex<Vec<String>>,
    minted: Mutex<usize>,
    ended: Mutex<Vec<String>>,
}

impl FakeComposio {
    fn deleted(&self) -> Vec<String> {
        self.deleted.lock().unwrap().clone()
    }

    fn minted(&self) -> usize {
        *self.minted.lock().unwrap()
    }
}

#[async_trait::async_trait]
impl ComposioVendor for FakeComposio {
    async fn connect_link(
        &self,
        _user: &MacroUserIdStr<'static>,
        app: &ComposioApp,
    ) -> Result<ConnectLink, Report> {
        Ok(ConnectLink {
            redirect_url: Url::parse(&format!(
                "https://connect.composio.dev/link/{}",
                app.auth_config_id.as_str()
            ))
            .unwrap(),
            expires_at: "2026-12-09T12:30:00Z".to_owned(),
            connected_account_id: self
                .link_account
                .map(|account| ComposioId::parse(account).unwrap()),
        })
    }

    async fn accounts(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ComposioApp,
    ) -> Result<Vec<ListedAccount>, Report> {
        Ok(self.listed.clone())
    }

    async fn auth_configs(&self) -> Result<Vec<AuthConfig>, Report> {
        Ok(["notion", "asana"]
            .into_iter()
            .map(|toolkit| AuthConfig {
                id: ComposioId::parse(&format!("ac_{toolkit}")).unwrap(),
                toolkit: ComposioId::parse(toolkit).unwrap(),
                logo: (toolkit == "notion")
                    .then(|| "https://logos.composio.dev/api/notion".to_owned()),
            })
            .collect())
    }

    async fn statuses(
        &self,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<HashMap<String, AccountStatus>, Report> {
        *self.status_reads.lock().unwrap() += 1;
        self.statuses
            .clone()
            .ok_or_else(|| rootcause::report!("Composio unavailable"))
    }

    async fn delete_account(&self, account: &ComposioId) -> Result<(), Report> {
        if self.delete_down {
            return Err(rootcause::report!("Composio unavailable"));
        }
        self.deleted
            .lock()
            .unwrap()
            .push(account.as_str().to_owned());
        Ok(())
    }

    async fn tool_session(
        &self,
        _user: &MacroUserIdStr<'static>,
        _toolkit: &ComposioId,
        _account: &ComposioId,
    ) -> Result<ToolSession, Report> {
        let mut minted = self.minted.lock().unwrap();
        *minted += 1;
        Ok(ToolSession {
            session_id: format!("trs_{minted}"),
            mcp_url: Url::parse(&format!(
                "https://backend.composio.dev/tool_router/trs_{minted}/mcp"
            ))
            .unwrap(),
        })
    }

    async fn end_tool_session(&self, session_id: &str) {
        self.ended.lock().unwrap().push(session_id.to_owned());
    }

    async fn dial(&self, _session: &ToolSession) -> Result<McpServer, Report> {
        if self.dial_refused {
            return Err(Report::new(SessionRefused).into_dynamic());
        }
        Err(rootcause::report!("the session's server did not answer"))
    }

    fn mcp_headers(&self, _mcp_url: &Url) -> Result<HeaderMap, Report> {
        let mut headers = HeaderMap::new();
        headers.insert("x-api-key", http::HeaderValue::from_static("key"));
        Ok(headers)
    }

    async fn proxy(
        &self,
        _target: &ProxyTarget,
        _request: ApiRequest,
    ) -> Result<ApiResponse, Report> {
        Ok(ApiResponse {
            status: http::StatusCode::OK,
            headers: http::HeaderMap::new(),
            body: "{}".to_owned(),
        })
    }
}

/// Started links, in memory.
#[derive(Default)]
struct MemoryLinks(Mutex<HashMap<(String, ConnectorId), StartedLink>>);

#[async_trait::async_trait]
impl ComposioLinks for MemoryLinks {
    async fn save(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        link: &StartedLink,
    ) -> Result<(), Report> {
        self.0
            .lock()
            .unwrap()
            .insert((user.as_ref().to_owned(), app.clone()), link.clone());
        Ok(())
    }

    async fn latest(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<StartedLink>, Report> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .get(&(user.as_ref().to_owned(), app.clone()))
            .cloned())
    }
}

fn source(pool: PgPool, vendor: Arc<FakeComposio>) -> ComposioSource {
    let apps = Arc::new(ComposioAppCatalog::new(
        vendor.clone(),
        Arc::new(MacroAppIds::load().unwrap()),
        Arc::new(ShippedMetadata::load().unwrap()),
    ));
    ComposioSource::new(
        vendor,
        ComposioRepo::new(pool),
        apps,
        Arc::new(MemoryLinks::default()),
    )
}

/// Start connecting Notion, as the app does before it polls.
async fn start_notion(composio: &ComposioSource) {
    connect(composio, "notion").await.unwrap();
}

fn is_not_found(error: &Report) -> bool {
    matches!(
        error.downcast_current_context::<SourceRefusal>(),
        Some(SourceRefusal::NotFound(_))
    )
}

async fn hold(pool: &PgPool, slug: &str, account: &str) {
    ComposioRepo::new(pool.clone())
        .upsert(&ComposioRow {
            integration_id: None,
            user: user(),
            app_slug: slug.to_owned(),
            server_name: slug.to_owned(),
            auth_config_id: format!("ac_{slug}"),
            connected_account_id: account.to_owned(),
            enabled: true,
        })
        .await
        .unwrap();
}

fn active(accounts: &[&str]) -> Option<HashMap<String, AccountStatus>> {
    Some(
        accounts
            .iter()
            .map(|account| ((*account).to_owned(), AccountStatus::Active))
            .collect(),
    )
}

/// Every app has an icon: the one Macro ships for the app (Notion's own,
/// over Composio's logo), else the toolkit's logo, else a monogram of its
/// name.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn every_app_has_its_logo_or_a_monogram(pool: PgPool) {
    let composio = source(pool, Arc::default());

    let apps = composio.apps().await.unwrap();

    let icons: Vec<(&str, &str)> = apps
        .iter()
        .map(|app| (app.id.as_str(), app.icon.as_str()))
        .collect();
    assert_eq!(icons.len(), 2);
    assert_eq!(
        icons[1],
        ("notion", "https://www.notion.com/front-static/logo-ios.png")
    );
    assert_eq!(
        apps[0].icon,
        integrations_outbound::icons::monogram("Asana")
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn connecting_opens_composios_link_for_an_app_it_serves_only(pool: PgPool) {
    let composio = source(pool, Arc::default());

    let step = connect(&composio, "notion").await.unwrap();
    // A toolkit with no enabled auth config is the project's setup.
    let refused = connect(&composio, "figma").await.unwrap_err();

    assert_eq!(
        step,
        ConnectStep::OpenUrl(Url::parse("https://connect.composio.dev/link/ac_notion").unwrap())
    );
    assert!(matches!(
        refused.downcast_current_context::<SourceRefusal>(),
        Some(SourceRefusal::Misconfigured)
    ));
}

/// The account the user's link made is stored, even with a newer one
/// listed; every other active one, and the one the row held before, is
/// deleted at Composio.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn completing_stores_the_links_account_and_deletes_the_rest(pool: PgPool) {
    hold(&pool, "notion", "ca_old").await;
    let vendor = Arc::new(FakeComposio {
        link_account: Some("ca_linked"),
        listed: vec![
            listed("ca_older", 10),
            listed("ca_linked", 1),
            listed("ca_other_tab", 0),
        ],
        ..FakeComposio::default()
    });
    let composio = source(pool.clone(), vendor.clone());
    start_notion(&composio).await;

    let connection = complete(&composio, "notion").await.unwrap();

    assert_eq!(connection.id, ConnectionRef::new("ca_linked"));
    assert_eq!(connection.key, ConnectorKey::App(app("notion")));
    assert_eq!(connection.grant, GrantState::Working);
    assert_eq!(
        connection
            .api
            .as_ref()
            .and_then(|api| api.traits().identity),
        Some("ca_linked")
    );
    let rows = ComposioRepo::new(pool).list(&user()).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].connected_account_id, "ca_linked");
    assert_eq!(rows[0].server_name, "notion", "the user's name is kept");
    let mut deleted = vendor.deleted();
    deleted.sort();
    assert_eq!(deleted, ["ca_old", "ca_older", "ca_other_tab"]);

    // A repeated poll completes the same way: the link stays until it
    // expires.
    let again = complete(&composio, "notion").await.unwrap();
    assert_eq!(
        again.api.as_ref().and_then(|api| api.traits().identity),
        Some("ca_linked")
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn completing_before_composio_lists_an_account_is_not_found(pool: PgPool) {
    let composio = source(pool, Arc::default());
    start_notion(&composio).await;

    let error = complete(&composio, "notion").await.unwrap_err();

    assert!(is_not_found(&error));
}

/// An older active account (one a failed remove left, or another tab's)
/// never completes the connect at once: the poll waits for the link's own,
/// and nothing is stored or deleted meanwhile.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn an_older_active_account_does_not_complete_the_connect(pool: PgPool) {
    let vendor = Arc::new(FakeComposio {
        link_account: Some("ca_linked"),
        listed: vec![listed("ca_left_behind", 30)],
        ..FakeComposio::default()
    });
    let composio = source(pool.clone(), vendor.clone());
    start_notion(&composio).await;

    let error = complete(&composio, "notion").await.unwrap_err();

    assert!(is_not_found(&error));
    assert!(
        ComposioRepo::new(pool)
            .list(&user())
            .await
            .unwrap()
            .is_empty()
    );
    assert!(vendor.deleted().is_empty());
}

/// When Composio names no account for the link, only one made since the
/// link was asked for completes it.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn without_a_named_account_only_one_made_since_the_link_completes(pool: PgPool) {
    let before = Arc::new(FakeComposio {
        listed: vec![listed("ca_left_behind", 30)],
        ..FakeComposio::default()
    });
    let composio = source(pool.clone(), before);
    start_notion(&composio).await;
    let error = complete(&composio, "notion").await.unwrap_err();
    assert!(is_not_found(&error));

    let after = Arc::new(FakeComposio {
        listed: vec![listed("ca_left_behind", 30), listed("ca_made", -1)],
        ..FakeComposio::default()
    });
    let composio = source(pool.clone(), after);
    start_notion(&composio).await;
    let connection = complete(&composio, "notion").await.unwrap();
    assert_eq!(
        connection
            .api
            .as_ref()
            .and_then(|api| api.traits().identity),
        Some("ca_made")
    );
}

/// Completing with no link started (or one expired) is not found, whatever
/// Composio lists.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn completing_without_a_started_link_is_not_found(pool: PgPool) {
    let vendor = Arc::new(FakeComposio {
        listed: vec![listed("ca_1", -1)],
        ..FakeComposio::default()
    });
    let composio = source(pool, vendor);

    let error = complete(&composio, "notion").await.unwrap_err();

    assert!(is_not_found(&error));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn removing_deletes_at_composio_then_the_row(pool: PgPool) {
    hold(&pool, "notion", "ca_1").await;
    let vendor = Arc::new(FakeComposio::default());
    let composio = source(pool.clone(), vendor.clone());

    composio
        .remove(
            &user(),
            &ConnectorKey::App(app("notion")),
            RemoveMode::BestEffort,
        )
        .await
        .unwrap();

    assert_eq!(vendor.deleted(), ["ca_1"]);
    assert!(
        ComposioRepo::new(pool)
            .list(&user())
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn closing_keeps_the_row_when_composio_wont_delete(pool: PgPool) {
    hold(&pool, "notion", "ca_1").await;
    let vendor = Arc::new(FakeComposio {
        delete_down: true,
        ..FakeComposio::default()
    });
    let composio = source(pool.clone(), vendor);
    let key = ConnectorKey::App(app("notion"));

    assert!(
        composio
            .remove(&user(), &key, RemoveMode::MustRevoke)
            .await
            .is_err()
    );
    assert_eq!(
        ComposioRepo::new(pool.clone())
            .list(&user())
            .await
            .unwrap()
            .len(),
        1
    );

    // Removing by hand goes on anyway.
    composio
        .remove(&user(), &key, RemoveMode::BestEffort)
        .await
        .unwrap();
    assert!(
        ComposioRepo::new(pool)
            .list(&user())
            .await
            .unwrap()
            .is_empty()
    );
}

async fn connections(composio: &ComposioSource) -> Vec<SourceConnection<McpServer>> {
    composio.connections(&user()).await.unwrap()
}

async fn connection(composio: &ComposioSource) -> SourceConnection<McpServer> {
    connections(composio).await.into_iter().next().unwrap()
}

/// The grant follows Composio's account status: active works, expired or
/// gone needs reauth, and an outage at Composio hides nothing. The
/// statuses are read once a minute per user.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn the_grant_follows_the_accounts_status_at_composio(pool: PgPool) {
    hold(&pool, "notion", "ca_active").await;
    hold(&pool, "asana", "ca_expired").await;

    let mut statuses = active(&["ca_active"]).unwrap();
    statuses.insert("ca_expired".to_owned(), AccountStatus::Expired);
    let vendor = Arc::new(FakeComposio {
        statuses: Some(statuses),
        ..FakeComposio::default()
    });
    let composio = source(pool.clone(), vendor.clone());
    let grants: HashMap<String, GrantState> = connections(&composio)
        .await
        .into_iter()
        .map(|connection| (connection.key.to_string(), connection.grant))
        .collect();
    assert_eq!(grants["notion"], GrantState::Working);
    assert_eq!(grants["asana"], GrantState::Dead);
    connections(&composio).await;
    assert_eq!(*vendor.status_reads.lock().unwrap(), 1, "cached");

    let gone = source(
        pool.clone(),
        Arc::new(FakeComposio {
            statuses: active(&[]),
            ..FakeComposio::default()
        }),
    );
    assert!(
        connections(&gone)
            .await
            .iter()
            .all(|connection| connection.grant == GrantState::Dead)
    );

    let down = source(pool, Arc::default());
    assert!(
        connections(&down)
            .await
            .iter()
            .all(|connection| connection.grant == GrantState::Working)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_user_with_no_rows_never_asks_composio(pool: PgPool) {
    let vendor = Arc::new(FakeComposio::default());
    let composio = source(pool, vendor.clone());

    assert!(connections(&composio).await.is_empty());
    assert_eq!(*vendor.status_reads.lock().unwrap(), 0);
}

/// The egress proxy gets the session's server and the API key header; a
/// second ask reuses the session.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn upstream_carries_a_cached_session_and_the_key_header(pool: PgPool) {
    hold(&pool, "notion", "ca_1").await;
    let vendor = Arc::new(FakeComposio {
        statuses: active(&["ca_1"]),
        ..FakeComposio::default()
    });
    let composio = source(pool, vendor.clone());
    let mcp = connection(&composio).await.mcp.unwrap();

    let first = mcp.upstream().await.unwrap();
    let second = mcp.upstream().await.unwrap();

    assert_eq!(first.bearer(), None);
    assert_eq!(first.headers().get("x-api-key").unwrap(), "key");
    assert_eq!(
        first.url().as_str(),
        "https://backend.composio.dev/tool_router/trs_1/mcp"
    );
    assert_eq!(second.url(), first.url());
    assert_eq!(vendor.minted(), 1);
}

/// A session Composio refuses is forgotten but never ended (the egress
/// proxy may hold it), and one new session is minted for one more try.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_refused_session_is_minted_anew_once_and_never_ended(pool: PgPool) {
    hold(&pool, "notion", "ca_1").await;
    let vendor = Arc::new(FakeComposio {
        dial_refused: true,
        ..FakeComposio::default()
    });
    let composio = source(pool, vendor.clone());
    let mcp = connection(&composio).await.mcp.unwrap();
    mcp.upstream().await.unwrap();

    assert!(mcp.dial().await.is_err());

    assert_eq!(vendor.minted(), 2);
    assert!(vendor.ended.lock().unwrap().is_empty());
    assert!(
        mcp.upstream()
            .await
            .unwrap()
            .url()
            .as_str()
            .contains("trs_3")
    );
}

/// Any other dial failure drops the cached session without ending it or
/// retrying at once: the next call mints anew.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_dial_that_fails_otherwise_drops_the_session(pool: PgPool) {
    hold(&pool, "notion", "ca_1").await;
    let vendor = Arc::new(FakeComposio::default());
    let composio = source(pool, vendor.clone());
    let mcp = connection(&composio).await.mcp.unwrap();
    mcp.upstream().await.unwrap();

    assert!(mcp.dial().await.is_err());

    assert_eq!(vendor.minted(), 1);
    assert!(
        mcp.upstream()
            .await
            .unwrap()
            .url()
            .as_str()
            .contains("trs_2")
    );
}

/// The egress proxy reports a failed call through an upstream: its session
/// is forgotten, and the next ask mints a fresh one. A report about a
/// session already replaced leaves the new one cached.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_failure_the_egress_proxy_reports_drops_that_session_only(pool: PgPool) {
    hold(&pool, "notion", "ca_1").await;
    let vendor = Arc::new(FakeComposio::default());
    let composio = source(pool, vendor.clone());
    let mcp = connection(&composio).await.mcp.unwrap();

    let first = mcp.upstream().await.unwrap();
    first
        .on_failure()
        .expect("Composio asks to hear failures")
        .report();
    let second = mcp.upstream().await.unwrap();
    first.on_failure().unwrap().report();
    let third = mcp.upstream().await.unwrap();

    assert_ne!(first.url(), second.url());
    assert_eq!(second.url(), third.url());
    assert_eq!(vendor.minted(), 2);
}

/// Removing ends the account's cached session.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn removing_ends_the_cached_session(pool: PgPool) {
    hold(&pool, "notion", "ca_1").await;
    let vendor = Arc::new(FakeComposio::default());
    let composio = source(pool, vendor.clone());
    connection(&composio)
        .await
        .mcp
        .unwrap()
        .upstream()
        .await
        .unwrap();

    composio
        .remove(
            &user(),
            &ConnectorKey::App(app("notion")),
            RemoveMode::BestEffort,
        )
        .await
        .unwrap();

    assert_eq!(*vendor.ended.lock().unwrap(), ["trs_1"]);
}

/// A row for an app Composio no longer serves provides nothing, but is listed so
/// closing the account still deletes it at Composio.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_row_for_an_app_composio_no_longer_serves_provides_nothing_but_is_listed(pool: PgPool) {
    hold(&pool, "box", "ca_b1").await;
    let composio = source(pool, Arc::default());

    let held = connection(&composio).await;

    assert_eq!(held.key, ConnectorKey::App(app("box")));
    assert!(held.mcp.is_none() && held.api.is_none());
}

/// Composio's own catalog: the toolkit of every enabled auth config, with
/// MCP tools and the REST API.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn its_catalog_is_every_app_it_serves(pool: PgPool) {
    let composio = source(pool, Arc::default());

    let apps = Source::apps(&composio).await.unwrap();
    let notion = apps
        .iter()
        .find(|listed| listed.id.as_str() == "notion")
        .unwrap();
    assert!(
        notion
            .endpoints
            .contains(&integrations_core::serving::EndpointName::api())
    );
    assert!(!apps.iter().any(|listed| listed.id.as_str() == "figma"));
}

/// Through the real Composio client: a session's MCP server gets the API
/// key as `x-api-key`.
#[tokio::test]
async fn dialing_a_session_sends_the_api_key() {
    use crate::api::ComposioConfig;
    use rmcp::model::{ServerCapabilities, ServerConfig};
    use rmcp::transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    };
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[derive(Clone)]
    struct Tools;
    impl rmcp::ServerHandler for Tools {
        fn get_info(&self) -> ServerConfig {
            ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
        }
    }

    let keys = Arc::new(Mutex::new(Vec::new()));
    let seen = keys.clone();
    let mut config = StreamableHttpServerConfig::default();
    config.json_response = true;
    let mcp = axum::Router::new()
        .nest_service(
            "/mcp",
            StreamableHttpService::new(
                || Ok(Tools),
                Arc::new(LocalSessionManager::default()),
                config,
            ),
        )
        .layer(axum::middleware::from_fn(
            move |request: axum::extract::Request, next: axum::middleware::Next| {
                let seen = seen.clone();
                async move {
                    let key = request
                        .headers()
                        .get("x-api-key")
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or_default()
                        .to_owned();
                    seen.lock().unwrap().push(key);
                    next.run(request).await
                }
            },
        ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, mcp).await.unwrap() });

    let composio = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v3.1/tool_router/session"))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "session_id": "trs_1",
            "mcp": { "type": "http", "url": format!("http://{address}/mcp") },
            "tool_router_tools": [],
            "config": {},
            "config_version": 1,
        })))
        .mount(&composio)
        .await;
    let client = ComposioClient::new(
        ComposioConfig {
            api_key: "composio-test-key".to_owned(),
            api_url: Url::parse(&composio.uri()).unwrap(),
        },
        macro_env::Environment::Develop,
    )
    .unwrap();
    let connection = ComposioAppConnection {
        vendor: Arc::new(client),
        sessions: Arc::default(),
        user: user(),
        toolkit: ComposioId::parse("notion").unwrap(),
        target: ProxyTarget {
            app: app("notion"),
            account: ComposioId::parse("ca_1").unwrap(),
        },
    };

    assert!(connection.dial().await.is_ok());
    assert!(connection.dial().await.is_ok());

    assert_eq!(composio.received_requests().await.unwrap().len(), 1);
    let keys = keys.lock().unwrap().clone();
    assert!(!keys.is_empty());
    assert!(keys.iter().all(|key| key == "composio-test-key"));
}

/// Every call through the connection, and the upstream the egress proxy
/// stamps, say who serves it: Composio, its app, and its own connection id.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn every_call_says_who_served_it(pool: PgPool) {
    hold(&pool, "notion", "ca_active").await;
    let vendor = Arc::new(FakeComposio::default());
    let held = source(pool, vendor);
    let connection = connection(&held).await;
    let request = ApiRequest {
        method: http::Method::GET,
        url: "https://api.example.com/v1/me".to_owned(),
        headers: http::HeaderMap::new(),
        body: None,
    };

    let answer = connection.api.unwrap().call(request).await.unwrap();
    let upstream = connection.mcp.unwrap().upstream().await.unwrap();

    assert_eq!(answer.by.source, crate::ID);
    assert_eq!(answer.by.connection.as_str(), "ca_active");
    assert_eq!(answer.by.upstream_request_id, None);
    assert_eq!(upstream.served_by(), &answer.by);
}

/// Composio through the trait: what it declares, connecting and coming
/// back (a redirect is never Composio's), the connection listed under its
/// toolkit, a call that says who served it, a change, its holder, and its
/// removal.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_connection_lives_through_the_source_trait(pool: PgPool) {
    let vendor = Arc::new(FakeComposio {
        link_account: Some("ca_new"),
        listed: vec![listed("ca_new", 0)],
        statuses: active(&["ca_new"]),
        ..FakeComposio::default()
    });
    let composio = source(pool.clone(), vendor.clone());
    assert_eq!(composio.info(), INFO);
    assert_eq!(composio.info().id.as_str(), "composio");
    assert!(composio.info().provider.third_party);
    assert!(!composio.info().api.downloads);

    connect(&composio, "notion").await.unwrap();
    let redirect = integrations_core::models::ConnectRedirect {
        state: "s".to_owned(),
        code: Some("c".to_owned()),
        iss: None,
        error: None,
    };
    assert_eq!(
        composio
            .finish(Finish::Redirect {
                redirect: &redirect,
                may_finish: None,
            })
            .await
            .unwrap(),
        None
    );
    let held = complete(&composio, "notion").await.unwrap();
    assert_eq!(held.apps, [toolkit("notion")]);
    assert_eq!(held.id, ConnectionRef::new("ca_new"));
    let api = held.api.unwrap();
    assert!(!api.traits().downloads);
    let answer = api
        .call(ApiRequest {
            method: http::Method::GET,
            url: "https://api.notion.com/v1/users/me".to_owned(),
            headers: http::HeaderMap::new(),
            body: None,
        })
        .await
        .unwrap();
    assert_eq!(answer.by.connection.as_str(), "ca_new");
    assert_eq!(answer.by.app.as_str(), "notion");

    let key = held.key;
    assert_eq!(
        composio.holders(&[toolkit("notion")]).await.unwrap(),
        [user()]
    );
    composio
        .update(&user(), &key, &ConnectionChange::Enabled(false))
        .await
        .unwrap();
    composio
        .update(&user(), &key, &ConnectionChange::Name("Wiki".to_owned()))
        .await
        .unwrap();
    let held = connection(&composio).await;
    assert!(!held.enabled);
    assert_eq!(held.name, "Wiki");
    assert!(
        composio
            .holders(&[toolkit("notion")])
            .await
            .unwrap()
            .is_empty()
    );

    composio
        .remove(&user(), &key, RemoveMode::BestEffort)
        .await
        .unwrap();
    assert!(composio.connections(&user()).await.unwrap().is_empty());
    assert_eq!(vendor.deleted(), ["ca_new"]);
    let gone = composio
        .update(&user(), &key, &ConnectionChange::Enabled(true))
        .await
        .unwrap_err();
    assert!(is_not_found(&gone));
}

/// A row stored under Macro's app id (`google_drive`) counts as a holder of
/// its toolkit (`googledrive`), and with no enabled auth config for it still
/// names that toolkit.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_row_under_macros_app_id_counts_for_its_toolkit(pool: PgPool) {
    hold(&pool, "google_drive", "ca_drive").await;
    let composio = source(pool, Arc::default());

    assert_eq!(
        composio.holders(&[toolkit("googledrive")]).await.unwrap(),
        [user()]
    );
    let held = connection(&composio).await;
    assert_eq!(held.key, ConnectorKey::App(app("google_drive")));
    assert_eq!(held.apps, [toolkit("googledrive")]);
}

/// A row whose auth config is no longer enabled provides nothing, even when
/// another config serves its app now: its account belongs to the old one.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_row_under_a_retired_auth_config_provides_nothing(pool: PgPool) {
    ComposioRepo::new(pool.clone())
        .upsert(&ComposioRow {
            integration_id: None,
            user: user(),
            app_slug: "notion".to_owned(),
            server_name: "notion".to_owned(),
            auth_config_id: "ac_notion_retired".to_owned(),
            connected_account_id: "ca_old".to_owned(),
            enabled: true,
        })
        .await
        .unwrap();
    let composio = source(pool, Arc::default());

    let held = connection(&composio).await;

    assert_eq!(held.key, ConnectorKey::App(app("notion")));
    assert_eq!(held.apps, [toolkit("notion")]);
    assert!(held.mcp.is_none() && held.api.is_none());
}

/// A Slack connection made under Composio's `slack` toolkit reads as a
/// connection to the `slackbot` toolkit that serves Slack now, so the
/// catalog counts it for Slack and asks for it to be made again.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_slack_toolkit_row_reads_as_slackbot(pool: PgPool) {
    hold(&pool, "slack", "ca_slack").await;
    let composio = source(pool, Arc::default());

    let held = connection(&composio).await;

    assert_eq!(held.key, ConnectorKey::App(app("slack")));
    assert_eq!(held.apps, [toolkit("slackbot")]);
    assert!(held.mcp.is_none() && held.api.is_none());
}
