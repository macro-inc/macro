//! The source over the connector service's real core (`connector_testkit`'s
//! in-process service and simulated vendor): a hosted flow confirmed
//! through the source, then REST calls by the app's absolute URL.

use super::*;
use connector_testkit::world::{InProcess, Inbound, PROD_ORIGIN, WEB_ORIGIN};
use connector_testkit::{Consent, World, modes};
use connectors_core::models::ConnectSurface;

/// The testkit's inbound ports as the one object the source takes.
struct Ports(Inbound);

#[async_trait]
impl Connect for Ports {
    async fn providers(&self) -> ServiceResult<Vec<Provider>> {
        self.0.connect.providers().await
    }

    async fn begin(
        &self,
        user: &MacroUserId,
        target: ConnectTarget,
        opts: ConnectOptions,
    ) -> ServiceResult<ConnectSession> {
        self.0.connect.begin(user, target, opts).await
    }

    async fn session(&self, user: &MacroUserId, id: &SessionId) -> ServiceResult<SessionOutcome> {
        self.0.connect.session(user, id).await
    }

    async fn confirm(
        &self,
        user: &MacroUserId,
        id: &SessionId,
        code: &str,
    ) -> ServiceResult<Connection> {
        self.0.connect.confirm(user, id, code).await
    }
}

#[async_trait]
impl Connections for Ports {
    async fn list(&self, user: &MacroUserId) -> ServiceResult<Vec<Connection>> {
        self.0.connections.list(user).await
    }

    async fn get(&self, user: &MacroUserId, id: &ConnectionId) -> ServiceResult<Connection> {
        self.0.connections.get(user, id).await
    }

    async fn disconnect(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
    ) -> ServiceResult<connector_core::model::RevokeOutcome> {
        self.0.connections.disconnect(user, id).await
    }
}

#[async_trait]
impl Proxy for Ports {
    async fn call(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> ServiceResult<http::Response<Body>> {
        self.0.proxy.call(user, id, req).await
    }
}

fn get(url: &str) -> ApiRequest {
    ApiRequest {
        method: http::Method::GET,
        url: url.to_owned(),
        headers: http::HeaderMap::new(),
        body: None,
    }
}

/// Connect through the source with the browser's `{session, confirm}`,
/// then call the app's REST API by absolute URL on its base host: the
/// service resolves it under the base, with the default port dropped, and
/// refuses any other host.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn connect_and_call_through_the_real_core(pool: PgPool) {
    let mode = modes::oauth_code();
    let world = World::new(&InProcess, 7, PROD_ORIGIN, vec![mode.clone()]).await;
    let ports = Ports(Inbound {
        connect: world.service.connect.clone(),
        connections: world.service.connections.clone(),
        proxy: world.service.proxy.clone(),
        hosted: world.service.hosted.clone(),
        housekeeping: world.service.housekeeping.clone(),
        metadata: world.service.metadata.clone(),
    });
    let source = ConnectorServiceSource::new(
        Arc::new(ports),
        Arc::new(CountingTokens::default()),
        ConnectorConnectionsRepo::new(pool.clone()),
        ConnectorServiceSettings {
            service_url: Url::parse(SERVICE_URL).unwrap(),
            app_origin: Url::parse(WEB_ORIGIN).unwrap(),
            callback_origin: None,
        },
        reqwest::Client::new(),
    );
    // The testkit's provider `oauth_code` reads as the app `oauth_code`.
    let app = app("oauth_code");

    let ConnectStep::OpenUrl(_) = source
        .start_connect(
            &owner(),
            &ConnectorKey::App(app.clone()),
            ConnectingFor::Themselves,
            None,
        )
        .await
        .unwrap();
    // The browser runs the flow the service began, and lands on the web
    // app's callback with the session and its confirm code.
    let session = world.begin(&owner(), &mode).await.unwrap();
    let landing = world
        .browser()
        .connect(&session, &mode.profile.name, &Consent::approve("alice"))
        .await
        .unwrap();
    let confirm = world.confirm_code(&landing).unwrap();

    let connected = source
        .complete_connect(
            &owner(),
            &app,
            Some(&ConnectCompletion {
                session: session.id.0.clone(),
                confirm,
            }),
        )
        .await
        .unwrap();
    // Confirmed before any event stored it: this call announces it.
    assert!(connected.announce);
    let api = connected.connection.api.clone().unwrap();

    let me = api
        .call(get("https://api.notion.com/v1/users/me"))
        .await
        .unwrap();
    assert_eq!(me.status, http::StatusCode::OK, "{}", me.body);
    let with_port = api
        .call(get("https://api.notion.com:443/v1/users/me"))
        .await
        .unwrap();
    assert_eq!(with_port.status, http::StatusCode::OK);

