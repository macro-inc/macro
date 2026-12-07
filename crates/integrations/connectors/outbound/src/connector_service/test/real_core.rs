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
