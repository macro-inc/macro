use super::*;
use macro_user_id::cowlike::CowLike;
use std::collections::BTreeMap;

fn user(name: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(&format!("macro|{name}@test.com"))
        .unwrap()
        .into_owned()
}
fn state(name: &str) -> SyncState {
    SyncState {
        id: macro_uuid::generate_uuid_v7(),
        user_id: user(name),
        scope: Scope::All,
        enabled: true,
        has_endpoint: true,
        started_at: chrono::Utc::now(),
        last_error: None,
    }
}

#[test]
fn connecting_an_account_starts_sync_without_user_action() {
    let plan = plan(&[user("a")], &[], chrono::Utc::now());
    assert_eq!(plan.start, vec![user("a")]);
    assert!(plan.stop.is_empty());
}

#[test]
fn an_active_sync_at_the_widest_scope_is_left_alone() {
    let plan = plan(&[user("a")], &[state("a")], chrono::Utc::now());
    assert_eq!(plan, Plan::default());
}

#[test]
fn removing_the_connection_stops_its_sync() {
    let removed = state("a");
    let removed_id = removed.id;
    let plan = plan(&[user("b")], &[removed, state("b")], chrono::Utc::now());
    assert_eq!(plan.stop, vec![removed_id]);
    assert!(plan.start.is_empty());
}

#[test]
fn narrower_scopes_from_earlier_settings_are_widened() {
    let plan = plan(
        &[user("a")],
        &[SyncState {
            scope: Scope::Personal,
            ..state("a")
        }],
        chrono::Utc::now(),
    );
    assert_eq!(plan.start, vec![user("a")]);
}

#[test]
fn failed_setups_wait_for_the_retry_delay_but_reconnects_restart_at_once() {
    let now = chrono::Utc::now();
    let failed = |issue: SyncIssue, age: chrono::Duration| SyncState {
        enabled: false,
        has_endpoint: false,
        started_at: now - age,
        last_error: Some(issue),
        ..state("a")
    };
    let accounts = [user("a")];
    let recent = failed(SyncIssue::SetupFailed, chrono::Duration::minutes(5));
    assert!(plan(&accounts, &[recent], now).start.is_empty());
    let old = failed(SyncIssue::SetupFailed, chrono::Duration::hours(2));
    assert_eq!(plan(&accounts, &[old], now).start.len(), 1);
    let stopped = failed(SyncIssue::Stopped, chrono::Duration::minutes(1));
    assert_eq!(plan(&accounts, &[stopped], now).start.len(), 1);
}

#[test]
fn an_in_flight_reservation_is_not_raced() {
    let now = chrono::Utc::now();
    let reserving = |age| SyncState {
        enabled: false,
        has_endpoint: false,
        started_at: now - age,
        ..state("a")
    };
    let accounts = [user("a")];
    let fresh = reserving(chrono::Duration::seconds(10));
    assert!(plan(&accounts, &[fresh], now).start.is_empty());
    let abandoned = reserving(chrono::Duration::minutes(5));
    assert_eq!(plan(&accounts, &[abandoned], now).start.len(), 1);
}

// Reconcile, over the connectors services' shared fake.

use crate::outbound::accounts::ConnectedAccounts;
use call::domain::imports::{ImportedCall, ImportedCallPreview, ImportedCallRecord};
use call::domain::records::{CallEntityRecord, CallProvider};
use connectors::fake::{FakeConnection, FakeConnectors};
use std::sync::Mutex;

/// Sync rows in memory, recording which syncs were stopped.
#[derive(Default)]
struct FakeRepo {
    connections: Mutex<Vec<Connection>>,
    stopped: Mutex<Vec<Uuid>>,
    /// Queued webhook deliveries, claimed in order.
    events: Mutex<Vec<Event>>,
    webhook_outcomes: Mutex<Vec<(bool, Option<std::time::Duration>)>>,
    backfill: Mutex<BackfillState>,
    /// Every way a backfill page ended, in order.
    steps: Mutex<Vec<BackfillStep>>,
    fail_backfill_finish: bool,
    stalled_backfill_finish: Option<Arc<tokio::sync::Notify>>,
}

#[derive(Default)]
struct BackfillState {
    cursor: Option<String>,
    done: bool,
    attempts: i32,
    handled: Vec<NoteId>,
    note_failures: BTreeMap<String, NoteFailure>,
    seen_cursors: Vec<Vec<u8>>,
    listing_failures: i32,
    restarted: bool,
    lease_id: Option<Uuid>,
    deferrals: i32,
}