    assert!(
        api.call(get("https://elsewhere.example.com/v1/users/me"))
            .await
            .is_err()
    );
}

/// Granola's definition as the service ships it (`connector_defs`), played
/// by the testkit's vendor: a key typed into a form, sent as a bearer.
fn granola_mode() -> connector_testkit::Mode {
    let all = connector_defs::definitions().unwrap();
    let def = all.iter().find(|d| d.id.0 == "granola").unwrap().clone();
    modes::of_def("granola", def, &all).unwrap()
}

/// The hosted page `start_connect` sent the browser to, as the session it is.
fn begun(step: ConnectStep) -> ConnectSession {
    let ConnectStep::OpenUrl(url) = step;
    let id = url.path_segments().unwrap().next_back().unwrap().to_owned();
    ConnectSession {
        id: SessionId(id),
        url,
        expires_at: 0,
    }
}

/// Granola's shipped definition played in a world, and the source over it.
async fn granola_world(pool: &PgPool) -> (World, ConnectorServiceSource) {
    let world = World::new(&InProcess, 11, PROD_ORIGIN, vec![granola_mode()]).await;
    let ports = Ports(Inbound {
        connect: world.service.connect.clone(),
        connections: world.service.connections.clone(),
        proxy: world.service.proxy.clone(),
        hosted: world.service.hosted.clone(),
        housekeeping: world.service.housekeeping.clone(),
        metadata: world.service.metadata.clone(),
    });
    let source = ConnectorServiceSource::new(
        Arc::new(ports),
        Arc::new(CountingTokens::default()),
        ConnectorConnectionsRepo::new(pool.clone()),
        ConnectorServiceSettings {
            service_url: Url::parse(SERVICE_URL).unwrap(),
            app_origin: Url::parse(WEB_ORIGIN).unwrap(),
            callback_origin: None,
        },
        reqwest::Client::new(),
    );
    (world, source)
}

/// The vendor that plays Granola.
const GRANOLA_VENDOR: &str = "granola";

/// Connecting Granola begins its REST provider's key form; the browser
/// types `account`'s key and lands on the web app's callback, which
/// completes the flow.
async fn connect_granola(
    world: &World,
    source: &ConnectorServiceSource,
    account: &str,
) -> SourceConnection<McpServer> {
    let granola = app("granola");
    let session = begun(
        source
            .start_connect(
                &owner(),
                &ConnectorKey::App(granola.clone()),
                ConnectingFor::Themselves,
                None,
            )
            .await
            .unwrap(),
    );
    let landing = world
        .browser()
        .connect(&session, GRANOLA_VENDOR, &Consent::approve(account))
        .await
        .unwrap();
    let confirm = world.confirm_code(&landing).unwrap();
    source
        .complete_connect(
            &owner(),
            &granola,
            Some(&ConnectCompletion {
                session: session.id.0.clone(),
                confirm,
            }),
        )
        .await
        .unwrap()
        .connection
}

/// The bearer of the last request the vendor saw.
fn last_bearer(world: &World) -> Option<String> {
    let seen = world.vendor.requests();
    seen.last()?
        .headers
        .get(http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

fn bearer_of(world: &World, account: &str) -> String {
    let key = world
        .vendor
        .typed(GRANOLA_VENDOR, account, "api_key")
        .unwrap();
    format!("Bearer {key}")
}

const NOTES_URL: &str = "https://public-api.granola.ai/v1/notes?page_size=10&cursor=page-2";

/// A Granola API key connected through the real core makes its user a
/// holder of the app `granola`, and Granola sync's absolute
/// `public-api.granola.ai` URL reaches the vendor through the proxy with the
/// key as its bearer, answering the vendor's body.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn a_granola_key_holds_the_app_and_calls_granola_through_the_proxy(pool: PgPool) {
    let (world, source) = granola_world(&pool).await;
    let granola = app("granola");
    assert!(source.holders(&granola).await.unwrap().is_empty());

    let connected = connect_granola(&world, &source, "alice").await;

    assert_eq!(source.holders(&granola).await.unwrap(), [owner()]);
    let rows = ConnectorConnectionsRepo::new(pool.clone())
        .list(&owner())
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].provider_id.as_str(), rows[0].app_slug.as_str()),
        ("granola", "granola")
    );
    assert!(connected.mcp.is_none(), "the key gives no MCP");
    let api = connected.api.clone().unwrap();
    assert_eq!(
        api.credential_identity(),
        Some(rows[0].connection_id.as_str())
    );

    let notes = api.call(get(NOTES_URL)).await.unwrap();
    assert_eq!(notes.status, http::StatusCode::OK, "{}", notes.body);
    // The vendor answers its notes list (identify's request) for alice's
    // key only: the newest note's owner is her account.
    let body: serde_json::Value = serde_json::from_str(&notes.body).unwrap();
    assert!(body["notes"][0]["owner"]["email"].is_string(), "{body}");
    assert_eq!(world.vendor.stats(GRANOLA_VENDOR).refused_calls, 0);

    let seen = world.vendor.requests();
    assert_eq!(seen.last().unwrap().url.as_str(), NOTES_URL);
    assert_eq!(last_bearer(&world), Some(bearer_of(&world, "alice")));
    assert!(world.vendor.strays().is_empty());
}

