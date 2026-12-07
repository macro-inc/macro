//! Granola sync over the connector service as production composes it: the
//! connectors services with the connector service source
//! (`connectors_outbound::fake::over_connector_service`), its index in
//! Postgres, and the service's own core in-process (`connector_testkit`)
//! playing Granola from the shipped definition. Only the live Granola is
//! missing: its answers are the vendor's fixed routes.
//!
//! Its own test binary: the testkit installs the global tracing subscriber
//! its canary scans read, which the lib tests' telemetry test also does.

use async_trait::async_trait;
use bytes::Bytes;
use call_core::imports::{
    CallImportService, ImportedCall, ImportedCallPreview, ImportedCallRecord,
};
use call_core::records::{CallEntityRecord, CallProvider};
use connector_core::model::{
    Body, ConnectOptions, ConnectSession, ConnectTarget, Connection as ServiceConnection,
    ConnectionId, MacroUserId, Provider, Result as ServiceResult, RevokeOutcome, SessionId,
    SessionOutcome,
};
use connector_core::ports::inbound::{Connect, Connections, Proxy};
use connector_testkit::world::{InProcess, Inbound, PROD_ORIGIN, WEB_ORIGIN};
use connector_testkit::{Consent, Mode, World, modes};
use connectors_core::models::{
    ConnectCompletion, ConnectStep, ConnectingFor, ConnectorId, ConnectorKey,
};
use connectors_core::service::ConnectionManagementService;
use connectors_outbound::composition::Connectors;
use granola_sync_core::models::{Connection, NoteId, ProviderError, Scope};
use granola_sync_core::ports::{Accounts, BackfillRollout, Granola, Result, SyncRepository};
use granola_sync_core::service::{Service, SyncService};
use granola_sync_outbound::accounts::ConnectedAccounts;
use granola_sync_outbound::api::GranolaApi;
use granola_sync_outbound::pg_repo::PgSyncRepository;
use granola_sync_outbound::signature::StandardWebhooks;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::json;
use sqlx::PgPool;
use std::sync::{Arc, Mutex, OnceLock};
use url::Url;
use uuid::Uuid;

/// The `example_user` fixture's user.
const USER: &str = "macro|granola@example.com";
const GRANOLA: &str = "https://public-api.granola.ai";
const NOTE: &str = "not_aaaaaaaaaaaaaa";
/// The vendor that plays the `granola` definition.
const VENDOR: &str = "granola";

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(USER).unwrap().into_owned()
}

fn granola() -> ConnectorId {
    ConnectorId::parse("granola").unwrap()
}

/// Granola's definition as the connector service ships it, with Granola's
/// answers at `routes` (path under the API origin, body): the vendor checks
/// keys only on what it serves itself, so the tests check the bearer on
/// every request it saw.
fn granola_mode(routes: &[(&str, serde_json::Value)]) -> Mode {
    let all = connector_defs::definitions().unwrap();
    let def = all.iter().find(|d| d.id.0 == "granola").unwrap().clone();
    let mut mode = modes::of_def("granola", def, &all).unwrap();
    for (path, body) in routes {
        mode.profile = mode.profile.serve(
            &Url::parse(&format!("{GRANOLA}{path}")).unwrap(),
            200,
            &[("content-type", "application/json")],
            body.to_string(),
        );
    }
    mode
}

fn listed_note() -> serde_json::Value {
    json!({"notes": [{"id": NOTE, "object": "note", "title": "Weekly",
        "owner": {"email": "owner@example.com"},
        "created_at": "2026-09-01T10:00:00Z", "updated_at": "2026-09-01T11:00:00Z",
        "deleted_at": null}], "hasMore": false, "cursor": null})
}

fn note() -> serde_json::Value {
    json!({"id": NOTE, "object": "note", "title": "Weekly",
        "owner": {"name": "Owner", "email": "owner@example.com"},
        "created_at": "2026-09-01T10:00:00Z", "updated_at": "2026-09-01T11:00:00Z",
        "deleted_at": null, "web_url": format!("https://notes.granola.ai/d/{NOTE}"),
        "calendar_event": null, "summary_text": "Agreed next steps",
        "summary_markdown": "Agreed next steps",
        "attendees": [{"name": "Guest", "email": "guest@example.com"}]})
}

fn transcript() -> serde_json::Value {
    json!({"transcript": [{"text": "Hello", "start_time": "2026-09-01T10:00:00Z",
        "end_time": "2026-09-01T10:00:02Z", "speaker": {"source": "microphone"}}],
        "hasMore": false, "cursor": null})
}