impl FakeRepo {
    fn syncing(user: MacroUserIdStr<'static>) -> Self {
        let repo = Self::default();
        repo.connections.lock().unwrap().push(Connection {
            id: macro_uuid::generate_uuid_v7(),
            namespace: macro_uuid::generate_uuid_v7(),
            user_id: user,
            scope: Scope::All,
            enabled: true,
            endpoint_id: Some("endpoint".to_owned()),
            secret: Some(SigningSecret("secret".to_owned())),
            started_at: chrono::Utc::now(),
            last_synced_at: None,
            last_error: None,
        });
        repo
    }
}

#[async_trait]
impl SyncRepository for FakeRepo {
    async fn by_user(&self, user: &MacroUserIdStr<'static>) -> Result<Option<Connection>> {
        let connections = self.connections.lock().unwrap();
        Ok(connections.iter().find(|c| &c.user_id == user).cloned())
    }
    async fn by_id(&self, id: Uuid) -> Result<Option<Connection>> {
        let connections = self.connections.lock().unwrap();
        Ok(connections.iter().find(|c| c.id == id).cloned())
    }
    async fn states(&self) -> Result<Vec<SyncState>> {
        let connections = self.connections.lock().unwrap();
        Ok(connections
            .iter()
            .map(|c| SyncState {
                id: c.id,
                user_id: c.user_id.clone(),
                scope: c.scope,
                enabled: c.enabled,
                has_endpoint: c.endpoint_id.is_some(),
                started_at: c.started_at,
                last_error: c.last_error,
            })
            .collect())
    }
    async fn reserve(&self, connection: &Connection) -> Result<bool> {
        let mut connections = self.connections.lock().unwrap();
        connections.retain(|held| held.user_id != connection.user_id);
        connections.push(connection.clone());
        Ok(true)
    }
    async fn activate(&self, id: Uuid, webhook: Webhook, scope: Scope) -> Result<bool> {
        let mut connections = self.connections.lock().unwrap();
        let Some(connection) = connections.iter_mut().find(|held| held.id == id) else {
            return Ok(false);
        };
        connection.enabled = true;
        connection.scope = scope;
        connection.endpoint_id = Some(webhook.id);
        connection.secret = Some(webhook.secret);
        Ok(true)
    }
    async fn stop(&self, id: Uuid) -> Result<()> {
        self.stopped.lock().unwrap().push(id);
        if let Some(connection) = self
            .connections
            .lock()
            .unwrap()
            .iter_mut()
            .find(|c| c.id == id)
        {
            connection.enabled = false;
        }
        Ok(())
    }
    async fn failed_setup(&self, _id: Uuid) -> Result<()> {
        Ok(())
    }
    async fn enqueue(&self, _id: Uuid, _event: Event) -> Result<()> {
        Ok(())
    }
    async fn claim(&self) -> Result<Option<Job>> {
        let mut events = self.events.lock().unwrap();
        if events.is_empty() {
            return Ok(None);
        }
        let connection = self.connections.lock().unwrap()[0].clone();
        Ok(Some(Job {
            connection,
            event: events.remove(0),
            lease_id: macro_uuid::generate_uuid_v7(),
            attempts: 1,
        }))
    }
    async fn finish(
        &self,
        _job: &Job,
        success: bool,
        retry_after: Option<std::time::Duration>,
    ) -> Result<()> {
        self.webhook_outcomes
            .lock()
            .unwrap()
            .push((success, retry_after));
        Ok(())
    }
    async fn claim_backfill(&self) -> Result<Option<BackfillJob>> {
        let connections = self.connections.lock().unwrap();
        let Some(connection) = connections.iter().find(|c| c.enabled) else {
            return Ok(None);
        };
        let mut backfill = self.backfill.lock().unwrap();
        if backfill.done {
            return Ok(None);
        }
        backfill.attempts += 1;
        let lease_id = macro_uuid::generate_uuid_v7();
        backfill.lease_id = Some(lease_id);
        Ok(Some(BackfillJob {
            connection: connection.clone(),
            cursor: backfill.cursor.clone(),
            lease_id,
            attempts: backfill.attempts,
            handled: backfill.handled.clone(),
            deferrals: backfill.deferrals,
            note_failures: backfill.note_failures.clone(),
            seen_cursors: backfill.seen_cursors.clone(),
            listing_failures: backfill.listing_failures,
            restarted: backfill.restarted,
        }))
    }
    async fn admits_backfill(&self, job: &BackfillJob) -> Result<bool> {
        let current = self
            .connections
            .lock()
            .unwrap()
            .iter()
            .any(|connection| connection.id == job.connection.id && connection.enabled);
        Ok(current && self.backfill.lock().unwrap().lease_id == Some(job.lease_id))
    }
    async fn save_backfill_failures(
        &self,
        _job: &BackfillJob,
        failures: &BTreeMap<String, NoteFailure>,
    ) -> Result<()> {
        self.backfill.lock().unwrap().note_failures = failures.clone();
        Ok(())
    }
    async fn mark_backfilled(&self, _job: &BackfillJob, note: &NoteId) -> Result<()> {
        self.backfill.lock().unwrap().handled.push(note.clone());
        Ok(())
    }
    async fn finish_backfill(&self, _job: &BackfillJob, step: BackfillStep) -> Result<()> {
        if self.fail_backfill_finish {
            return Err(rootcause::report!("test backfill finish failed"));
        }
        if let Some(started) = &self.stalled_backfill_finish {
            started.notify_one();
            std::future::pending::<()>().await;
        }
        let mut backfill = self.backfill.lock().unwrap();
        match &step {
            BackfillStep::Next { cursor, .. } => {
                backfill.cursor = Some(cursor.clone());
                backfill.seen_cursors.push(cursor_hash(cursor));
                backfill.attempts = 0;
                backfill.handled.clear();
                backfill.note_failures.clear();
                backfill.listing_failures = 0;
            }
            BackfillStep::RestartListing => {
                backfill.cursor = None;
                backfill.attempts = 0;
                backfill.handled.clear();
                backfill.note_failures.clear();
                backfill.seen_cursors.clear();
                backfill.listing_failures = 0;
                backfill.restarted = true;
            }
            BackfillStep::Done { .. } | BackfillStep::GaveUp(_) => {
                backfill.done = true;
                backfill.attempts = 0;
                backfill.handled.clear();
            }
            BackfillStep::Retry => backfill.listing_failures = 0,
            BackfillStep::RetryListing => backfill.listing_failures += 1,
            BackfillStep::Throttled(_) => backfill.attempts -= 1,
            BackfillStep::Deferred => {
                backfill.attempts -= 1;
                backfill.deferrals += 1;
            }
        }
        self.steps.lock().unwrap().push(step);
        Ok(())
    }
}

