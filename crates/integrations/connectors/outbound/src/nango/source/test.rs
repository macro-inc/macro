use super::*;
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

fn listed(id: &str, minutes_ago: i64) -> ListedConnection {
    ListedConnection {
        connection_id: id.to_owned(),
        provider_config_key: "hubspot".to_owned(),
        created: Utc::now() - TimeDelta::minutes(minutes_ago),
    }
}

/// Nango as far as the source needs it: the connections it lists, and what
/// was deleted, minted and ended through it.
#[derive(Default)]
struct FakeNango {
    listed: Vec<ListedConnection>,
    /// How long each minted session lives.
    session_life: Option<TimeDelta>,
    /// Whether deleting a connection fails, as Nango being down would.
    delete_down: bool,
    /// Whether a session's server refuses its token (else it fails to open
    /// for another reason).
    dial_refused: bool,
    deleted: Mutex<Vec<String>>,
    minted: Mutex<Vec<Vec<String>>>,
    ended: Mutex<Vec<String>>,
}

impl FakeNango {
    fn deleted(&self) -> Vec<String> {
        self.deleted.lock().unwrap().clone()
    }

    fn minted(&self) -> usize {
        self.minted.lock().unwrap().len()
    }
}

#[async_trait::async_trait]
impl NangoVendor for FakeNango {
    async fn connect_session(
        &self,
        _user: &MacroUserIdStr<'static>,
        app: &NangoApp,
    ) -> Result<ConnectSession, Report> {
        Ok(ConnectSession {
            token: format!("nc_{}", app.integration_key.as_str()),
            expires_at: "2026-12-08T12:30:00Z".to_owned(),
            connect_link: Url::parse("https://connect.nango.dev/?session_token=nc").unwrap(),
        })
    }

    async fn connections(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &NangoApp,
    ) -> Result<Vec<ListedConnection>, Report> {
        Ok(self.listed.clone())
    }

    async fn delete_connection(
        &self,
        _integration_key: &IntegrationKey,
        connection_id: &NangoConnectionId,
    ) -> Result<(), Report> {
        if self.delete_down {
            return Err(rootcause::report!("Nango unavailable"));
        }
        self.deleted
            .lock()
            .unwrap()
            .push(connection_id.as_str().to_owned());
        Ok(())
    }

    async fn agent_session(
        &self,
        _integration_key: &IntegrationKey,
        connection_id: &NangoConnectionId,
        pinned: &[&str],
    ) -> Result<AgentSession, Report> {
        let mut minted = self.minted.lock().unwrap();
        minted.push(pinned.iter().map(|tool| (*tool).to_owned()).collect());
        let number = minted.len();
        Ok(AgentSession {
            session_id: format!("s{number}"),
            session_token: format!("token-{}-{number}", connection_id.as_str()),
            mcp_url: Url::parse(&format!("https://api.nango.dev/session/s{number}/mcp")).unwrap(),
            expires_at: Utc::now() + self.session_life.unwrap_or(TimeDelta::days(1)),
        })
    }

    async fn end_agent_session(&self, session_id: &str) {
        self.ended.lock().unwrap().push(session_id.to_owned());
    }

    async fn dial(&self, _session: &AgentSession) -> Result<McpServer, Report> {
        if self.dial_refused {
            return Err(Report::new(SessionRefused).into_dynamic());
        }
        Err(rootcause::report!("the session's server did not answer"))
    }

    async fn proxy(
        &self,
        _target: &ProxyTarget,
        _request: ApiRequest,
    ) -> Result<ApiResponse, Report> {
        Err(rootcause::report!("not called"))
    }

    async fn proxy_bytes(
        &self,
        _target: &ProxyTarget,
        _request: ApiRequest,
        _limit: u64,
    ) -> Result<ApiBytesResponse, Report> {
        Err(rootcause::report!("not called"))
    }
}