/// What the user does in Macro while a transcript is being read.
#[derive(Clone, Copy)]
enum MidRead {
    Nothing,
    /// Removes Granola and connects the same account again.
    ConnectsAgain,
    /// Connects a second Granola account beside the first.
    ConnectsAnotherAccount,
}

/// The testkit's inbound ports as the one object the source takes, with
/// the user acting in Macro while a transcript is in flight.
struct Ports {
    world: Arc<World>,
    connectors: OnceLock<Connectors>,
    mid_read: Mutex<MidRead>,
}

impl Ports {
    fn inbound(&self) -> &Inbound {
        &self.world.service
    }
}

#[async_trait]
impl Connect for Ports {
    async fn providers(&self) -> ServiceResult<Vec<Provider>> {
        self.inbound().connect.providers().await
    }

    async fn begin(
        &self,
        user: &MacroUserId,
        target: ConnectTarget,
        opts: ConnectOptions,
    ) -> ServiceResult<ConnectSession> {
        self.inbound().connect.begin(user, target, opts).await
    }

    async fn session(&self, user: &MacroUserId, id: &SessionId) -> ServiceResult<SessionOutcome> {
        self.inbound().connect.session(user, id).await
    }

    async fn confirm(
        &self,
        user: &MacroUserId,
        id: &SessionId,
        code: &str,
    ) -> ServiceResult<ServiceConnection> {
        self.inbound().connect.confirm(user, id, code).await
    }
}

#[async_trait]
impl Connections for Ports {
    async fn list(&self, user: &MacroUserId) -> ServiceResult<Vec<ServiceConnection>> {
        self.inbound().connections.list(user).await
    }

    async fn get(&self, user: &MacroUserId, id: &ConnectionId) -> ServiceResult<ServiceConnection> {
        self.inbound().connections.get(user, id).await
    }

    async fn disconnect(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
    ) -> ServiceResult<RevokeOutcome> {
        self.inbound().connections.disconnect(user, id).await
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
        let transcript = req.uri().path().ends_with("/transcript");
        let answer = self.inbound().proxy.call(user, id, req).await;
        // The user acts while the answer is on its way back.
        let mid_read = if transcript {
            std::mem::replace(&mut *self.mid_read.lock().unwrap(), MidRead::Nothing)
        } else {
            MidRead::Nothing
        };
        let connectors = self.connectors.get().unwrap();
        match mid_read {
            MidRead::Nothing => {}
            MidRead::ConnectsAgain => {
                connectors
                    .remove(user, &ConnectorKey::App(granola()))
                    .await
                    .unwrap();
                connect(&self.world, connectors, "alice").await;
            }
            MidRead::ConnectsAnotherAccount => connect(&self.world, connectors, "bob").await,
        }
        answer
    }
}

/// A world playing `mode`, and the connectors services over it as the
/// process composes them, indexed in `pool`.
async fn connectors(pool: &PgPool, mode: Mode, mid_read: MidRead) -> (Arc<World>, Connectors) {
    let world = Arc::new(World::new(&InProcess, 5, PROD_ORIGIN, vec![mode]).await);
    let ports = Arc::new(Ports {
        world: world.clone(),
        connectors: OnceLock::new(),
        mid_read: Mutex::new(mid_read),
    });
    let connectors = connectors_outbound::fake::over_connector_service(
        ports.clone(),
        pool.clone(),
        Url::parse(WEB_ORIGIN).unwrap(),
    );
    assert!(ports.connectors.set(connectors.clone()).is_ok());
    (world, connectors)
}

/// The user connects Granola in Macro: its hosted key form, typed as the
/// vendor's `account`, confirmed by the web app.
async fn connect(world: &World, connectors: &Connectors, account: &str) {
    let ConnectStep::OpenUrl(url) = connectors
        .start_connect(
            &user(),
            &ConnectorKey::App(granola()),
            ConnectingFor::Themselves,
            None,
        )
        .await
        .unwrap();
    let id = url.path_segments().unwrap().next_back().unwrap().to_owned();
    let session = ConnectSession {
        id: SessionId(id),
        url,
        expires_at: 0,
    };
    let landing = world
        .browser()
        .connect(&session, VENDOR, &Consent::approve(account))
        .await
        .unwrap();
    let confirm = world.confirm_code(&landing).unwrap();
    connectors
        .complete_connect(
            &user(),
            &granola(),
            Some(ConnectCompletion {
                session: session.id.0.clone(),
                confirm,
            }),
        )
        .await
        .unwrap();
}

