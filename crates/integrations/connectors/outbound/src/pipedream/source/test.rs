use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use sqlx::PgPool;
use std::sync::Mutex;

const USER: &str = "macro|owner@example.com";

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(USER).unwrap().into_owned()
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

/// Pipedream as far as the source needs it: its directory, the accounts it
/// holds for the user, and the grants revoked through it.
#[derive(Default)]
struct FakePipedream {
    directory: Vec<&'static str>,
    accounts: Vec<PipedreamAccount>,
    asked: Mutex<Vec<String>>,
    revoked: Mutex<Vec<String>>,
    /// Whether revoking fails, as Pipedream being down would.
    revoke_down: bool,
    /// The user and Pipedream slug of every upstream addressed.
    addressed: Mutex<Vec<(String, String)>>,
    /// Every call the source made, by method.
    calls: Mutex<Vec<&'static str>>,
}

impl FakePipedream {
    fn called(&self, method: &'static str) {
        self.calls.lock().unwrap().push(method);
    }
}

/// The outage switch, on or off for everyone.
struct Outage(bool);

#[async_trait::async_trait]
impl PipedreamOutage for Outage {
    async fn in_outage(&self, _user: &MacroUserIdStr<'static>) -> bool {
        self.0
    }
}

#[async_trait::async_trait]
impl RevokeGrant for FakePipedream {
    async fn revoke(
        &self,
        _user: &MacroUserIdStr<'static>,
        account_id: &str,
    ) -> Result<(), Report> {
        self.called("revoke");
        if self.revoke_down {
            return Err(rootcause::report!("Pipedream unavailable"));
        }
        self.revoked.lock().unwrap().push(account_id.to_owned());
        Ok(())
    }
}

#[async_trait::async_trait]
impl PipedreamVendor for FakePipedream {
    async fn app(&self, slug: &str) -> Result<Option<CatalogEntry>, Report> {
        self.called("app");
        self.asked.lock().unwrap().push(slug.to_owned());
        Ok(self.directory.contains(&slug).then(|| CatalogEntry {
            app_slug: slug.to_owned(),
            display_name: slug.to_owned(),
            description: None,
            icon_url: None,
            categories: Vec::new(),
        }))
    }

    async fn connect_token(&self, _user: &MacroUserIdStr<'static>) -> Result<ConnectToken, Report> {
        self.called("connect_token");
        Ok(ConnectToken {
            token: "ctok_1".to_owned(),
            expires_at: "2026-11-21T12:00:00Z".to_owned(),
            connect_link_url: "https://pipedream.com/_static/connect.html?token=ctok_1".to_owned(),
        })
    }

    async fn accounts(
        &self,
        _user: &MacroUserIdStr<'static>,
        slug: &str,
    ) -> Result<Vec<PipedreamAccount>, Report> {
        self.called("accounts");
        Ok(self
            .accounts
            .iter()
            .filter(|account| account.app_slug == slug)
            .cloned()
            .collect())
    }

    async fn dial(&self, _record: &PipedreamConnection) -> Result<McpServer, Report> {
        self.called("dial");
        Err(rootcause::report!("not dialed in source tests"))
    }

    async fn upstream(&self, record: &PipedreamConnection) -> Result<McpUpstreamCall, Report> {
        self.called("upstream");
        self.addressed
            .lock()
            .unwrap()
            .push((record.user_id.as_ref().to_owned(), record.app_slug.clone()));
        Ok(McpUpstreamCall {
            url: Url::parse("https://remote.mcp.pipedream.test/").unwrap(),
            bearer_token: "pd-token".to_owned(),
            headers: http::HeaderMap::new(),
        })
    }

    async fn proxy(
        &self,
        _record: &PipedreamConnection,
        _request: ApiRequest,
    ) -> Result<ApiResponse, Report> {
        self.called("proxy");
        Err(rootcause::report!("not called in source tests"))
    }

    async fn proxy_bytes(
        &self,
        _record: &PipedreamConnection,
        _request: ApiRequest,
        _limit: u64,
    ) -> Result<ApiBytesResponse, Report> {
        self.called("proxy_bytes");
        Err(rootcause::report!("not called in source tests"))
    }
}

fn account(id: &str, slug: &str, created_minute: u32) -> PipedreamAccount {
    PipedreamAccount {
        id: id.to_owned(),
        external_user_id: Some(USER.to_owned()),
        app_slug: slug.to_owned(),
        app_name: "Slack".to_owned(),
        created_at: Some(
            chrono::DateTime::parse_from_rfc3339(&format!("2026-11-21T10:{created_minute:02}:00Z"))
                .unwrap()
                .into(),
        ),
    }
}

async fn insert(pool: &PgPool, slug: &str, account: &str, provider: &str) {
    sqlx::query!(
        "INSERT INTO pipedream_mcp_connections (user_id, app_slug, server_name, account_id, enabled, provider) VALUES ($1, $2, $3, $4, TRUE, $5)",
        USER,
        slug,
        slug,
        account,
        provider,
    )
    .execute(pool)
    .await
    .unwrap();
}