fn apps() -> Vec<NangoApp> {
    let settings = crate::nango::default_apps();
    settings
        .iter()
        .map(|settings| NangoApp::new(settings, format!("{} (Nango)", settings.app)).unwrap())
        .collect()
}

fn source(pool: PgPool, vendor: Arc<FakeNango>) -> NangoSource {
    NangoSource::new(vendor, NangoRepo::new(pool), apps()).unwrap()
}

async fn hold(pool: &PgPool, slug: &str, connection_id: &str) {
    NangoRepo::new(pool.clone())
        .upsert(&NangoRow {
            user: user(),
            app_slug: slug.to_owned(),
            server_name: slug.to_owned(),
            integration_key: slug.to_owned(),
            connection_id: connection_id.to_owned(),
            enabled: true,
        })
        .await
        .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn connecting_opens_nangos_connect_ui_for_an_allowlisted_app_only(pool: PgPool) {
    let nango = source(pool, Arc::default());

    let step = nango
        .start_connect(&user(), &ConnectorKey::App(app("microsoft_teams")))
        .await
        .unwrap();
    let refused = nango
        .start_connect(&user(), &ConnectorKey::App(app("asana")))
        .await
        .unwrap_err();

    assert!(matches!(
        step,
        ConnectStep::NangoConnect { ref token, .. } if token == "nc_microsoft-teams"
    ));
    assert!(matches!(
        refused.downcast_current_context::<SourceRefusal>(),
        Some(SourceRefusal::Unsupported(_))
    ));
}

/// The newest connection Nango lists is stored; every other one, and the
/// one the row held before, is deleted at Nango.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn completing_stores_the_newest_connection_and_deletes_the_rest(pool: PgPool) {
    hold(&pool, "hubspot", "old").await;
    let vendor = Arc::new(FakeNango {
        listed: vec![listed("older", 10), listed("newest", 1)],
        ..FakeNango::default()
    });
    let nango = source(pool.clone(), vendor.clone());

    let connection = nango
        .complete_connect(&user(), &app("hubspot"))
        .await
        .unwrap();

    assert_eq!(connection.source, SourceKind::Nango);
    assert_eq!(connection.key, ConnectorKey::App(app("hubspot")));
    assert_eq!(
        connection
            .api
            .as_ref()
            .and_then(|api| api.credential_identity()),
        Some("newest")
    );
    let rows = NangoRepo::new(pool).list(&user()).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].connection_id, "newest");
    assert_eq!(rows[0].server_name, "hubspot", "the user's name is kept");
    let mut deleted = vendor.deleted();
    deleted.sort();
    assert_eq!(deleted, ["old", "older"]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn completing_before_nango_lists_a_connection_is_not_found(pool: PgPool) {
    let nango = source(pool, Arc::default());

    let error = nango
        .complete_connect(&user(), &app("hubspot"))
        .await
        .unwrap_err();

    assert!(matches!(
        error.downcast_current_context::<SourceRefusal>(),
        Some(SourceRefusal::NotFound(_))
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn removing_deletes_at_nango_then_the_row(pool: PgPool) {
    hold(&pool, "slack", "c1").await;
    let vendor = Arc::new(FakeNango::default());
    let nango = source(pool.clone(), vendor.clone());

    nango
        .remove(&user(), &ConnectorKey::App(app("slack")))
        .await
        .unwrap();

    assert_eq!(vendor.deleted(), ["c1"]);
    assert!(NangoRepo::new(pool).list(&user()).await.unwrap().is_empty());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn closing_keeps_the_row_when_nango_wont_delete(pool: PgPool) {
    hold(&pool, "slack", "c1").await;
    let vendor = Arc::new(FakeNango {
        delete_down: true,
        ..FakeNango::default()
    });
    let nango = source(pool.clone(), vendor);
    let key = ConnectorKey::App(app("slack"));

    assert!(nango.close(&user(), &key).await.is_err());
    assert_eq!(
        NangoRepo::new(pool.clone())
            .list(&user())
            .await
            .unwrap()
            .len(),
        1
    );

    // Removing by hand goes on anyway.
    nango.remove(&user(), &key).await.unwrap();
    assert!(NangoRepo::new(pool).list(&user()).await.unwrap().is_empty());
}

async fn connection(nango: &NangoSource) -> SourceConnection<McpServer> {
    nango
        .connections(&user())
        .await
        .unwrap()
        .into_iter()
        .next()
        .unwrap()
}

/// The egress proxy gets the agent session's server and token; a second
/// ask reuses the session, which pins the app's catalog tools.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn upstream_carries_a_cached_session(pool: PgPool) {
    hold(&pool, "slack", "c1").await;
    let vendor = Arc::new(FakeNango::default());
    let nango = source(pool, vendor.clone());
    let mcp = connection(&nango).await.mcp.unwrap();

    let first = mcp.upstream().await.unwrap();
    let second = mcp.upstream().await.unwrap();

    assert_eq!(first.bearer(), Some("token-c1-1"));
    assert_eq!(first.url().as_str(), "https://api.nango.dev/session/s1/mcp");
    assert_eq!(second.bearer(), Some("token-c1-1"));
    assert_eq!(vendor.minted(), 1);
    assert!(
        vendor.minted.lock().unwrap()[0].contains(&"post-message".to_owned()),
        "Slack's catalog tools are pinned"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn a_session_near_its_expiry_is_minted_anew(pool: PgPool) {
    hold(&pool, "slack", "c1").await;
    let vendor = Arc::new(FakeNango {
        session_life: Some(TimeDelta::minutes(5)),
        ..FakeNango::default()
    });
    let nango = source(pool, vendor.clone());
    let mcp = connection(&nango).await.mcp.unwrap();

    mcp.upstream().await.unwrap();
    let second = mcp.upstream().await.unwrap();

    assert_eq!(second.bearer(), Some("token-c1-2"));
    assert_eq!(vendor.minted(), 2);
}

/// A session Nango refuses is forgotten but never ended (the egress proxy
/// may hold it), and one new session is minted for one more try.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn a_refused_session_is_minted_anew_once_and_never_ended(pool: PgPool) {
    hold(&pool, "slack", "c1").await;
    let vendor = Arc::new(FakeNango {
        dial_refused: true,
        ..FakeNango::default()
    });
    let nango = source(pool, vendor.clone());
    let mcp = connection(&nango).await.mcp.unwrap();
    mcp.upstream().await.unwrap();

    assert!(mcp.dial().await.is_err());

    assert_eq!(vendor.minted(), 2);
    assert!(vendor.ended.lock().unwrap().is_empty());
    assert_eq!(mcp.upstream().await.unwrap().bearer(), Some("token-c1-2"));
}

/// Any other dial failure (a timeout, a 5xx) keeps the cached session.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn a_dial_that_fails_otherwise_keeps_the_session(pool: PgPool) {
    hold(&pool, "slack", "c1").await;
    let vendor = Arc::new(FakeNango::default());
    let nango = source(pool, vendor.clone());
    let mcp = connection(&nango).await.mcp.unwrap();
    mcp.upstream().await.unwrap();

    assert!(mcp.dial().await.is_err());

    assert_eq!(vendor.minted(), 1);
    assert!(vendor.ended.lock().unwrap().is_empty());
    assert_eq!(mcp.upstream().await.unwrap().bearer(), Some("token-c1-1"));
}

/// A row for an app no longer allowlisted provides nothing, but is listed so
/// closing the account still deletes it at Nango.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn a_row_off_the_allowlist_provides_nothing_but_is_listed(pool: PgPool) {
    hold(&pool, "box", "b1").await;
    let nango = source(pool, Arc::default());

    let held = connection(&nango).await;

    assert_eq!(held.key, ConnectorKey::App(app("box")));
    assert!(held.mcp.is_none() && held.api.is_none());
}