/// Every request Granola saw carried `account`'s key as its bearer.
fn assert_all_bearing(world: &World, account: &str) {
    let key = world.vendor.typed(VENDOR, account, "api_key").unwrap();
    let seen = world.vendor.requests();
    assert!(!seen.is_empty());
    for request in seen {
        assert_eq!(request.url.host_str(), Some("public-api.granola.ai"));
        assert_eq!(
            request
                .headers
                .get(http::header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok()),
            Some(format!("Bearer {key}").as_str()),
            "{} {}",
            request.method,
            request.url
        );
    }
    assert!(world.vendor.strays().is_empty());
}

/// Records every imported call instead of storing it.
#[derive(Default)]
struct RecordedCalls(Mutex<Vec<ImportedCall>>);

#[async_trait]
impl CallImportService for RecordedCalls {
    async fn ingest(&self, call: ImportedCall) -> Result<Uuid> {
        self.0.lock().unwrap().push(call);
        Ok(Uuid::now_v7())
    }
    async fn list(&self, _user: &MacroUserIdStr<'static>) -> Result<Vec<ImportedCallPreview>> {
        Ok(Vec::new())
    }
    async fn list_source_records(
        &self,
        _user: &MacroUserIdStr<'static>,
        _provider: CallProvider,
    ) -> Result<Vec<ImportedCallRecord>> {
        Ok(Vec::new())
    }
    async fn read(
        &self,
        _user: &MacroUserIdStr<'static>,
        _id: Uuid,
    ) -> Result<Option<CallEntityRecord>> {
        Ok(None)
    }
}

/// History backfill on for everyone.
struct Everyone;

#[async_trait]
impl BackfillRollout for Everyone {
    async fn enabled(&self, _user: &MacroUserIdStr<'static>) -> Result<bool> {
        Ok(true)
    }
}

type SyncOverConnectors = Service<
    PgSyncRepository,
    GranolaApi<Connectors>,
    ConnectedAccounts<Connectors>,
    StandardWebhooks,
>;

/// Granola sync as the process composes it, over `connectors`, recording
/// imported calls in `calls`.
fn sync_service(
    pool: &PgPool,
    connectors: &Arc<Connectors>,
    calls: Arc<RecordedCalls>,
) -> SyncOverConnectors {
    Service {
        repo: PgSyncRepository::new(pool.clone(), &[7; 32]),
        granola: GranolaApi(connectors.clone()),
        accounts: ConnectedAccounts(connectors.clone()),
        verifier: StandardWebhooks,
        calls,
        backfill_rollout: Arc::new(Everyone),
        public_url: "https://macro.example.com".to_owned(),
    }
}

fn syncing() -> Connection {
    Connection {
        id: Uuid::now_v7(),
        namespace: Uuid::now_v7(),
        user_id: user(),
        scope: Scope::All,
        enabled: true,
        endpoint_id: None,
        secret: None,
        started_at: chrono::Utc::now(),
        last_synced_at: None,
        last_error: None,
    }
}

fn bearer(request: &connector_testkit::vendor::Seen) -> Option<String> {
    request
        .headers
        .get(http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

fn bearer_of(world: &World, account: &str) -> String {
    format!(
        "Bearer {}",
        world.vendor.typed(VENDOR, account, "api_key").unwrap()
    )
}

/// A Granola key connected in Macro makes its user a holder; a sync round
/// registers the webhook with that key, and backfill lists the user's notes
/// and records each as a call, every request through the service's proxy.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../fixtures", scripts("example_user"))
)]
async fn a_sync_round_lists_and_records_notes_through_the_connector_service(pool: PgPool) {
    let mode = granola_mode(&[
        ("/v1/notes", listed_note()),
        (&format!("/v1/notes/{NOTE}"), note()),
        (&format!("/v1/notes/{NOTE}/transcript"), transcript()),
        (
            "/v1/webhook-endpoints",
            json!({"id": "wh_1", "signing_secret": "whsec_dGVzdA=="}),
        ),
    ]);
    let (world, connectors) = connectors(&pool, mode, MidRead::Nothing).await;
    let connectors = Arc::new(connectors);
    let calls = Arc::new(RecordedCalls::default());
    let service = sync_service(&pool, &connectors, calls.clone());
    assert!(service.accounts.holders().await.unwrap().is_empty());

    connect(&world, &connectors, "alice").await;
    assert_eq!(service.accounts.holders().await.unwrap(), [user()]);

    service.reconcile().await.unwrap();
    let synced = service.repo.by_user(&user()).await.unwrap().unwrap();
    assert!(synced.enabled);
    assert_eq!(synced.scope, Scope::All);
    assert_eq!(synced.endpoint_id.as_deref(), Some("wh_1"));

    while service.backfill().await.unwrap() {}

    let calls = calls.0.lock().unwrap();
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    assert_eq!(call.source.external_id.as_ref(), NOTE);
    assert_eq!(call.source.user_id, user());
    assert_eq!(call.source.namespace, synced.namespace.to_string());
    assert_eq!(call.source.provider, CallProvider::Granola);
    assert_eq!(
        call.transcript.as_ref().unwrap().segments[0].content,
        "Hello"
    );
    let paths: Vec<String> = world
        .vendor
        .requests()
        .iter()
        .map(|r| format!("{} {}", r.method, r.url.path()))
        .collect();
    assert_eq!(
        paths,
        [
            // Identify, at connect.
            "GET /v1/notes".to_owned(),
            "POST /v1/webhook-endpoints".to_owned(),
            "GET /v1/notes".to_owned(),
            format!("GET /v1/notes/{NOTE}"),
            format!("GET /v1/notes/{NOTE}/transcript"),
        ]
    );
    assert_all_bearing(&world, "alice");
}

