//! The source over the connector service's real core (`connector_testkit`'s
//! in-process service and simulated vendor): a hosted flow confirmed
//! through the source, then REST calls by the app's absolute URL.

use super::*;
use connector_testkit::world::{InProcess, Inbound, PROD_ORIGIN, WEB_ORIGIN};
use connector_testkit::{Consent, World, modes};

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
    let api = connected.api.clone().unwrap();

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

/// A Granola API key connected through the real core makes its user a
/// holder of the app `granola`, and Granola sync's absolute
/// `public-api.granola.ai` URL reaches the vendor through the proxy with the
/// key as its bearer, answering the vendor's body.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn a_granola_key_holds_the_app_and_calls_granola_through_the_proxy(pool: PgPool) {
    let mode = granola_mode();
    let world = World::new(&InProcess, 11, PROD_ORIGIN, vec![mode.clone()]).await;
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
        },
        reqwest::Client::new(),
    );
    let granola = app("granola");
    assert!(source.holders(&granola).await.unwrap().is_empty());

    // Connecting Granola begins its REST provider's key form; the browser
    // types alice's key and lands on the web app's callback.
    let session = begun(
        source
            .start_connect(
                &owner(),
                &ConnectorKey::App(granola.clone()),
                ConnectingFor::Themselves,
            )
            .await
            .unwrap(),
    );
    let landing = world
        .browser()
        .connect(&session, &mode.profile.name, &Consent::approve("alice"))
        .await
        .unwrap();
    let confirm = world.confirm_code(&landing).unwrap();
    let connected = source
        .complete_connect(
            &owner(),
            &granola,
            Some(&ConnectCompletion {
                session: session.id.0.clone(),
                confirm,
            }),
        )
        .await
        .unwrap();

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

    let notes = api
        .call(get(
            "https://public-api.granola.ai/v1/notes?page_size=10&cursor=page-2",
        ))
        .await
        .unwrap();
    assert_eq!(notes.status, http::StatusCode::OK, "{}", notes.body);
    // The vendor answers its notes list (identify's request) for alice's
    // key only: the newest note's owner is her account.
    let body: serde_json::Value = serde_json::from_str(&notes.body).unwrap();
    assert!(body["notes"][0]["owner"]["email"].is_string(), "{body}");
    assert_eq!(world.vendor.stats(&mode.profile.name).refused_calls, 0);

    let key = world
        .vendor
        .typed(&mode.profile.name, "alice", "api_key")
        .unwrap();
    let seen = world.vendor.requests();
    let call = seen.last().unwrap();
    assert_eq!(
        call.url.as_str(),
        "https://public-api.granola.ai/v1/notes?page_size=10&cursor=page-2"
    );
    assert_eq!(
        call.headers
            .get(http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok()),
        Some(format!("Bearer {key}").as_str())
    );
    assert!(world.vendor.strays().is_empty());
}
