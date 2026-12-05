//! API -> PostgreSQL admission -> worker -> shared executor regressions.
//! Access, agent side effects, and broker redelivery are simulated; no model or
//! Kafka connection is made. Each test owns an isolated migrated database.

use std::{
    future::pending,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use bots_outbound::pg_bots_repo::PgBotsRepo;
use chrono::Utc;
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use entity_registry_core::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use github_outbound::pg_installation_claims::PgGithubInstallationClaims;
use macro_authorization::{
    InternalIdentityClaims, MacroAuthorizationError, MacroAuthorizationService,
    MacroAuthorizationState,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike as _;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::{Uuid, generate_uuid_v7};
use rootcause::Report;
use scheduled_action::{
    domain::{
        event_runs::{
            AuthorizedEventRun, CancellationReason, ClaimToken, ClaimedEventRun,
            CurrentOwnerAccess, EventAccessCapability, EventExecutor, EventIngestion,
            EventIngestionResult, EventRunKey, EventRunOutcome, EventRunRepository,
            FinalizationResult, PageSize, PendingEventRun,
            admission::EventAdmissionService,
            dispatch::{DispatchResult, EventDispatchService, EventRunDispatch},
        },
        event_trigger::EventName,
        event_trigger::{
            EventEntityType, EventId, EventPayload, EventReference, EventRejection, IncomingEvent,
            MessageFact,
        },
        execution::ExecutionHandle,
        models::{
            ExecutionResource, ExecutionResourceType, MAX_ACTION_TIME, ScheduledAction,
            ScheduledActionUpdate,
        },
        ports::{RoutineRun, ScheduledActionLiveUpdate, ScheduledActionRepo, ScheduledAgentRunner},
        service::ScheduledActionServiceImpl,
    },
    inbound::{
        axum_router::{ScheduledActionRouterState, scheduled_action_router},
        event_run_worker::run_event_worker,
        task_dates::RoutineTaskDates,
    },
    outbound::{
        email_owner_inboxes::EmailOwnerInboxes, event_access::EventAccessAdapter,
        inprocess_executor::InProcessExecutor, pg_event_run_repo::PgEventRunRepo,
        pg_inbox_delegates::PgInboxDelegates, pg_scheduled_action_repo::PgScheduledActionRepo,
    },
};
use serde_json::{Value, json};
use shared_types::user::UserContext;
use sqlx::PgPool;
use task_date_firings_core::ports::FiringHandler;
use tokio::sync::{Semaphore, mpsc};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tower::ServiceExt;
use {
    entity_access_core::models::AccessLevel, entity_access_core::models::Entity,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::EntityPermission,
    entity_access_core::models::EntityType,
};
use {
    macro_authorization_core::models::InternalIdentityClaims,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};
use {
    scheduled_action_core::event_runs::AuthorizedEventRun,
    scheduled_action_core::event_runs::ClaimToken,
    scheduled_action_core::event_runs::ClaimedEventRun,
    scheduled_action_core::event_runs::CurrentOwnerAccess,
    scheduled_action_core::event_runs::EventAccessCapability,
    scheduled_action_core::event_runs::EventExecutor,
    scheduled_action_core::event_runs::EventIngestion,
    scheduled_action_core::event_runs::EventIngestionResult,
    scheduled_action_core::event_runs::EventRunKey,
    scheduled_action_core::event_runs::EventRunOutcome,
    scheduled_action_core::event_runs::EventRunRepository,
    scheduled_action_core::event_runs::FinalizationResult,
    scheduled_action_core::event_runs::PageSize,
    scheduled_action_core::event_runs::PendingEventRun,
    scheduled_action_core::event_runs::admission::EventAdmissionService,
    scheduled_action_core::event_runs::dispatch::DispatchResult,
    scheduled_action_core::event_runs::dispatch::EventDispatchService,
    scheduled_action_core::event_runs::dispatch::EventRunDispatch,
    scheduled_action_core::event_trigger::EventEntityType,
    scheduled_action_core::event_trigger::EventId, scheduled_action_core::event_trigger::EventName,
    scheduled_action_core::event_trigger::EventPayload,
    scheduled_action_core::event_trigger::EventReference,
    scheduled_action_core::event_trigger::EventRejection,
    scheduled_action_core::event_trigger::IncomingEvent,
    scheduled_action_core::event_trigger::MessageFact,
    scheduled_action_core::execution::ExecutionHandle,
    scheduled_action_core::models::ExecutionResource,
    scheduled_action_core::models::ExecutionResourceType,
    scheduled_action_core::models::MAX_ACTION_TIME, scheduled_action_core::models::ScheduledAction,
    scheduled_action_core::models::ScheduledActionUpdate, scheduled_action_core::ports::RoutineRun,
    scheduled_action_core::ports::ScheduledActionLiveUpdate,
    scheduled_action_core::ports::ScheduledActionRepo,
    scheduled_action_core::ports::ScheduledAgentRunner,
    scheduled_action_core::service::ScheduledActionServiceImpl,
    scheduled_action_inbound::axum_router::ScheduledActionRouterState,
    scheduled_action_inbound::axum_router::scheduled_action_router,
    scheduled_action_inbound::event_run_worker::run_event_worker,
    scheduled_action_inbound::task_dates::RoutineTaskDates,
    scheduled_action_outbound::email_owner_inboxes::EmailOwnerInboxes,
    scheduled_action_outbound::inprocess_executor::InProcessExecutor,
    scheduled_action_outbound::pg_event_run_repo::PgEventRunRepo,
    scheduled_action_outbound::pg_inbox_delegates::PgInboxDelegates,
    scheduled_action_outbound::pg_scheduled_action_repo::PgScheduledActionRepo,
};
use {
    task_date_firings_core::models::TaskDateFiring, task_date_firings_core::models::TaskDateKind,
};

const USER: &str = "macro|event-run@macro.com";
const ACTOR: &str = "macro|event-actor@macro.com";
/// USER's team, the same in every test database: a user's access source ids
/// are cached per process for a few seconds, by user alone.
const USER_TEAM: Uuid = Uuid::from_u128(0x0190_0000_0000_7000_8000_0000_0000_00a1);
const BOT: &str = "bot|01900000-0000-7000-8000-000000000004";
const TEST_TIMEOUT: Duration = Duration::from_secs(10);

fn page() -> PageSize {
    PageSize::try_from(100).unwrap()
}

#[derive(Clone)]
struct FakeAuth;
impl MacroAuthorizationService for FakeAuth {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        if jwt != "owner" {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        Ok(UserContext {
            user_id: USER.into(),
            ..Default::default()
        })
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        Report<MacroAuthorizationError>,
    > {
        self.authorize(jwt)
            .await
            .map(macro_authorization_core::models::ValidatedCredential::session)
    }
    async fn authorize_internal(
        &self,
        _: &str,
        _: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

struct FakeAccess;
impl CurrentOwnerAccess for FakeAccess {
    async fn authorize(
        &self,
        owner: &MacroUserIdStr<'static>,
        event: &EventReference,
    ) -> Result<Option<EventAccessCapability>, Report> {
        // The event actor is intentionally different from the routine owner.
        assert_eq!(owner.as_ref(), USER);
        let entity = Entity {
            entity_id: event.entity_id().unwrap().to_string(),
            entity_type: match event.entity_type() {
                EventEntityType::Document => EntityType::Document,
                EventEntityType::Channel => EntityType::Channel,
                EventEntityType::EmailThread => EntityType::EmailThread,
                EventEntityType::Call => EntityType::Call,
                EventEntityType::GithubInstallation => {
                    unreachable!("these routines watch Macro events only")
                }
            },
        };
        let access = match event.entity_type() {
            EventEntityType::Document => EventAccessCapability::Document(
                EntityAccessReceipt::try_new_authenticated_user(
                    owner.clone(),
                    entity,
                    EntityPermission::AccessLevel {
                        access_level: AccessLevel::View,
                    },
                )
                .unwrap(),
            ),
            EventEntityType::Channel => EventAccessCapability::Channel(
                EntityAccessReceipt::try_new_authenticated_user(
                    owner.clone(),
                    entity,
                    EntityPermission::ChannelViewOnly,
                )
                .unwrap(),
            ),
            EventEntityType::EmailThread => EventAccessCapability::EmailThread(
                EntityAccessReceipt::try_new_authenticated_user(
                    owner.clone(),
                    entity,
                    EntityPermission::AccessLevel {
                        access_level: AccessLevel::View,
                    },
                )
                .unwrap(),
            ),
            EventEntityType::Call => EventAccessCapability::Call(
                EntityAccessReceipt::try_new_authenticated_user(
                    owner.clone(),
                    entity,
                    EntityPermission::AccessLevel {
                        access_level: AccessLevel::View,
                    },
                )
                .unwrap(),
            ),
            EventEntityType::GithubInstallation => {
                unreachable!("these routines watch Macro events only")
            }
        };
        Ok(Some(access))
    }
}

#[derive(Default)]
struct FakeRunner {
    calls: Mutex<Vec<(Uuid, Option<EventReference>)>>,
    fail_event: Mutex<Option<EventId>>,
    permits: Option<Semaphore>,
    outputs: Mutex<Vec<IncomingEvent>>,
    emit_bot_outputs: bool,
}
impl ScheduledAgentRunner for FakeRunner {
    async fn prepare(
        &self,
        _: &ScheduledAction,
        handle: &mut ExecutionHandle,
    ) -> anyhow::Result<()> {
        handle.resource = Some(ExecutionResource {
            resource_type: ExecutionResourceType::Chat,
            id: generate_uuid_v7().to_string(),
        });
        Ok(())
    }
    async fn cancel(&self, _: &ScheduledAction, _: &ExecutionHandle) -> anyhow::Result<()> {
        Ok(())
    }
    async fn run(
        &self,
        action: &ScheduledAction,
        _: &mut ExecutionHandle,
        firing: RoutineRun<'_>,
    ) -> anyhow::Result<()> {
        let event = firing.event();
        self.calls
            .lock()
            .unwrap()
            .push((action.id.unwrap(), event.cloned()));
        if let Some(permits) = &self.permits {
            permits.acquire().await.unwrap().forget();
        }
        if self.emit_bot_outputs {
            let mut outputs = self.outputs.lock().unwrap();
            outputs.push(incoming("document.updated", BOT));
            outputs.push(incoming("channel.message_posted", BOT));
        }
        if event.is_some_and(|event| Some(event.event_id()) == *self.fail_event.lock().unwrap()) {
            anyhow::bail!("simulated agent failure after side effects");
        }
        Ok(())
    }
}

struct NoLiveUpdates;
impl ScheduledActionLiveUpdate for NoLiveUpdates {
    async fn publish_update(&self, _: ScheduledActionUpdate) {}
}

type ActionRepo = PgScheduledActionRepo<PgBotsRepo>;
type Executor = InProcessExecutor<ActionRepo, NoLiveUpdates, FakeRunner>;
type Admission<A = FakeAccess> = EventAdmissionService<PgEventRunRepo, A, PgInboxDelegates>;
type Dispatch<A = FakeAccess> = EventDispatchService<PgEventRunRepo, A, Executor, Everyone>;
/// The check the harness gives routines: the owner's relationship with the
/// entity, read through the entity-access service.
type OwnerAccess =
    EventAccessAdapter<EntityAccessServiceImpl<PgAccessRepository>, PgGithubInstallationClaims>;

/// Every owner is in the event routines rollout.
#[derive(Clone, Copy)]
struct Everyone;
impl scheduled_action_core::event_rollout::EventRoutineRollout for Everyone {
    async fn enabled_for(&self, _: &MacroUserIdStr<'_>) -> Result<bool, rootcause::Report> {
        Ok(true)
    }

    async fn email_labels_enabled_for(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<bool, rootcause::Report> {
        Ok(true)
    }
    async fn task_dates_enabled_for(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<bool, rootcause::Report> {
        Ok(true)
    }

    async fn sub_routines_enabled_for(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<bool, rootcause::Report> {
        Ok(true)
    }
}

async fn insert_user(pool: &PgPool, user: &str) {
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2) ON CONFLICT DO NOTHING",
        generate_uuid_v7(), user,
    ).execute(pool).await.unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id)
           SELECT $1, $1, id FROM macro_user WHERE email = $1 ON CONFLICT DO NOTHING"#,
        user,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn insert_team(pool: &PgPool, team: Uuid, member: &str) {
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Team', $2)",
        team,
        member,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'member')",
        member,
        team,
    )
    .execute(pool)
    .await
    .unwrap();
}

struct Harness {
    pool: PgPool,
    app: Router,
    actions: Arc<ActionRepo>,
    runs: Arc<PgEventRunRepo>,
    runner: Arc<FakeRunner>,
    executor: Arc<Executor>,
    tracker: TaskTracker,
    // Keep the cron notification receiver alive; these tests drive dispatch explicitly.
    _notifications: mpsc::Receiver<scheduled_action_core::models::DispatchEvent>,
}
impl Harness {
    async fn new(pool: PgPool, runner: FakeRunner) -> Self {
        insert_user(&pool, USER).await;
        insert_team(&pool, USER_TEAM, USER).await;
        let actions = Arc::new(PgScheduledActionRepo::new(
            pool.clone(),
            OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(pool.clone()))),
        ));
        let runs = Arc::new(PgEventRunRepo::new(pool.clone()));
        let runner = Arc::new(runner);
        let tracker = TaskTracker::new();
        let executor = Arc::new(InProcessExecutor::new(
            actions.clone(),
            runner.clone(),
            Arc::new(NoLiveUpdates),
            tracker.clone(),
            CancellationToken::new(),
        ));
        let (tx, notifications) = mpsc::channel(100);
        let access = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
            pool.clone(),
        )));
        let service =
            ScheduledActionServiceImpl::new(actions.clone(), executor.clone(), tx, access.clone())
                .with_event_routines(Everyone)
                .with_owner_inboxes(Arc::new(EmailOwnerInboxes(
                    email_outbound::EmailPgRepo::new(
                        pool.clone(),
                        Arc::new(PgAccessRepository::new(pool.clone())),
                    ),
                )));
        let app = scheduled_action_router(ScheduledActionRouterState {
            service: Arc::new(service),
            access_service: access,
            authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuth)),
        });
        Self {
            pool,
            app,
            actions,
            runs,
            runner,
            executor,
            tracker,
            _notifications: notifications,
        }
    }
    fn admission(&self) -> Admission {
        self.admission_with(Arc::new(FakeAccess))
    }
    fn admission_with<A: CurrentOwnerAccess>(&self, access: Arc<A>) -> Admission<A> {
        // Fresh adapters model restarted intake using only durable state.
        EventAdmissionService::new(
            Arc::new(PgEventRunRepo::new(self.pool.clone())),
            access,
            Arc::new(PgInboxDelegates::new(self.pool.clone())),
            PageSize::try_from(1).unwrap(),
        )
    }
    fn dispatch(&self) -> Dispatch {
        self.dispatch_with(Arc::new(FakeAccess))
    }
    fn dispatch_with<A: CurrentOwnerAccess>(&self, access: Arc<A>) -> Dispatch<A> {
        EventDispatchService::new(
            Arc::new(PgEventRunRepo::new(self.pool.clone())),
            access,
            self.executor.clone(),
            Everyone,
        )
    }
    fn owner_access(&self) -> Arc<OwnerAccess> {
        Arc::new(EventAccessAdapter::new(
            EntityAccessServiceImpl::new(PgAccessRepository::new(self.pool.clone())),
            PgGithubInstallationClaims::new(self.pool.clone()),
        ))
    }
    /// Ingests `event` as the harness does, checking each owner's access.
    async fn ingest_checked(&self, event: &IncomingEvent, inserted: u64) {
        assert_eq!(
            self.admission_with(self.owner_access())
                .ingest(event)
                .await
                .unwrap(),
            EventIngestionResult::Admitted { inserted }
        );
    }
    /// Dispatches the oldest pending run as the harness does, checking its
    /// owner's access again.
    async fn dispatch_checked(&self) -> DispatchResult {
        self.dispatch_with(self.owner_access())
            .dispatch(self.head().await, pending())
            .await
            .unwrap()
    }
    async fn create(&self, body: Value) -> Value {
        let (status, action) = request(&self.app, "POST", "/scheduled-actions", body).await;
        assert_eq!(status, StatusCode::CREATED, "{action}");
        // UUIDv7 publication times have millisecond precision, while API activation
        // uses PostgreSQL timestamps. Publish strictly after the activation tick.
        let activation = Utc::now().timestamp_millis();
        while Utc::now().timestamp_millis() <= activation {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        action
    }
    async fn ingest(&self, event: &IncomingEvent, inserted: u64) {
        assert_eq!(
            self.admission().ingest(event).await.unwrap(),
            EventIngestionResult::Admitted { inserted }
        );
    }
    async fn head(&self) -> PendingEventRun {
        self.runs.pending_runs(page()).await.unwrap().remove(0)
    }
    async fn dispatch_head(&self) {
        assert_eq!(
            self.dispatch()
                .dispatch(self.head().await, pending())
                .await
                .unwrap(),
            DispatchResult::Finished(FinalizationResult::Finalized)
        );
    }
    async fn count(&self) -> i64 {
        sqlx::query_scalar!("SELECT count(*) FROM scheduled_action_event_run")
            .fetch_one(&self.pool)
            .await
            .unwrap()
            .unwrap()
    }
    async fn state(&self, key: EventRunKey) -> (String, Option<Value>, Option<Uuid>) {
        let row = sqlx::query!(
            "SELECT state, outcome, execution_record_id FROM scheduled_action_event_run WHERE action_id = $1 AND event_id = $2",
            key.action_id, key.event_id.as_uuid(),
        ).fetch_one(&self.pool).await.unwrap();
        (row.state, row.outcome, row.execution_record_id)
    }
    async fn assert_terminal(&self, key: EventRunKey, outcome: EventRunOutcome, history: bool) {
        let (state, stored, record) = self.state(key).await;
        assert_eq!(state, "finished");
        assert_eq!(stored, Some(serde_json::to_value(outcome).unwrap()));
        assert_eq!(record.is_some(), history);
    }
    async fn claim_head(&self) -> ClaimedEventRun {
        let head = self.head().await;
        let configuration = self
            .runs
            .current_configuration(head.action_id)
            .await
            .unwrap()
            .unwrap();
        let access = FakeAccess
            .authorize(configuration.owner.as_user().unwrap(), &head.event)
            .await
            .unwrap()
            .unwrap();
        let authorized = AuthorizedEventRun::prepare(head, &configuration, access).unwrap();
        let now = Utc::now();
        self.runs
            .claim(
                authorized,
                ClaimToken::generate(),
                now,
                now + MAX_ACTION_TIME,
            )
            .await
            .unwrap()
            .unwrap()
    }
    fn event_calls(&self) -> Vec<EventRunKey> {
        self.runner
            .calls
            .lock()
            .unwrap()
            .iter()
            .map(|(action_id, event)| EventRunKey {
                action_id: *action_id,
                event_id: event.as_ref().unwrap().event_id(),
            })
            .collect()
    }
}