/// Granola, recording which webhooks were registered and unregistered.
#[derive(Default)]
struct FakeGranola {
    registered: Mutex<Vec<Uuid>>,
    unregistered: Mutex<Vec<Uuid>>,
}

#[async_trait]
impl Granola for FakeGranola {
    async fn register(
        &self,
        connection: &Connection,
        _url: &str,
        _scope: Scope,
    ) -> Result<Registration> {
        self.registered.lock().unwrap().push(connection.id);
        Ok(Registration::Registered(Webhook {
            id: format!("endpoint-{}", connection.id),
            secret: SigningSecret("secret".to_owned()),
        }))
    }
    async fn unregister(&self, connection: &Connection) -> Result<()> {
        self.unregistered.lock().unwrap().push(connection.id);
        Ok(())
    }
    async fn meeting(
        &self,
        _connection: &Connection,
        _note: &NoteId,
    ) -> Result<Option<ImportedCall>> {
        Ok(None)
    }
    async fn notes(&self, _connection: &Connection, _cursor: Option<&str>) -> Result<NotesPage> {
        Ok(NotesPage {
            notes: vec![],
            next: None,
        })
    }
}

/// History backfill rolled out to every user, or to none.
struct Rollout(bool);

#[async_trait]
impl BackfillRollout for Rollout {
    async fn enabled(&self, _user: &MacroUserIdStr<'static>) -> Result<bool> {
        Ok(self.0)
    }
}

struct AcceptAll;

impl DeliveryVerifier for AcceptAll {
    fn verify(&self, _secret: &SigningSecret, _delivery: &Delivery<'_>) -> bool {
        true
    }
}

struct NoCalls;