fn source(pool: PgPool, vendor: Arc<FakePipedream>) -> PipedreamSource {
    source_in(pool, vendor, false)
}

fn source_in(pool: PgPool, vendor: Arc<FakePipedream>, outage: bool) -> PipedreamSource {
    PipedreamSource::new(
        vendor,
        HostedRepo::new(pool, Provider::Pipedream),
        Arc::new(Outage(outage)),
    )
}

/// Whether `error` is the outage switch's refusal, answered as an outage.
fn is_outage(error: &Report) -> bool {
    error.iter_reports().any(|report| {
        report
            .downcast_current_context::<upstream_error::UpstreamError>()
            .is_some()
    })
}

/// The source answers only its own rows, keyed by the app with `slack_v2`
/// folded to `slack`, and offers each as MCP and API.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn connections_are_the_pipedream_rows_only(pool: PgPool) {
    insert(&pool, "slack_v2", "apn_slack", "pipedream").await;
    insert(&pool, "notion", "notion", "connect").await;
    let pipedream = source(pool, Arc::default());

    let connections = pipedream.connections(&user()).await.unwrap();

    assert_eq!(connections.len(), 1);
    let slack = &connections[0];
    assert_eq!(slack.source, SourceKind::Pipedream);
    assert_eq!(slack.key, ConnectorKey::App(app("slack")));
    assert_eq!(slack.source_id, "slack_v2");
    assert!(slack.enabled && slack.grant == connectors_core::ports::GrantState::Working);
    assert!(slack.mcp.is_some() && slack.api.is_some());
}

/// Slack is looked up under Pipedream's current Slack app.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn supports_asks_pipedream_for_the_connectable_slug(pool: PgPool) {
    let vendor = Arc::new(FakePipedream {
        directory: vec!["slack_v2"],
        ..FakePipedream::default()
    });
    let pipedream = source(pool, vendor.clone());

    assert_eq!(
        pipedream.supports(&app("slack")).await.unwrap(),
        Some(
            Surfaces::new(true, true)
                .naming_account(true)
                .downloading(true)
        )
    );
    assert_eq!(pipedream.supports(&app("unknown_app")).await.unwrap(), None);
    assert_eq!(*vendor.asked.lock().unwrap(), ["slack_v2", "unknown_app"]);
}

/// An app the user holds no connection to is still addressed, by the user
/// and the app's connectable slug, since Pipedream scopes a call by those
/// alone.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_unconnected_app_is_addressed_by_user_and_connectable_slug(pool: PgPool) {
    let vendor = Arc::new(FakePipedream::default());
    let pipedream = source(pool, vendor.clone());

    let upstream = pipedream
        .address_unconnected(&user(), &app("slack"))
        .await
        .unwrap()
        .expect("Pipedream addresses an unconnected user");

    assert_eq!(upstream.bearer(), Some("pd-token"));
    assert_eq!(
        *vendor.addressed.lock().unwrap(),
        [(USER.to_owned(), "slack_v2".to_owned())]
    );
}

/// Completing stores the newest account Pipedream holds for the user and
/// takes the row the original Macro Connect left for the app.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn completing_stores_the_newest_account_and_replaces_an_old_connect_row(pool: PgPool) {
    insert(&pool, "slack", "slack", "connect").await;
    let vendor = Arc::new(FakePipedream {
        accounts: vec![
            account("apn_old", "slack_v2", 1),
            account("apn_new", "slack_v2", 2),
        ],
        ..FakePipedream::default()
    });
    let pipedream = source(pool.clone(), vendor.clone());

    let connection = pipedream
        .complete_connect(&user(), &app("slack"))
        .await
        .unwrap();

    assert_eq!(connection.key, ConnectorKey::App(app("slack")));
    assert_eq!(connection.source_id, "slack_v2");
    assert!(vendor.revoked.lock().unwrap().is_empty());
    let rows = sqlx::query!("SELECT app_slug, account_id, provider FROM pipedream_mcp_connections")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (
            rows[0].app_slug.as_str(),
            rows[0].account_id.as_str(),
            rows[0].provider.as_str()
        ),
        ("slack_v2", "apn_new", "pipedream")
    );
}

/// Without an account at Pipedream there is nothing to record.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn completing_without_an_account_is_refused_as_not_found(pool: PgPool) {
    let pipedream = source(pool, Arc::default());

    let error = pipedream
        .complete_connect(&user(), &app("linear"))
        .await
        .unwrap_err();

    assert_eq!(
        error.downcast_current_context::<SourceRefusal>(),
        Some(&SourceRefusal::NotFound(ConnectorKey::App(app("linear"))))
    );
}

/// The dialog's link opens Pipedream's flow on the app's connectable slug.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn start_connect_deep_links_the_app(pool: PgPool) {
    let vendor = Arc::new(FakePipedream {
        directory: vec!["slack_v2"],
        ..FakePipedream::default()
    });
    let pipedream = source(pool, vendor);

    let step = pipedream
        .start_connect(&user(), &ConnectorKey::App(app("slack")))
        .await
        .unwrap();

    let ConnectStep::EmbeddedDialog { token, link, .. } = step else {
        panic!("Pipedream connects in its embedded dialog");
    };
    assert_eq!(token, "ctok_1");
    assert_eq!(
        link.as_str(),
        "https://pipedream.com/_static/connect.html?token=ctok_1&app=slack_v2"
    );
}