async fn request(app: &Router, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .header(header::AUTHORIZATION, "Bearer owner")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}
/// The plain-text answer a refusal carries.
async fn request_text(app: &Router, method: &str, uri: &str, body: Value) -> (StatusCode, String) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .header(header::AUTHORIZATION, "Bearer owner")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}
fn cron_action() -> Value {
    json!({"name":"cron", "kind":"Agent", "trigger":{"type":"cron", "schedule":"0 0 9 * * *", "timezone":"UTC"}, "task":{"model":"model", "prompt":"instructions", "user_prompt":"task"}, "enabled":true})
}
fn event_action() -> Value {
    json!({"name":"events", "kind":"Agent", "trigger":{"type":"events", "filters":[{"events":["document.updated", "channel.message_posted"]}]}, "task":{"model":"model", "prompt":"instructions", "user_prompt":"task"}, "enabled":true})
}
fn action_id(action: &Value) -> Uuid {
    action["id"].as_str().unwrap().parse().unwrap()
}
fn key(action_id: Uuid, event: &IncomingEvent) -> EventRunKey {
    EventRunKey {
        action_id,
        event_id: EventId::try_from(event.event_id).unwrap(),
    }
}
/// Channel posts arrive on `macro.messages` as `message.posted` with a channel parent.
fn posted_message(mut envelope: Value) -> MessageFact {
    let metadata = &mut envelope["metadata"];
    metadata["parent"] = json!({"type": "channel", "id": metadata["channel_id"]});
    metadata["root_id"] = metadata["message_id"].clone();
    envelope["event_type"] = json!("message.posted");
    match serde_json::from_value(envelope).unwrap() {
        messages_core::events::MessageTopicEvent::Posted(data) => MessageFact::Posted(data),
        other => panic!("expected a posted message fact, got {other:?}"),
    }
}
fn incoming(name: &str, actor: &str) -> IncomingEvent {
    let envelope = json!({"event_type":name, "metadata":{
        "document_id":generate_uuid_v7(), "owner":USER, "actor":actor,
        "actor_user_id":ACTOR, "share_permission_updated":false,
        "channel_id":generate_uuid_v7(), "message_id":generate_uuid_v7(),
        "sender":actor, "channel_type":"public", "content":"simulated tool output", "mentions":[], "attachments":[],
        "created_at":Utc::now(), "updated_at":Utc::now()
    }});
    published(name, envelope)
}
fn published(name: &str, envelope: Value) -> IncomingEvent {
    IncomingEvent {
        event_id: generate_uuid_v7(),
        schema_version: 1,
        routine_id: None,
        payload: if name.starts_with("document.") {
            EventPayload::Document(serde_json::from_value(envelope).unwrap())
        } else if name == "channel.message_posted" {
            EventPayload::Message(posted_message(envelope))
        } else {
            EventPayload::Channel(serde_json::from_value(envelope).unwrap())
        },
    }
}
/// `name` about the document or channel `entity_id`, which `owner` owns,
/// done by someone other than the routine's owner. A created task is a
/// created document of the task type.
fn about(name: &str, entity_id: Uuid, owner: &str) -> IncomingEvent {
    let (name, sub_type) = match name {
        "task.created" => ("document.created", Some("task")),
        name => (name, None),
    };
    let envelope = json!({"event_type":name, "metadata":{
        "document_id":entity_id, "owner":owner, "actor":ACTOR, "actor_user_id":ACTOR,
        "document_name":"Plan", "sub_type":sub_type, "share_permission_updated":false,
        "channel_id":entity_id, "message_id":generate_uuid_v7(), "sender":ACTOR,
        "channel_type":"public", "content":"hello", "mentions":[], "attachments":[],
        "created_at":Utc::now(), "updated_at":Utc::now()
    }});
    published(name, envelope)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn cron_and_event_routines_share_crud_and_manual_execution(pool: PgPool) {
    let h = Harness::new(pool, FakeRunner::default()).await;
    let cron = h.create(cron_action()).await;
    let events = h.create(event_action()).await;
    assert_eq!(cron["schedule"], cron["trigger"]["schedule"]);
    assert!(events.get("schedule").is_none());
    assert!(events["next_run_at"].is_null());
    let (status, list) = request(&h.app, "GET", "/scheduled-actions", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], cron["id"]);
    let (_, all) = request(
        &h.app,
        "GET",
        "/scheduled-actions?include_events=true",
        Value::Null,
    )
    .await;
    assert_eq!(all.as_array().unwrap().len(), 2);

    for (created, mut input) in [(cron, cron_action()), (events, event_action())] {
        let id = action_id(&created);
        let url = format!("/scheduled-actions/{id}");
        input["name"] = json!("updated");
        let (status, updated) = request(&h.app, "PUT", &url, input).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(updated["configuration_revision"], 2);
        assert_eq!(updated["name"], "updated");
        let (status, execution) =
            request(&h.app, "POST", &format!("{url}/execute"), Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        h.tracker.close();
        tokio::time::timeout(TEST_TIMEOUT, h.tracker.wait())
            .await
            .unwrap();
        let (status, history) =
            request(&h.app, "GET", &format!("{url}/history"), Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(history.as_array().unwrap().len(), 1);
        assert_eq!(history[0]["resource_id"], execution["chat_id"]);
        assert_eq!(history[0]["is_success"], true);
        assert_eq!(
            request(&h.app, "DELETE", &url, Value::Null).await.0,
            StatusCode::NO_CONTENT
        );
        assert!(h.actions.get_action(&id).await.unwrap().is_none());
    }
    assert_eq!(h.count().await, 0);
    let calls = h.runner.calls.lock().unwrap();
    assert_eq!(calls.len(), 2);
    assert!(calls.iter().all(|(_, context)| context.is_none()));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn two_worker_replicas_queue_two_arrivals_while_active_without_rerunning_failure(
    pool: PgPool,
) {
    let h = Harness::new(
        pool,
        FakeRunner {
            permits: Some(Semaphore::new(0)),
            ..Default::default()
        },
    )
    .await;
    let id = action_id(&h.create(event_action()).await);
    let first = incoming("document.updated", ACTOR);
    *h.runner.fail_event.lock().unwrap() = Some(key(id, &first).event_id);
    h.ingest(&first, 1).await;
    let shutdown = CancellationToken::new();
    let executions = TaskTracker::new();
    let mut workers = Vec::new();
    for _ in 0..2 {
        workers.push(tokio::spawn(run_event_worker(
            h.dispatch(),
            shutdown.clone(),
            executions.clone(),
            PageSize::try_from(2).unwrap(),
        )));
    }
    tokio::time::timeout(TEST_TIMEOUT, async {
        while h.event_calls().is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let second = incoming("document.updated", ACTOR);
    let third = incoming("document.updated", ACTOR);
    h.ingest(&second, 1).await;
    h.ingest(&third, 1).await;
    h.ingest(&second, 0).await;
    h.ingest(&first, 0).await;
    assert_eq!(h.count().await, 3);
    assert_eq!(h.event_calls(), vec![key(id, &first)]);
    assert!(h.runs.pending_runs(page()).await.unwrap().is_empty());
    assert_eq!(h.state(key(id, &second)).await.0, "pending");
    assert_eq!(h.state(key(id, &third)).await.0, "pending");
    h.runner.permits.as_ref().unwrap().add_permits(3);
    tokio::time::timeout(TEST_TIMEOUT, async {
        while h.actions.get_execution_records(&id).await.unwrap().len() < 3 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    shutdown.cancel();
    for worker in workers {
        tokio::time::timeout(TEST_TIMEOUT, worker)
            .await
            .unwrap()
            .unwrap();
    }
    executions.close();
    tokio::time::timeout(TEST_TIMEOUT, executions.wait())
        .await
        .unwrap();
    assert_eq!(
        h.event_calls(),
        vec![key(id, &first), key(id, &second), key(id, &third)]
    );
    h.assert_terminal(key(id, &first), EventRunOutcome::Failed, true)
        .await;
    for event in [&second, &third] {
        h.assert_terminal(key(id, event), EventRunOutcome::Succeeded, true)
            .await;
    }
    h.ingest(&first, 0).await;
    assert!(h.dispatch().pending(page()).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn overlapping_filters_and_multiple_routines_deduplicate_concurrent_redelivery(pool: PgPool) {
    let h = Harness::new(pool, FakeRunner::default()).await;
    let mut input = event_action();
    input["trigger"]["filters"]
        .as_array_mut()
        .unwrap()
        .push(json!({"events":["document.updated"]}));
    let a = action_id(&h.create(input.clone()).await);
    let b = action_id(&h.create(input).await);
    let event = incoming("document.updated", ACTOR);
    let intake_a = h.admission();
    let intake_b = h.admission();
    let (left, right) = tokio::join!(intake_a.ingest(&event), intake_b.ingest(&event));
    let inserted = [left.unwrap(), right.unwrap()]
        .into_iter()
        .map(|result| match result {
            EventIngestionResult::Admitted { inserted } => inserted,
            other => panic!("unexpected rejection: {other:?}"),
        })
        .sum::<u64>();
    assert_eq!(inserted, 2);
    assert_eq!(h.count().await, 2);
    let heads = h.runs.pending_runs(page()).await.unwrap();
    assert_eq!(heads.len(), 2);
    let worker_a = h.dispatch();
    let worker_b = h.dispatch();
    let (left, right) = tokio::join!(
        worker_a.dispatch(heads[0].clone(), pending()),
        worker_b.dispatch(heads[0].clone(), pending())
    );
    let results = [left.unwrap(), right.unwrap()];
    assert!(results.contains(&DispatchResult::Finished(FinalizationResult::Finalized)));
    assert!(results.contains(&DispatchResult::NotStarted));
    h.dispatch_head().await;
    h.ingest(&event, 0).await;
    for id in [a, b] {
        h.assert_terminal(key(id, &event), EventRunOutcome::Succeeded, true)
            .await;
        assert_eq!(
            h.event_calls()
                .iter()
                .filter(|run| run.action_id == id)
                .count(),
            1
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn crash_before_admission_commit_and_after_admission_before_offset_commit(pool: PgPool) {
    let h = Harness::new(pool, FakeRunner::default()).await;
    let id = action_id(&h.create(event_action()).await);
    let event = incoming("document.updated", ACTOR);
    let mut lock = h.pool.begin().await.unwrap();
    sqlx::query_scalar!(
        "SELECT id FROM scheduled_action WHERE id = $1 FOR UPDATE SKIP LOCKED",
        id
    )
    .fetch_one(&mut *lock)
    .await
    .unwrap();
    // Hold the admission transaction before it can insert/commit, then drop the
    // intake future as a process crash would. No acknowledgment is simulated.
    assert!(
        tokio::time::timeout(Duration::from_millis(100), h.admission().ingest(&event))
            .await
            .is_err()
    );
    assert_eq!(h.count().await, 0);
    lock.rollback().await.unwrap();
    h.ingest(&event, 1).await;
    // Crash after durable admission but before Kafka offset commit: a fresh
    // intake instance receives the identical event ID and must insert nothing.
    h.ingest(&event, 0).await;
    assert_eq!(h.count().await, 1);
    h.dispatch_head().await;
    h.assert_terminal(key(id, &event), EventRunOutcome::Succeeded, true)
        .await;
    assert_eq!(h.event_calls(), vec![key(id, &event)]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn crashes_after_start_and_after_side_effects_are_interrupted_without_reexecution(
    pool: PgPool,
) {
    let h = Harness::new(
        pool,
        FakeRunner {
            emit_bot_outputs: true,
            ..Default::default()
        },
    )
    .await;
    let id = action_id(&h.create(event_action()).await);
    let before_runner = incoming("document.updated", ACTOR);
    let after_runner = incoming("document.updated", ACTOR);
    let later = incoming("document.updated", ACTOR);
    for event in [&before_runner, &after_runner, &later] {
        h.ingest(event, 1).await;
    }

    let claimed = h.claim_head().await;
    let deadline = claimed.deadline;
    drop(claimed); // Started committed, but runner was never invoked.
    assert!(h.event_calls().is_empty());
    assert!(h.runner.outputs.lock().unwrap().is_empty());
    assert!(h.dispatch().pending(page()).await.unwrap().is_empty());
    assert_eq!(h.runs.reconcile(deadline, page()).await.unwrap(), 1);
    h.assert_terminal(key(id, &before_runner), EventRunOutcome::Interrupted, false)
        .await;
    h.ingest(&before_runner, 0).await;

    let claimed = h.claim_head().await;
    assert_eq!(claimed.run.pending.key(), key(id, &after_runner));
    let execution = h.executor.execute(&claimed, pending()).await;
    assert_eq!(execution.outcome, EventRunOutcome::Succeeded);
    assert_eq!(h.runner.outputs.lock().unwrap().len(), 2);
    let deadline = claimed.deadline;
    drop(execution); // Side effect happened; terminal transaction never ran.
    drop(claimed);
    assert_eq!(h.state(key(id, &after_runner)).await.0, "started");
    assert!(
        h.actions
            .get_execution_records(&id)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(h.dispatch().pending(page()).await.unwrap().is_empty());
    assert_eq!(h.runs.reconcile(deadline, page()).await.unwrap(), 1);
    assert_eq!(h.runs.reconcile(deadline, page()).await.unwrap(), 0);
    h.assert_terminal(key(id, &after_runner), EventRunOutcome::Interrupted, false)
        .await;
    h.ingest(&after_runner, 0).await;

    let stale_pending = h.head().await;
    h.dispatch_head().await;
    h.assert_terminal(key(id, &later), EventRunOutcome::Succeeded, true)
        .await;
    // Restart after terminal finalization: both redelivery and a stale worker's
    // pending snapshot must leave the already-finalized execution alone.
    h.ingest(&later, 0).await;
    assert_eq!(
        h.dispatch()
            .dispatch(stale_pending, pending())
            .await
            .unwrap(),
        DispatchResult::NotStarted
    );
    assert_eq!(
        h.event_calls(),
        vec![key(id, &after_runner), key(id, &later)]
    );
    assert_eq!(h.actions.get_execution_records(&id).await.unwrap().len(), 1);
    assert_eq!(h.runner.outputs.lock().unwrap().len(), 4);
    assert_eq!(h.count().await, 3);
    assert!(h.dispatch().pending(page()).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn simulated_bot_document_and_channel_outputs_cannot_start_a_routine_loop(pool: PgPool) {
    let h = Harness::new(
        pool,
        FakeRunner {
            emit_bot_outputs: true,
            ..Default::default()
        },
    )
    .await;
    h.create(event_action()).await;
    let event = incoming("channel.message_posted", ACTOR);
    h.ingest(&event, 1).await;
    h.dispatch_head().await;
    let outputs = std::mem::take(&mut *h.runner.outputs.lock().unwrap());
    assert_eq!(outputs.len(), 2);
    for output in outputs {
        // Human ownership/legacy actor metadata must not override explicit bot
        // authorship. Deliver each output twice, as Kafka may do on recovery.
        for _ in 0..2 {
            assert_eq!(
                h.admission().ingest(&output).await.unwrap(),
                EventIngestionResult::Rejected(EventRejection::UnsafeAttribution)
            );
        }
    }
    assert_eq!(h.count().await, 1);
    assert_eq!(h.event_calls().len(), 1);
    assert!(h.dispatch().pending(page()).await.unwrap().is_empty());
}

const TEAM_INBOX: &str = "macro|team-inbox@macro.com";

/// A mailbox that is its own account, delegated to `USER` (multi-inbox) as
/// one of its inboxes; its other inbox is not.
async fn delegated_team_inbox(pool: &PgPool) -> (Uuid, Uuid) {
    let user_id = generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
        user_id,
        TEAM_INBOX,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        TEAM_INBOX,
        user_id,
    )
    .execute(pool)
    .await
    .unwrap();
    let (shared, private) = (generate_uuid_v7(), generate_uuid_v7());
    for (link, address) in [
        (shared, "team-inbox@macro.com"),
        (private, "team-inbox-private@macro.com"),
    ] {
        sqlx::query!(
            "INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
             VALUES ($1, $2, $2, $3, 'GMAIL')",
            link,
            TEAM_INBOX,
            address,
        )
        .execute(pool)
        .await
        .unwrap();
    }
    sqlx::query!(
        "INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id) VALUES ($1, $2, $3)",
        USER,
        TEAM_INBOX,
        shared,
    )
    .execute(pool)
    .await
    .unwrap();
    (shared, private)
}

fn received(owner: &str, link_id: Uuid) -> IncomingEvent {
    let id = generate_uuid_v7();
    IncomingEvent {
        event_id: generate_uuid_v7(),
        schema_version: 1,
        routine_id: None,
        payload: EventPayload::Email(
            serde_json::from_value(json!({
                "event_type":"email.message_received", "metadata": {
                    "link_id": link_id, "owner": owner, "message_id": id, "thread_id": id,
                    "provider_message_id": "message", "provider_thread_id": "thread",
                    "is_new_thread": true, "to_emails": [], "attachment_count": 0,
                    "is_spam_or_trash": false
                }
            }))
            .unwrap(),
        ),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn mail_into_an_inbox_delegated_to_the_owner_runs_their_email_routine(pool: PgPool) {
    let h = Harness::new(pool, FakeRunner::default()).await;
    let (shared, private) = delegated_team_inbox(&h.pool).await;
    let routine = h
        .create(json!({"name":"team inbox", "kind":"Agent",
            "trigger":{"type":"events", "filters":[{"events":["email.message_received"]}]},
            "task":{"model":"model", "prompt":"instructions", "user_prompt":"task"}, "enabled":true}))
        .await;

    // Mail into the team inbox the owner reads is theirs too.
    let mail = received(TEAM_INBOX, shared);
    h.ingest(&mail, 1).await;
    h.dispatch_head().await;
    h.assert_terminal(
        key(action_id(&routine), &mail),
        EventRunOutcome::Succeeded,
        true,
    )
    .await;
    // The team inbox account's other inbox isn't delegated, so its mail stays that account's.
    h.ingest(&received(TEAM_INBOX, private), 0).await;
    assert_eq!(h.count().await, 1);
    let calls = h.runner.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].1.as_ref().map(EventReference::event_id),
        Some(EventId::try_from(mail.event_id).unwrap())
    );
}

/// `USER`'s own inbox.
async fn own_inbox(pool: &PgPool) -> Uuid {
    let link = generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
         VALUES ($1, $2, $2, 'user@macro.com', 'GMAIL')",
        link,
        USER,
    )
    .execute(pool)
    .await
    .unwrap();
    link
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_email_routine_filtered_to_one_inbox_runs_only_for_mail_into_it(pool: PgPool) {
    let h = Harness::new(pool, FakeRunner::default()).await;
    let (shared, private) = delegated_team_inbox(&h.pool).await;
    let own = own_inbox(&h.pool).await;
    let routine = |inboxes: Vec<Uuid>| {
        json!({"name":"team inbox only", "kind":"Agent",
            "trigger":{"type":"events", "filters":[
                {"events":["email.message_received"], "inboxes": inboxes}]},
            "task":{"model":"model", "prompt":"instructions", "user_prompt":"task"}, "enabled":true})
    };

    // An inbox that isn't the owner's, nor shared with them, can't be picked.
    let (status, refused) = request(
        &h.app,
        "POST",
        "/scheduled-actions",
        routine(vec![shared, private]),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let routine = h.create(routine(vec![shared])).await;
    assert_eq!(routine["trigger"]["filters"][0]["inboxes"], json!([shared]));

    // Mail into the owner's own inbox doesn't start it; mail into the team inbox does.
    h.ingest(&received(USER, own), 0).await;
    let mail = received(TEAM_INBOX, shared);
    h.ingest(&mail, 1).await;
    h.dispatch_head().await;
    h.assert_terminal(
        key(action_id(&routine), &mail),
        EventRunOutcome::Succeeded,
        true,
    )
    .await;
    assert_eq!(h.count().await, 1);
    let calls = h.runner.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].1.as_ref().map(EventReference::event_id),
        Some(EventId::try_from(mail.event_id).unwrap())
    );
}

/// A routine holding U+0000, which PostgreSQL can't store, is refused with
/// where it is instead of failing in the store with a 500, and checking it
/// says the same before anything is saved.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_routine_holding_a_nul_is_refused_with_where_it_is(pool: PgPool) {
    let h = Harness::new(pool, FakeRunner::default()).await;
    let mut input = cron_action();
    input["task"]["user_prompt"] = json!("Strip [\u{0}-\u{1f}] from each message");
    let refusal = "the task, at `user_prompt` contains a NUL character (U+0000), which a routine \
                   can't store: remove it, or where code needs one, write it as the six \
                   characters \\u0000 in the code's text";

    let (status, body) = request_text(&h.app, "POST", "/scheduled-actions", input.clone()).await;
    assert_eq!((status, body.as_str()), (StatusCode::BAD_REQUEST, refusal));

    let (status, check) = request(
        &h.app,
        "POST",
        "/scheduled-actions/check",
        json!({ "routine": input }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{check}");
    assert_eq!(check["ok"], false);
    assert_eq!(check["problems"], json!([refusal]));

    // An update is refused the same way, and the saved routine stays as it was.
    let saved = h.create(cron_action()).await;
    let url = format!("/scheduled-actions/{}", action_id(&saved));
    let (status, body) = request_text(&h.app, "PUT", &url, input).await;
    assert_eq!((status, body.as_str()), (StatusCode::BAD_REQUEST, refusal));
    let (_, list) = request(&h.app, "GET", "/scheduled-actions", Value::Null).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["task"], saved["task"]);
    assert_eq!(
        list[0]["configuration_revision"],
        saved["configuration_revision"]
    );
}

fn watching(events: Value) -> Value {
    json!({"name":"tasks", "kind":"Agent", "trigger":{"type":"events", "filters":[{"events": events}]}, "task":{"model":"model", "prompt":"instructions", "user_prompt":"task"}, "enabled":true})
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_task_due_date_starts_only_the_routines_watching_it_once(pool: PgPool) {
    let h = Harness::new(pool, FakeRunner::default()).await;
    let due = action_id(&h.create(watching(json!(["task.due"]))).await);
    h.create(watching(json!(["task.starting"]))).await;
    h.create(watching(json!([
        "task.property_changed",
        "task.status_changed"
    ])))
    .await;
    let task_id = generate_uuid_v7();
    let firing = TaskDateFiring {
        task_id,
        kind: TaskDateKind::Due,
        minutes_before: 0,
        fire_at: Utc::now(),
        owner: model_owner::Owner::User(MacroUserIdStr::parse_from_str(USER).unwrap().into_owned()),
    };
    let routines = RoutineTaskDates::new(h.admission());

    routines.fired(&firing).await.unwrap();
    // The sweep hands a firing over again after a failure: no second run.
    routines.fired(&firing).await.unwrap();

    assert_eq!(h.count().await, 1);
    let head = h.head().await;
    assert_eq!(head.action_id, due);
    assert_eq!(head.event.event_name(), EventName::TaskDue);
    assert_eq!(head.event.entity_id(), Some(task_id));
    h.dispatch_head().await;
    h.assert_terminal(
        EventRunKey {
            action_id: due,
            event_id: EventId::try_from(firing.id()).unwrap(),
        },
        EventRunOutcome::Succeeded,
        true,
    )
    .await;
}

/// Someone with no relationship to the routine's owner.
const STRANGER: &str = "macro|stranger@elsewhere.test";

/// A document `owner` owns that anyone with its link can open.
async fn insert_linked_document(pool: &PgPool, owner: &str) -> Uuid {
    let document_id = generate_uuid_v7();
    let share_permission_id = generate_uuid_v7().to_string();
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner) VALUES ($1, 'Plan', $2)"#,
        document_id.to_string(),
        owner,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "SharePermission" (id, "linkShare", "linkShareAccessLevel")
           VALUES ($1, 'PUBLIC', 'view')"#,
        share_permission_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "DocumentPermission" ("documentId", "sharePermissionId") VALUES ($1, $2)"#,
        document_id.to_string(),
        share_permission_id,
    )
    .execute(pool)
    .await
    .unwrap();
    share_document(pool, document_id, owner, "owner").await;
    document_id
}

async fn share_document(pool: &PgPool, document_id: Uuid, user: &str, level: &str) {
    sqlx::query!(
        r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
           VALUES ($1, 'document', $2, 'user', $3::text::"AccessLevel")"#,
        document_id,
        user,
        level,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn share_document_with_team(pool: &PgPool, document_id: Uuid, team: Uuid) {
    sqlx::query!(
        r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
           VALUES ($1, 'document', $2, 'team', 'view')"#,
        document_id,
        team.to_string(),
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn unshare_document(pool: &PgPool, document_id: Uuid, user: &str) {
    sqlx::query!(
        "DELETE FROM entity_access WHERE entity_id = $1 AND entity_type = 'document' AND source_id = $2",
        document_id,
        user,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// A public channel `owner` made, which anyone in the organization may join.
async fn insert_public_channel(pool: &PgPool, owner: &str) -> Uuid {
    let channel_id = generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO comms_channels (id, name, channel_type, owner_id) VALUES ($1, 'General', 'public', $2)",
        channel_id,
        owner,
    )
    .execute(pool)
    .await
    .unwrap();
    channel_id
}

async fn join_channel(pool: &PgPool, channel_id: Uuid, user: &str) {
    sqlx::query!(
        "INSERT INTO comms_channel_participants (channel_id, role, user_id) VALUES ($1, 'member', $2)",
        channel_id,
        user,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn leave_channel(pool: &PgPool, channel_id: Uuid, user: &str) {
    sqlx::query!(
        "UPDATE comms_channel_participants SET left_at = now() WHERE channel_id = $1 AND user_id = $2",
        channel_id,
        user,
    )
    .execute(pool)
    .await
    .unwrap();
}

const ACCESS_DENIED: EventRunOutcome = EventRunOutcome::Cancelled {
    reason: CancellationReason::AccessDenied,
};

/// Event routines require relationship access, never anyone-with-the-link
/// access: a routine gets events about documents and tasks its owner owns or
/// was shared, directly or through a team, not about ones they could open
/// only through a public link, and a run whose owner is left with only the
/// link when it starts is cancelled.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn document_events_need_the_owners_relationship_not_a_public_link(pool: PgPool) {
    let h = Harness::new(pool, FakeRunner::default()).await;
    insert_user(&h.pool, STRANGER).await;
    let routine = action_id(
        &h.create(watching(json!([
            "document.created",
            "document.updated",
            "task.created",
            "task.due"
        ])))
        .await,
    );
    let linked = insert_linked_document(&h.pool, STRANGER).await;
    let linked_task = insert_linked_document(&h.pool, STRANGER).await;

    h.ingest_checked(&about("document.created", linked, STRANGER), 0)
        .await;
    h.ingest_checked(&about("document.updated", linked, STRANGER), 0)
        .await;
    h.ingest_checked(&about("task.created", linked_task, STRANGER), 0)
        .await;
    RoutineTaskDates::new(h.admission_with(h.owner_access()))
        .fired(&TaskDateFiring {
            task_id: linked_task,
            kind: TaskDateKind::Due,
            minutes_before: 0,
            fire_at: Utc::now(),
            owner: model_owner::Owner::User(
                MacroUserIdStr::parse_from_str(STRANGER)
                    .unwrap()
                    .into_owned(),
            ),
        })
        .await
        .unwrap();
    assert_eq!(h.count().await, 0);

    // The owner's own document reaches the routine, link or not.
    let own = insert_linked_document(&h.pool, USER).await;
    let mine = about("document.updated", own, USER);
    h.ingest_checked(&mine, 1).await;
    assert_eq!(
        h.dispatch_checked().await,
        DispatchResult::Finished(FinalizationResult::Finalized)
    );
    h.assert_terminal(key(routine, &mine), EventRunOutcome::Succeeded, true)
        .await;

    // So does one shared with their team.
    let team_shared = insert_linked_document(&h.pool, STRANGER).await;
    share_document_with_team(&h.pool, team_shared, USER_TEAM).await;
    let ours = about("document.updated", team_shared, STRANGER);
    h.ingest_checked(&ours, 1).await;
    assert_eq!(
        h.dispatch_checked().await,
        DispatchResult::Finished(FinalizationResult::Finalized)
    );
    h.assert_terminal(key(routine, &ours), EventRunOutcome::Succeeded, true)
        .await;

    // And one shared with them, until the share is gone.
    share_document(&h.pool, linked, USER, "view").await;
    let shared = about("document.updated", linked, STRANGER);
    h.ingest_checked(&shared, 1).await;
    unshare_document(&h.pool, linked, USER).await;
    assert_eq!(
        h.dispatch_checked().await,
        DispatchResult::Cancelled(CancellationReason::AccessDenied)
    );
    h.assert_terminal(key(routine, &shared), ACCESS_DENIED, false)
        .await;
    assert_eq!(
        h.event_calls(),
        vec![key(routine, &mine), key(routine, &ours)]
    );
}

/// Event routines require relationship access, never a public channel's open
/// membership: a routine gets posts in a channel its owner takes part in, not
/// in a public channel they never joined, and a run whose owner has left by
/// the time it starts is cancelled.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn channel_events_need_the_owners_participation_not_an_open_channel(pool: PgPool) {
    let h = Harness::new(pool, FakeRunner::default()).await;
    insert_user(&h.pool, STRANGER).await;
    let routine = action_id(&h.create(watching(json!(["channel.message_posted"]))).await);
    let channel = insert_public_channel(&h.pool, STRANGER).await;

    h.ingest_checked(&about("channel.message_posted", channel, STRANGER), 0)
        .await;
    assert_eq!(h.count().await, 0);

    join_channel(&h.pool, channel, USER).await;
    let joined = about("channel.message_posted", channel, STRANGER);
    h.ingest_checked(&joined, 1).await;
    assert_eq!(
        h.dispatch_checked().await,
        DispatchResult::Finished(FinalizationResult::Finalized)
    );
    h.assert_terminal(key(routine, &joined), EventRunOutcome::Succeeded, true)
        .await;

    let left = about("channel.message_posted", channel, STRANGER);
    h.ingest_checked(&left, 1).await;
    leave_channel(&h.pool, channel, USER).await;
    assert_eq!(
        h.dispatch_checked().await,
        DispatchResult::Cancelled(CancellationReason::AccessDenied)
    );
    h.assert_terminal(key(routine, &left), ACCESS_DENIED, false)
        .await;
    assert_eq!(h.event_calls(), vec![key(routine, &joined)]);
}