#[async_trait]
impl CallImportService for NoCalls {
    async fn ingest(&self, _call: ImportedCall) -> Result<Uuid> {
        Err(rootcause::report!("no calls in this test"))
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

type FakeService =
    Service<FakeRepo, FakeGranola, ConnectedAccounts<connectors::Connectors>, AcceptAll>;

fn service(repo: FakeRepo, fake: &FakeConnectors) -> FakeService {
    Service {
        repo,
        granola: FakeGranola::default(),
        accounts: ConnectedAccounts(Arc::new(fake.build())),
        verifier: AcceptAll,
        calls: Arc::new(NoCalls),
        backfill_rollout: Arc::new(Rollout(true)),
        public_url: "https://macro.example.com".to_owned(),
    }
}

/// A holder whose connection could not be resolved is not a removed
/// connection: reconcile fails and retries, and stops nothing.
#[tokio::test]
async fn a_holder_that_cannot_be_resolved_keeps_its_sync() {
    let fake = FakeConnectors::new()
        .with_connections_unreachable(&user("a"))
        .with_connection(&user("a"), FakeConnection::app("granola"))
        .with_connection(&user("b"), FakeConnection::app("granola"));
    let service = service(FakeRepo::syncing(user("a")), &fake);

    assert!(service.reconcile().await.is_err());

    assert!(service.repo.stopped.lock().unwrap().is_empty());
    assert!(service.granola.unregistered.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_removed_connection_stops_its_sync_and_unregisters_its_webhook() {
    let fake = FakeConnectors::new().with_connection(&user("b"), FakeConnection::app("granola"));
    let repo = FakeRepo::syncing(user("a"));
    let id = repo.connections.lock().unwrap()[0].id;
    let service = service(repo, &fake);

    service.reconcile().await.unwrap();

    assert_eq!(*service.repo.stopped.lock().unwrap(), vec![id]);
    assert_eq!(*service.granola.unregistered.lock().unwrap(), vec![id]);
}

/// Connecting Granola again, perhaps to another account, moves the sync
/// onto the new connection at once: the old webhook goes, a new one comes.
#[tokio::test]
async fn connecting_granola_restarts_the_sync() {
    let fake = FakeConnectors::new().with_connection(&user("a"), FakeConnection::app("granola"));
    let repo = FakeRepo::syncing(user("a"));
    let old = repo.connections.lock().unwrap()[0].id;
    let service = service(repo, &fake);

    service.connected(user("a")).await.unwrap();

    assert_eq!(*service.granola.unregistered.lock().unwrap(), vec![old]);
    let registered = service.granola.registered.lock().unwrap().clone();
    assert_eq!(registered.len(), 1);
    assert_ne!(registered[0], old);
    let current = service.repo.by_user(&user("a")).await.unwrap().unwrap();
    assert_eq!(current.id, registered[0]);
    assert!(current.enabled);
}

/// A user whose Granola connection gives no API access is not synced, even
/// right after connecting.
#[tokio::test]
async fn connecting_granola_without_api_access_starts_nothing() {
    let flagged = user("flagged");
    let fake = FakeConnectors::new()
        .with_connect_app("granola", false)
        .with_macro_connect_enabled(&flagged)
        .with_connection(&flagged, FakeConnection::app("granola"));
    let service = service(FakeRepo::default(), &fake);

    service.connected(flagged).await.unwrap();

    assert!(service.granola.registered.lock().unwrap().is_empty());
}

// History backfill, against a scripted Granola: the real REST adapter over
// the connectors fake, answering each request in turn.

use crate::outbound::api::GranolaApi;
use connectors::{ApiResponse, Connectors};
use serde_json::{Value, json};

/// Records every imported call instead of storing it.
#[derive(Default)]
struct RecordedCalls(Mutex<Vec<ImportedCall>>);

#[async_trait]
impl CallImportService for RecordedCalls {
    async fn ingest(&self, call: ImportedCall) -> Result<Uuid> {
        self.0.lock().unwrap().push(call);
        Ok(macro_uuid::generate_uuid_v7())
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

type ScriptedService = ScriptedOn<GranolaApi<Connectors>>;
type ScriptedOn<G> = Service<FakeRepo, G, ConnectedAccounts<Connectors>, AcceptAll>;

fn response(status: u16, body: Value) -> ApiResponse {
    ApiResponse {
        status: http::StatusCode::from_u16(status).unwrap(),
        headers: http::HeaderMap::new(),
        body: if body.is_null() {
            String::new()
        } else {
            body.to_string()
        },
    }
}

/// A syncing user whose Granola answers `responses` in turn through `wrap`
/// of the real adapter, recording calls.
fn scripted_with<G: Granola>(
    responses: Vec<ApiResponse>,
    rollout: bool,
    wrap: impl FnOnce(GranolaApi<Connectors>) -> G,
) -> (FakeConnectors, Arc<RecordedCalls>, ScriptedOn<G>) {
    let fake = FakeConnectors::new().with_connection(
        &user("a"),
        FakeConnection::app("granola").answering_in_turn(responses),
    );
    let connectors = Arc::new(fake.build());
    let calls = Arc::new(RecordedCalls::default());
    let service = Service {
        repo: FakeRepo::syncing(user("a")),
        granola: wrap(GranolaApi(connectors.clone())),
        accounts: ConnectedAccounts(connectors),
        verifier: AcceptAll,
        calls: calls.clone(),
        backfill_rollout: Arc::new(Rollout(rollout)),
        public_url: "https://macro.example.com".to_owned(),
    };
    (fake, calls, service)
}

/// A syncing user, opted into backfill, whose Granola answers `responses`
/// in turn.
fn scripted(responses: Vec<(u16, Value)>) -> (FakeConnectors, Arc<RecordedCalls>, ScriptedService) {
    let responses = responses
        .into_iter()
        .map(|(status, body)| response(status, body))
        .collect();
    scripted_with(responses, true, |api| api)
}

/// A note as the list returns it.
fn listed(id: &str) -> Value {
    json!({"id": id, "object": "note", "title": "Listed", "owner": {"email": "owner@example.com"},
        "created_at": "2026-09-01T10:00:00Z", "updated_at": "2026-09-01T11:00:00Z",
        "deleted_at": null})
}

fn page(ids: &[&str], cursor: Option<&str>) -> (u16, Value) {
    let notes: Vec<Value> = ids.iter().map(|id| listed(id)).collect();
    (
        200,
        json!({"notes": notes, "hasMore": cursor.is_some(), "cursor": cursor}),
    )
}

fn deleted(id: &str) -> Value {
    json!({"id": id, "object": "note", "title": "Gone", "owner": {"email": "owner@example.com"},
        "created_at": "2026-09-01T10:00:00Z", "updated_at": "2026-09-01T11:00:00Z",
        "deleted_at": "2026-09-02T00:00:00Z"})
}

/// The note as `GET /notes/{id}` returns it, with the owner's private notes.
fn note(id: &str) -> (u16, Value) {
    (
        200,
        json!({"id": id, "object": "note", "title": format!("Meeting {id}"),
            "owner": {"name": "Owner", "email": "owner@example.com"},
            "created_at": "2026-09-01T10:00:00Z", "updated_at": "2026-09-01T11:00:00Z",
            "deleted_at": null, "web_url": format!("https://notes.granola.ai/d/{id}"),
            "calendar_event":null, "summary_text":"Agreed next steps",
            "attendees": [{"name": "Guest", "email": "guest@example.com"}],
            "summary_markdown": "Agreed next steps",
            "private_notes_text": "Private scratch note",
            "private_notes_markdown": "Private scratch note"}),
    )
}

/// No transcript for the note; the meeting still imports.
fn no_transcript() -> (u16, Value) {
    (404, json!({"code":"NOT_FOUND"}))
}

fn imported_ids(calls: &RecordedCalls) -> Vec<String> {
    calls
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|call| call.source.external_id.as_ref().to_owned())
        .collect()
}

mod backfill;
mod round_one;
mod telemetry;

fn next(cursor: &str, skipped: Vec<SkippedNote>) -> BackfillStep {
    BackfillStep::Next {
        cursor: cursor.into(),
        skipped,
    }
}

fn done(skipped: Vec<SkippedNote>) -> BackfillStep {
    BackfillStep::Done { skipped }
}

fn skip(id: &str, reason: SkipReason) -> SkippedNote {
    SkippedNote {
        note_id: NoteId(id.into()),
        reason,
    }
}

/// Granola, slowed so each note takes the given time to fetch.
struct Slow<G>(G, std::time::Duration, Option<&'static str>);

#[async_trait]
impl<G: Granola> Granola for Slow<G> {
    async fn register(
        &self,
        connection: &Connection,
        url: &str,
        scope: Scope,
    ) -> Result<Registration> {
        self.0.register(connection, url, scope).await
    }
    async fn unregister(&self, connection: &Connection) -> Result<()> {
        self.0.unregister(connection).await
    }
    async fn meeting(
        &self,
        connection: &Connection,
        note: &NoteId,
    ) -> Result<Option<ImportedCall>> {
        if self.2.is_none_or(|id| id == note.as_ref()) {
            tokio::time::sleep(self.1).await;
        }
        self.0.meeting(connection, note).await
    }
    async fn notes(&self, connection: &Connection, cursor: Option<&str>) -> Result<NotesPage> {
        self.0.notes(connection, cursor).await
    }
}