/// Connecting a second Granola account beside the first moves the app onto
/// it: the app's API is the newest connection's, whichever id sorts first,
/// and connecting the first again moves it back.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn the_granola_account_connected_last_is_the_one_called(pool: PgPool) {
    let (world, source) = granola_world(&pool).await;
    let first = connect_granola(&world, &source, "alice").await;
    let second = connect_granola(&world, &source, "bob").await;
    let rows = ConnectorConnectionsRepo::new(pool.clone())
        .list(&owner())
        .await
        .unwrap();
    assert_eq!(rows.len(), 2, "two accounts, two connections");
    let (alice_id, bob_id) = (
        first.api.unwrap().credential_identity().unwrap().to_owned(),
        second
            .api
            .unwrap()
            .credential_identity()
            .unwrap()
            .to_owned(),
    );
    assert_ne!(alice_id, bob_id);

    for (account, id) in [("bob", &bob_id), ("alice", &alice_id)] {
        let counted = source
            .complete_connect(&owner(), &app("granola"), None)
            .await
            .unwrap();
        assert!(!counted.announce);
        let api = counted.connection.api.unwrap();
        assert_eq!(api.credential_identity(), Some(id.as_str()));
        let answer = api.call(get(NOTES_URL)).await.unwrap();
        assert_eq!(answer.status, http::StatusCode::OK, "{}", answer.body);
        assert_eq!(last_bearer(&world), Some(bearer_of(&world, account)));
        // Connecting alice again keeps her connection id and makes it the
        // newest.
        let again = connect_granola(&world, &source, "alice").await;
        assert_eq!(
            again.api.unwrap().credential_identity(),
            Some(alice_id.as_str())
        );
    }
}

/// Notion's two shipped definitions played in one world: its MCP server
/// (`notion-mcp`) and its REST API (`notion`), with the connectors services
/// over it as the process composes them, and each mode's vendor.
async fn notion_world(
    pool: &PgPool,
) -> (
    World,
    connectors_core::service::Connectors<crate::mcp_runtime::RmcpRuntime>,
    String,
    String,
) {
    let all = connector_defs::definitions().unwrap();
    let def = |id: &str| all.iter().find(|d| d.id.0 == id).unwrap().clone();
    let rest = modes::of_def("notion", def("notion"), &all).unwrap();
    let mcp = modes::of_def("notion-mcp", def("notion-mcp"), &all).unwrap();
    let (rest_vendor, mcp_vendor) = (rest.profile.name.clone(), mcp.profile.name.clone());
    let world = World::new(&InProcess, 13, PROD_ORIGIN, vec![mcp, rest]).await;
    let ports = Ports(Inbound {
        connect: world.service.connect.clone(),
        connections: world.service.connections.clone(),
        proxy: world.service.proxy.clone(),
        hosted: world.service.hosted.clone(),
        housekeeping: world.service.housekeeping.clone(),
        metadata: world.service.metadata.clone(),
    });
    let connectors = crate::fake::over_connector_service(
        Arc::new(ports),
        pool.clone(),
        Url::parse(WEB_ORIGIN).unwrap(),
    );
    (world, connectors, mcp_vendor, rest_vendor)
}