/// Removing revokes the Pipedream accounts of every slug of the app and
/// leaves the original Macro Connect's rows alone.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn remove_revokes_and_deletes_only_pipedream_rows(pool: PgPool) {
    insert(&pool, "slack", "apn_legacy", "pipedream").await;
    insert(&pool, "slack_v2", "apn_slack", "pipedream").await;
    insert(&pool, "notion", "notion", "connect").await;
    let vendor = Arc::new(FakePipedream::default());
    let pipedream = source(pool.clone(), vendor.clone());

    pipedream
        .remove(&user(), &ConnectorKey::App(app("slack")))
        .await
        .unwrap();
    pipedream
        .remove(&user(), &ConnectorKey::App(app("notion")))
        .await
        .unwrap();

    assert_eq!(*vendor.revoked.lock().unwrap(), ["apn_legacy", "apn_slack"]);
    let left = sqlx::query_scalar!("SELECT app_slug FROM pipedream_mcp_connections")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(left, ["notion"]);
}

/// A person's removal never strands the row when Pipedream won't revoke;
/// closing the account keeps it, so a repeat can revoke the grant.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn closing_keeps_the_row_when_pipedream_wont_revoke(pool: PgPool) {
    insert(&pool, "slack_v2", "apn_slack", "pipedream").await;
    insert(&pool, "notion", "apn_notion", "pipedream").await;
    let vendor = Arc::new(FakePipedream {
        revoke_down: true,
        ..FakePipedream::default()
    });
    let pipedream = source(pool.clone(), vendor);

    assert!(
        pipedream
            .close(&user(), &ConnectorKey::App(app("slack")))
            .await
            .is_err()
    );
    pipedream
        .remove(&user(), &ConnectorKey::App(app("notion")))
        .await
        .unwrap();

    let left = sqlx::query_scalar!("SELECT app_slug FROM pipedream_mcp_connections")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(left, ["slack_v2"]);
}

/// An app Pipedream's directory does not list is refused as unsupported,
/// before any connect token is made.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn start_connect_refuses_an_app_pipedream_does_not_list(pool: PgPool) {
    let vendor = Arc::new(FakePipedream::default());
    let pipedream = source(pool, vendor.clone());
    let key = ConnectorKey::App(app("unknown_app"));

    let error = pipedream.start_connect(&user(), &key).await.unwrap_err();

    assert_eq!(
        error.downcast_current_context::<SourceRefusal>(),
        Some(&SourceRefusal::Unsupported(key))
    );
    assert_eq!(*vendor.calls.lock().unwrap(), ["app"]);
}

/// With the outage switch on, nothing the user does reaches Pipedream:
/// connecting, completing, addressing, dialing and calling a held app fail
/// at once as an outage, and removing deletes the row without revoking.
/// Their rows are still listed.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn in_an_outage_pipedream_is_never_called(pool: PgPool) {
    insert(&pool, "slack_v2", "apn_slack", "pipedream").await;
    insert(&pool, "asana", "apn_asana", "pipedream").await;
    let vendor = Arc::new(FakePipedream {
        directory: vec!["slack_v2", "asana"],
        accounts: vec![account("apn_new", "slack_v2", 1)],
        ..FakePipedream::default()
    });
    let pipedream = source_in(pool.clone(), vendor.clone(), true);
    let slack = ConnectorKey::App(app("slack"));

    let connections = pipedream.connections(&user()).await.unwrap();
    assert_eq!(connections.len(), 2);
    let held = connections
        .iter()
        .find(|connection| connection.key == slack)
        .unwrap();
    let mcp = held.mcp.as_ref().unwrap();
    let api = held.api.as_ref().unwrap();

    assert!(is_outage(
        &pipedream.start_connect(&user(), &slack).await.unwrap_err()
    ));
    assert!(is_outage(
        &pipedream
            .complete_connect(&user(), &app("slack"))
            .await
            .unwrap_err()
    ));
    assert!(is_outage(
        &pipedream
            .address_unconnected(&user(), &app("linear"))
            .await
            .unwrap_err()
    ));
    assert!(is_outage(&mcp.upstream().await.unwrap_err()));
    assert!(is_outage(&mcp.dial().await.unwrap_err()));
    let request = ApiRequest {
        method: http::Method::GET,
        url: "https://app.asana.com/api/1.0/users/me".to_owned(),
        headers: http::HeaderMap::new(),
        body: None,
    };
    assert!(is_outage(&api.call(request.clone()).await.unwrap_err()));
    assert!(is_outage(&api.call_bytes(request, 1024).await.unwrap_err()));
    pipedream
        .remove(&user(), &ConnectorKey::App(app("asana")))
        .await
        .unwrap();

    assert!(vendor.calls.lock().unwrap().is_empty());
    let left = sqlx::query_scalar!("SELECT app_slug FROM pipedream_mcp_connections")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(left, ["slack_v2"]);
}