/// The connection the service names is the credential: a note read across
/// the user reconnecting Granola is a credential change, and is not
/// admitted.
async fn a_reconnect_mid_read_is_a_credential_change(pool: PgPool, mid_read: MidRead) {
    let mode = granola_mode(&[
        (&format!("/v1/notes/{NOTE}"), note()),
        (&format!("/v1/notes/{NOTE}/transcript"), transcript()),
    ]);
    let (world, connectors) = connectors(&pool, mode, mid_read).await;
    connect(&world, &connectors, "alice").await;
    let api = GranolaApi(Arc::new(connectors));

    let Err(error) = api.meeting(&syncing(), &NoteId(NOTE.to_owned())).await else {
        panic!("a note read across a reconnect was admitted");
    };

    assert!(matches!(
        error.downcast_current_context::<ProviderError>(),
        Some(ProviderError::CredentialChanged)
    ));
    // The whole note was read, under the first connection.
    let read: Vec<String> = world
        .vendor
        .requests()
        .iter()
        .map(|r| r.url.path().to_owned())
        .collect();
    assert!(
        read.contains(&format!("/v1/notes/{NOTE}/transcript")),
        "{read:?}"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../fixtures", scripts("example_user"))
)]
async fn connecting_again_mid_read_is_a_credential_change(pool: PgPool) {
    a_reconnect_mid_read_is_a_credential_change(pool, MidRead::ConnectsAgain).await;
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../fixtures", scripts("example_user"))
)]
async fn connecting_another_account_mid_read_is_a_credential_change(pool: PgPool) {
    a_reconnect_mid_read_is_a_credential_change(pool, MidRead::ConnectsAnotherAccount).await;
}

/// A second Granola account connected beside the first takes over: the
/// connect hook's restart registers the webhook with the new key, and notes
/// are read with it.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../fixtures", scripts("example_user"))
)]
async fn a_second_account_connected_beside_the_first_is_the_one_synced(pool: PgPool) {
    let mode = granola_mode(&[
        (&format!("/v1/notes/{NOTE}"), note()),
        (&format!("/v1/notes/{NOTE}/transcript"), transcript()),
        (
            "/v1/webhook-endpoints",
            json!({"id": "wh_1", "signing_secret": "whsec_dGVzdA=="}),
        ),
        ("/v1/webhook-endpoints/wh_1", json!({})),
    ]);
    let (world, connectors) = connectors(&pool, mode, MidRead::Nothing).await;
    let connectors = Arc::new(connectors);
    let service = sync_service(&pool, &connectors, Arc::default());
    connect(&world, &connectors, "alice").await;
    service.reconcile().await.unwrap();
    let first = service.repo.by_user(&user()).await.unwrap().unwrap();

    connect(&world, &connectors, "bob").await;
    service.connected(user()).await.unwrap();

    let restarted = service.repo.by_user(&user()).await.unwrap().unwrap();
    assert_ne!(restarted.id, first.id);
    assert!(restarted.enabled);
    assert_eq!(restarted.namespace, first.namespace);
    let registrations: Vec<Option<String>> = world
        .vendor
        .requests()
        .iter()
        .filter(|r| r.method == http::Method::POST)
        .map(bearer)
        .collect();
    assert_eq!(
        registrations,
        [
            Some(bearer_of(&world, "alice")),
            Some(bearer_of(&world, "bob"))
        ]
    );

    let call = service
        .granola
        .meeting(&restarted, &NoteId(NOTE.to_owned()))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(call.source.external_id.as_ref(), NOTE);
    let seen = world.vendor.requests();
    let read = seen.last().unwrap();
    assert_eq!(read.url.path(), format!("/v1/notes/{NOTE}/transcript"));
    assert_eq!(bearer(read), Some(bearer_of(&world, "bob")));
}