/// The user connects Notion in Macro, for `surface` (`None` from Settings
/// and agents, the API from an import): the hosted page the service began,
/// consented at `vendor` (which fails unless the flow began at that
/// vendor's provider), confirmed by the web app.
async fn connect_notion(
    world: &World,
    connectors: &connectors_core::service::Connectors<crate::mcp_runtime::RmcpRuntime>,
    vendor: &str,
    surface: Option<ConnectSurface>,
) -> connectors_core::models::Connector {
    use connectors_core::service::ConnectionManagementService as _;
    let notion = app("notion");
    let session = begun(
        connectors
            .start_connect(
                &owner(),
                &ConnectorKey::App(notion.clone()),
                ConnectingFor::Themselves,
                surface,
            )
            .await
            .unwrap(),
    );
    let landing = world
        .browser()
        .connect(&session, vendor, &Consent::approve("alice"))
        .await
        .unwrap();
    let confirm = world.confirm_code(&landing).unwrap();
    connectors
        .complete_connect(
            &owner(),
            &notion,
            Some(ConnectCompletion {
                session: session.id.0.clone(),
                confirm,
            }),
        )
        .await
        .unwrap()
        .connection
}

/// The providers of the user's stored Notion rows, sorted.
async fn notion_providers(pool: &PgPool) -> Vec<String> {
    let mut providers: Vec<String> = ConnectorConnectionsRepo::new(pool.clone())
        .list(&owner())
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.provider_id)
        .collect();
    providers.sort();
    providers
}

/// An import's connect (`surface: api`) goes through Notion's REST
/// provider: the connection then provides the API the importer reads.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn an_import_connect_goes_through_notions_rest_provider(pool: PgPool) {
    use connectors_core::service::ApiConnectionsService as _;
    let (world, connectors, _, rest_vendor) = notion_world(&pool).await;
    let notion = app("notion");

    let connected =
        connect_notion(&world, &connectors, &rest_vendor, Some(ConnectSurface::Api)).await;

    assert_eq!(notion_providers(&pool).await, ["notion"]);
    assert!(connected.surfaces().api());
    assert!(!connected.api_by_connecting());
    assert!(connectors.provides_api(&owner(), &notion).await.unwrap());
    let api = connectors.connection(&owner(), &notion).await.unwrap();
    assert!(api.is_some(), "the importer gets the REST API");
}

/// Settings' and agents' connect (no surface) goes through Notion's MCP
/// provider and gives no API, but says connecting for the API would add
/// one; that connect then answers with the MCP connection as one Notion
/// connection with both surfaces.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn the_default_connect_is_mcp_and_an_import_connect_adds_the_api(pool: PgPool) {
    use connectors_core::service::{ApiConnectionsService as _, ConnectionManagementService as _};
    let (world, connectors, mcp_vendor, rest_vendor) = notion_world(&pool).await;
    let notion = app("notion");

    let connected = connect_notion(&world, &connectors, &mcp_vendor, None).await;
    assert_eq!(notion_providers(&pool).await, ["notion-mcp"]);
    assert!(connected.surfaces().mcp());
    assert!(!connected.surfaces().api());
    assert!(connected.api_by_connecting());
    assert!(
        connectors
            .connection(&owner(), &notion)
            .await
            .unwrap()
            .is_none()
    );

    connect_notion(&world, &connectors, &rest_vendor, Some(ConnectSurface::Api)).await;

    assert_eq!(notion_providers(&pool).await, ["notion", "notion-mcp"]);
    let listed = connectors.list(&owner()).await.unwrap();
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0].key(), &ConnectorKey::App(notion.clone()));
    assert!(listed[0].surfaces().mcp() && listed[0].surfaces().api());
    assert!(!listed[0].api_by_connecting());
    assert!(
        connectors
            .connection(&owner(), &notion)
            .await
            .unwrap()
            .is_some()
    );
}

/// A REST-only Notion connection (from an import) that Notion revoked is
/// reconnected from Settings (no surface) through Notion's REST provider,
/// whose vendor alone accepts the flow, and stays the same connection,
/// working again; no MCP connection is added.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn reconnecting_a_dead_rest_connection_revives_it(pool: PgPool) {
    let (world, connectors, _, rest_vendor) = notion_world(&pool).await;
    connect_notion(&world, &connectors, &rest_vendor, Some(ConnectSurface::Api)).await;
    let rows = || async {
        ConnectorConnectionsRepo::new(pool.clone())
            .list(&owner())
            .await
            .unwrap()
            .into_iter()
            .map(|row| (row.connection_id, row.provider_id, row.status))
            .collect::<Vec<_>>()
    };
    let before = rows().await;
    assert_eq!(before.len(), 1);
    needs_reauth(&pool, &before[0].0).await;

    let reconnected = connect_notion(&world, &connectors, &rest_vendor, None).await;

    assert_eq!(
        rows().await,
        [(
            before[0].0.clone(),
            "notion".to_owned(),
            ConnectionStatus::Active
        )]
    );
    assert!(reconnected.surfaces().api());
}
