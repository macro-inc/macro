//! Moving agents from Assignees to the Agent field (migration
//! `20261206064645_move_agents_from_assignees_to_agent`) starts no agent;
//! clearing a task's Agent stops its agent, or keeps it from starting.
//!
//! How the test stands where production stands: `sqlx::test` applies every
//! migration to an empty database, this one included, where it moves
//! nothing. The test then seeds what production held before it (tasks,
//! projects and a document with agents in Assignees) and runs the
//! migration's own SQL file again, unchanged (it can run twice: its log table
//! is `CREATE TABLE IF NOT EXISTS`).
//!
//! The trigger is live throughout: this worker's own record path
//! ([`process_trigger`]), composed as [`run`](super::run) composes it, on the
//! test database. Only the outside world is replaced: Kafka by a recorder
//! whose records are decoded and handed to the worker the way its consumer
//! does it (`MessageWrapper::decode_payload`, then `into_trigger`), the agent
//! harness by a recorder of stop requests, and the HTTP services by clients
//! pointed at a closed port, so any call to them fails the test. Every
//! property write publishes on the same recorder, the way the services do.
//!
//! After the migration, and again after an ordinary Status change made
//! through the real properties service, the worker drains everything
//! published, and the test checks that nothing reacted: no event at all from
//! the migration, no agent session, no discussion post, no notification, no
//! stop. A control write of a task's Agent shows the same path does see an
//! agent being set.
//!
//! A second test runs the migration the way it can meet production: with
//! writes landing between its lock-free scan and its locks, run again after
//! the previous release's pods added more agents, and rolled back after
//! people edited what it wrote.

use std::sync::{Arc, Mutex};

use agent_session::domain::tool_actions::{
    SessionAction, SessionActionError, SessionActionResult, SessionActions,
};
use agent_trigger::domain::sources::{DecodedTrigger, MessageTriggerEvents, TriggerEvents};
use entity_access::domain::models::{EntityAccessReceipt, EntityType as AccessEntityType};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_event_broker::{
    EventBrokerError, EventPublisher, MacroEventBrokerService, MacroEventCollection as _,
    MessageParts, MessageWrapper, Spawner, Topic,
};
use macro_user_id::cowlike::CowLike as _;
use macro_user_id::user_id::MacroUserIdStr;
use models_properties::api::requests::SetPropertyValue;
use models_properties::{EntityReference, EntityType};
use properties::domain::model::TaskAssignedNotification;
use serde_json::{Value, json};
use sqlx::{Pool, Postgres};
use system_properties::{StatusOption, SystemPropertyKey};
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use super::*;

const MIGRATION: &str = include_str!(
    "../../../crates/macro_db_client/migrations/20261206064645_move_agents_from_assignees_to_agent.up.sql"
);
const ROLLBACK: &str = include_str!(
    "../../../crates/macro_db_client/migrations/20261206064645_move_agents_from_assignees_to_agent.down.sql"
);
/// Where the migration stops scanning and starts locking what it found.
const LOCK_STEP: &str = "-- Those rows, locked";

const PERSON: &str = "macro|person@agent-field.test";
/// A hosted agent teammate: a person-like `macro|` user, never moved.
const TEAMMATE: &str = "macro|teammate@agent-field.invalid";
const AGENT_A: &str = "bot|0000000a-0000-4000-8000-00000000000a";
const AGENT_B: &str = "bot|0000000b-0000-4000-8000-00000000000b";
const AGENT_C: &str = "bot|0000000c-0000-4000-8000-00000000000c";

/// Agents A then B in Assignees; B's session on it (linked to the task) is
/// older than A's (rooted in its discussion): it keeps A.
const TASK_RECENT_SESSION: &str = "00000000-0000-4000-8000-0000000000a1";
/// Agents A then B, no sessions: it keeps B, added last.
const TASK_LAST_ADDED: &str = "00000000-0000-4000-8000-0000000000a2";
const TASK_ONE_AGENT: &str = "00000000-0000-4000-8000-0000000000a3";
const TASK_ONLY_AGENT: &str = "00000000-0000-4000-8000-0000000000a4";
/// Already has agent C in its Agent: keeps it.
const TASK_HAS_AGENT: &str = "00000000-0000-4000-8000-0000000000a5";
const TASK_PEOPLE: &str = "00000000-0000-4000-8000-0000000000a6";
/// No assignees: the control task whose Agent the test sets.
const TASK_CONTROL: &str = "00000000-0000-4000-8000-0000000000a7";
const PROJECT_TWO_AGENTS: &str = "00000000-0000-4000-8000-0000000000b1";
const PROJECT_ONLY_AGENT: &str = "00000000-0000-4000-8000-0000000000b2";
const DOCUMENT: &str = "00000000-0000-4000-8000-0000000000c1";

const SEED: &str = r#"
INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
    ('c1111111-1111-4111-8111-111111111111', 'person@agent-field.test', 'person@agent-field.test', 'cus_person');
INSERT INTO "User" (id, email, name, "stripeCustomerId", macro_user_id) VALUES
    ('macro|person@agent-field.test', 'person@agent-field.test', 'Person', 'cus_person', 'c1111111-1111-4111-8111-111111111111');
INSERT INTO bots (id, kind, owner_user_id, name, handle, has_agent) VALUES
    ('0000000a-0000-4000-8000-00000000000a', 'owned', 'macro|person@agent-field.test', 'Agent A', 'agent-a', true),
    ('0000000b-0000-4000-8000-00000000000b', 'owned', 'macro|person@agent-field.test', 'Agent B', 'agent-b', true),
    ('0000000c-0000-4000-8000-00000000000c', 'owned', 'macro|person@agent-field.test', 'Agent C', 'agent-c', true);
INSERT INTO "Document" (id, name, owner) VALUES
    ('00000000-0000-4000-8000-0000000000a1', 'Recent session', 'macro|person@agent-field.test'),
    ('00000000-0000-4000-8000-0000000000a2', 'Last added', 'macro|person@agent-field.test'),
    ('00000000-0000-4000-8000-0000000000a3', 'One agent', 'macro|person@agent-field.test'),
    ('00000000-0000-4000-8000-0000000000a4', 'Only an agent', 'macro|person@agent-field.test'),
    ('00000000-0000-4000-8000-0000000000a5', 'Has an agent', 'macro|person@agent-field.test'),
    ('00000000-0000-4000-8000-0000000000a6', 'People', 'macro|person@agent-field.test'),
    ('00000000-0000-4000-8000-0000000000a7', 'Control', 'macro|person@agent-field.test'),
    ('00000000-0000-4000-8000-0000000000c1', 'Plain document', 'macro|person@agent-field.test');
INSERT INTO document_sub_type (document_id, sub_type)
SELECT id, 'task' FROM "Document" WHERE id LIKE '00000000-0000-4000-8000-0000000000a%';

INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values) VALUES
    ('00000000-0000-7000-8000-000000000001', '00000000-0000-4000-8000-0000000000a1', 'TASK', '00000001-0000-0000-0000-000000000001',
     '{"type": "EntityReference", "value": [
        {"entity_id": "macro|person@agent-field.test", "entity_type": "USER"},
        {"entity_id": "bot|0000000a-0000-4000-8000-00000000000a", "entity_type": "USER"},
        {"entity_id": "macro|teammate@agent-field.invalid", "entity_type": "USER"},
        {"entity_id": "bot|0000000b-0000-4000-8000-00000000000b", "entity_type": "USER"}]}'),
    ('00000000-0000-7000-8000-000000000002', '00000000-0000-4000-8000-0000000000a2', 'TASK', '00000001-0000-0000-0000-000000000001',
     '{"type": "EntityReference", "value": [
        {"entity_id": "bot|0000000a-0000-4000-8000-00000000000a", "entity_type": "USER"},
        {"entity_id": "macro|person@agent-field.test", "entity_type": "USER"},
        {"entity_id": "bot|0000000b-0000-4000-8000-00000000000b", "entity_type": "USER"}]}'),
    ('00000000-0000-7000-8000-000000000003', '00000000-0000-4000-8000-0000000000a3', 'TASK', '00000001-0000-0000-0000-000000000001',
     '{"type": "EntityReference", "value": [
        {"entity_id": "macro|person@agent-field.test", "entity_type": "USER"},
        {"entity_id": "bot|0000000a-0000-4000-8000-00000000000a", "entity_type": "USER"}]}'),
    ('00000000-0000-7000-8000-000000000004', '00000000-0000-4000-8000-0000000000a4', 'TASK', '00000001-0000-0000-0000-000000000001',
     '{"type": "EntityReference", "value": [
        {"entity_id": "bot|0000000a-0000-4000-8000-00000000000a", "entity_type": "USER"}]}'),
    ('00000000-0000-7000-8000-000000000005', '00000000-0000-4000-8000-0000000000a5', 'TASK', '00000001-0000-0000-0000-000000000001',
     '{"type": "EntityReference", "value": [
        {"entity_id": "bot|0000000a-0000-4000-8000-00000000000a", "entity_type": "USER"},
        {"entity_id": "macro|person@agent-field.test", "entity_type": "USER"}]}'),
    ('00000000-0000-7000-8000-000000000006', '00000000-0000-4000-8000-0000000000a5', 'TASK', '00000001-0000-0000-0000-000000000017',
     '{"type": "EntityReference", "value": [
        {"entity_id": "bot|0000000c-0000-4000-8000-00000000000c", "entity_type": "USER"}]}'),
    ('00000000-0000-7000-8000-000000000007', '00000000-0000-4000-8000-0000000000a6', 'TASK', '00000001-0000-0000-0000-000000000001',
     '{"type": "EntityReference", "value": [
        {"entity_id": "macro|person@agent-field.test", "entity_type": "USER"},
        {"entity_id": "macro|teammate@agent-field.invalid", "entity_type": "USER"}]}'),
    ('00000000-0000-7000-8000-000000000008', '00000000-0000-4000-8000-0000000000b1', 'INITIATIVE', '00000001-0000-0000-0000-000000000001',
     '{"type": "EntityReference", "value": [
        {"entity_id": "bot|0000000a-0000-4000-8000-00000000000a", "entity_type": "USER"},
        {"entity_id": "macro|teammate@agent-field.invalid", "entity_type": "USER"},
        {"entity_id": "bot|0000000b-0000-4000-8000-00000000000b", "entity_type": "USER"}]}'),
    ('00000000-0000-7000-8000-000000000009', '00000000-0000-4000-8000-0000000000b2', 'INITIATIVE', '00000001-0000-0000-0000-000000000001',
     '{"type": "EntityReference", "value": [
        {"entity_id": "bot|0000000a-0000-4000-8000-00000000000a", "entity_type": "USER"}]}'),
    ('00000000-0000-7000-8000-00000000000a', '00000000-0000-4000-8000-0000000000c1', 'DOCUMENT', '00000001-0000-0000-0000-000000000001',
     '{"type": "EntityReference", "value": [
        {"entity_id": "macro|person@agent-field.test", "entity_type": "USER"},
        {"entity_id": "bot|0000000a-0000-4000-8000-00000000000a", "entity_type": "USER"}]}');
UPDATE entity_properties SET updated_at = '2026-11-01T00:00:00Z';

-- B worked on the first task first, through a session linked to it; A later,
-- in a session rooted in the task's discussion, as an assignment roots one.
INSERT INTO comms_messages (id, sender_id, content, parent_entity_type, parent_entity_id) VALUES
    ('00000000-0000-7000-8000-0000000000d1', 'macro|person@agent-field.test', 'Working on this task…',
     'document', '00000000-0000-4000-8000-0000000000a1');
INSERT INTO agent_session (id, owner_id, bot_id, model, harness, workspace, for_warming, task_id, thread_id, created_at, turn_state) VALUES
    ('00000000-0000-7000-8000-0000000000e1', 'macro|person@agent-field.test', '0000000b-0000-4000-8000-00000000000b',
     'model', 'harness', 'workspace', false, '00000000-0000-4000-8000-0000000000a1', NULL, '2026-12-01T00:00:00Z', 'idle'),
    ('00000000-0000-7000-8000-0000000000e2', 'macro|person@agent-field.test', '0000000a-0000-4000-8000-00000000000a',
     'model', 'harness', 'workspace', false, NULL, '00000000-0000-7000-8000-0000000000d1', '2026-12-03T00:00:00Z', 'running');
"#;

/// One record handed to the broker.
#[derive(Debug, Clone)]
struct Record {
    topic: &'static str,
    key: String,
    payload: Vec<u8>,
}

impl MessageParts for Record {
    fn key(&self) -> Option<&str> {
        Some(&self.key)
    }

    fn payload(&self) -> Option<&[u8]> {
        Some(&self.payload)
    }

    fn topic(&self) -> &str {
        self.topic
    }
}

/// Kafka's stand-in: keeps every published record, in order.
#[derive(Debug, Clone, Default)]
struct RecordingPublisher(Arc<Mutex<Vec<Record>>>);

impl RecordingPublisher {
    fn records(&self) -> Vec<Record> {
        self.0.lock().expect("records lock").clone()
    }
}

impl EventPublisher for RecordingPublisher {
    async fn publish<T: Topic>(
        &self,
        key: &str,
        _event_type: Option<&str>,
        payload: &[u8],
    ) -> Result<(), EventBrokerError> {
        self.0.lock().expect("records lock").push(Record {
            topic: T::TOPIC_STR,
            key: key.to_owned(),
            payload: payload.to_vec(),
        });
        Ok(())
    }
}

/// Runs publishes on a tracker, so the test can wait until every one landed.
#[derive(Debug, Clone, Default)]
struct TrackedSpawner(TaskTracker);

impl Spawner for TrackedSpawner {
    fn spawn<F>(&self, future: F) -> tokio::task::JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.0.spawn(future)
    }
}

type Broker = MacroEventBrokerService<RecordingPublisher, TrackedSpawner>;

/// The agent harness's stand-in: records every stop asked of it.
#[derive(Debug, Default)]
struct RecordingHarness(Mutex<Vec<(String, Uuid, SessionAction)>>);

impl SessionActions for RecordingHarness {
    fn execute(
        &self,
        user: MacroUserIdStr<'static>,
        session_id: Uuid,
        action: SessionAction,
    ) -> std::pin::Pin<
        Box<dyn Future<Output = Result<SessionActionResult, SessionActionError>> + Send + '_>,
    > {
        self.0
            .lock()
            .expect("harness lock")
            .push((user.to_string(), session_id, action));
        Box::pin(std::future::ready(Err(SessionActionError::Rejected)))
    }
}

/// Task-assignment notifications the properties service sends.
#[derive(Debug, Clone, Default)]
struct RecordingNotifications(Arc<Mutex<usize>>);

impl properties::NotificationService for RecordingNotifications {
    type Err = anyhow::Error;

    async fn send_task_assigned<'a>(
        &self,
        _: TaskAssignedNotification<'a>,
    ) -> Result<(), Self::Err> {
        *self.0.lock().expect("notifications lock") += 1;
        Ok(())
    }
}

/// Nothing listens here: a client pointed at it fails on its first call.
const CLOSED: &str = "http://127.0.0.1:9";

/// The worker, composed as `run` composes it, with the outside replaced, and
/// a consumer that feeds it what the broker recorded.
struct Worker {
    pool: Pool<Postgres>,
    recorded: RecordingPublisher,
    spawner: TrackedSpawner,
    harness: Arc<RecordingHarness>,
    /// Records already handed to the worker.
    consumed: usize,
    /// Where the document service and the Markdown renderer answer:
    /// [`CLOSED`] unless a test stands them up.
    documents_url: String,
    lexical_url: String,
}

impl Worker {
    fn new(pool: Pool<Postgres>) -> Self {
        Self {
            pool,
            recorded: RecordingPublisher::default(),
            spawner: TrackedSpawner::default(),
            harness: Arc::new(RecordingHarness::default()),
            consumed: 0,
            documents_url: CLOSED.to_owned(),
            lexical_url: CLOSED.to_owned(),
        }
    }

    /// The broker every service in the test publishes through.
    fn broker(&self) -> Broker {
        MacroEventBrokerService::new(self.recorded.clone(), self.spawner.clone())
    }

    /// Wait for every publish in flight to land.
    async fn settle(&self) {
        self.spawner.0.close();
        self.spawner.0.wait().await;
        self.spawner.0.reopen();
    }

    /// Hand every record on the trigger's topics to the worker, including
    /// any its own processing publishes, until none is left. Returns what the
    /// records decoded to.
    async fn drain(&mut self) -> anyhow::Result<Vec<DecodedTrigger>> {
        let pool = self.pool.clone();
        let publisher = self.broker();
        let lexical = LexicalClient::new("test".to_owned(), self.lexical_url.clone());
        let documents =
            DocumentStorageServiceClient::new("test".to_owned(), self.documents_url.clone());
        let pricing = ai_billing::AiPricing::new(
            ai_billing::PlanAllowances {
                free: ai_billing::IncludedAllowanceCents::new(0)?,
                premium: ai_billing::IncludedAllowanceCents::new(0)?,
                business: ai_billing::IncludedAllowanceCents::new(0)?,
                max: ai_billing::IncludedAllowanceCents::new(0)?,
            },
            ai_billing::OverageMarkupPercent::new(0)?,
        );
        let admission = ai_billing::composition::pg_admission_service(
            pool.clone(),
            ai_usage::AiUsageEnforcement::Disabled,
            pricing,
        );
        let task_context = ProjectTaskAssignmentContext::new(
            DssTaskAssignmentContext::new(
                documents.clone(),
                lexical.clone(),
                PropertiesServiceImpl::new(
                    PropertiesPgRepo::new(pool.clone()),
                    Some(PermissionServiceImpl::new(
                        pool.clone(),
                        Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
                            pool.clone(),
                        ))),
                    )),
                    None::<SilentAssignmentNotifications>,
                ),
            ),
            SystemPropertiesServiceImpl::new(PgSystemPropertiesRepository::new(pool.clone())),
            EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone())),
            initiative::domain::lookup::InitiativeLookup::new(
                initiative::outbound::PgInitiativeRepo::new(pool.clone()),
            ),
        );
        let message_reader = Arc::new(messages::domain::service::MessageService::new(
            PgMessageRepository::new(pool.clone())
                .with_initiatives(initiative::domain::lookup::InitiativeLookup::new(
                    initiative::outbound::PgInitiativeRepo::new(pool.clone()),
                ))
                .with_crm(crm::outbound::lookup::PgCrmParentReader::new(pool.clone())),
            messages::domain::ports::NoMessageEventPublisher,
        ));
        let discussions = MessageDiscussionReader::new(
            message_reader.clone(),
            PgPeopleDirectory::new(pool.clone(), PgBotsRepo::new(pool.clone())),
            ParentNameReader::new(
                PgChannelsRepo::new(pool.clone()),
                documents,
                initiative::domain::lookup::InitiativeLookup::new(
                    initiative::outbound::PgInitiativeRepo::new(pool.clone()),
                ),
                crm::outbound::lookup::PgCrmParentReader::new(pool.clone()),
                call::outbound::pg_call_repo::PgCallRepo::new(pool.clone()),
            ),
            lexical.clone(),
        );
        let trigger: Trigger = AgentTriggerService::new(
            PgAgentSessionRepo::new(
                pool.clone(),
                OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(pool.clone()))),
            ),
            BotRepoAgentLookup::new(PgBotsRepo::new(pool.clone())),
            BotRepoAgentLookup::new(PgBotsRepo::new(pool.clone())),
            BotRepoAgentLookup::new(PgBotsRepo::new(pool.clone())),
            LexicalExplicitReplyExtractor::new(lexical),
            None,
            MessageThreadHistory::new(
                message_reader,
                EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone())),
                PgPeopleDirectory::new(pool.clone(), PgBotsRepo::new(pool.clone())),
            ),
        )
        .with_admission(admission);
        let project_assignments = ProjectAssignmentService::new(
            PropertiesServiceImpl::new(
                PropertiesPgRepo::new(pool.clone()),
                Some(PermissionServiceImpl::new(
                    pool.clone(),
                    Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
                        pool.clone(),
                    ))),
                )),
                None::<SilentAssignmentNotifications>,
            )
            .with_agent_eligibility(Arc::new(
                bots::outbound::agent_eligibility::BotRepoAgentEligibility::new(PgBotsRepo::new(
                    pool.clone(),
                )),
            ))
            .with_event_broker(publisher.clone()),
            SystemPropertiesServiceImpl::new(PgSystemPropertiesRepository::new(pool.clone())),
            EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone())),
        );
        let discussion_delivery = messages::domain::delivery::DiscussionDelivery::new(
            messages::outbound::pg_discussion_context::PgDiscussionContext(pool.clone()),
            messages::outbound::entity_access_audience::EntityAccessMessageAudience(
                EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone())),
            ),
            messages::outbound::connection_gateway::ConnectionGatewayMessages(Arc::new(
                ConnectionGatewayClient::new("test".to_owned(), CLOSED.to_owned()),
            )),
            SilentAssignmentNotifications,
        );
        let readers = ContextReaders {
            channel_types: ChannelRepoTypeLookup::new(PgChannelsRepo::new(pool.clone())),
            discussions,
            people: PgPeopleDirectory::new(pool.clone(), PgBotsRepo::new(pool.clone())),
            fanout: FanoutGuard::new(
                Arc::new(agent_correlation::outbound::PgCorrelationRepository(
                    pool.clone(),
                )),
                PgAgentSessionRepo::new(
                    pool.clone(),
                    OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(pool.clone()))),
                ),
                MAX_FANOUT_DEPTH,
            ),
            stops: ReplacedAgentStopper::new(
                PgAgentSessionRepo::new(
                    pool.clone(),
                    OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(pool.clone()))),
                ),
                self.harness.clone(),
            ),
        };
        let messages = messages::domain::service::MessageService::new(
            PgMessageRepository::new(pool),
            messages::domain::effects::MessageEffects::new(
                messages::outbound::broker::BrokerMessagePublisher::new(publisher.clone()),
                messages::domain::ports::NoMessageEventPublisher,
                discussion_delivery,
            ),
        );

        let mut decoded = Vec::new();
        loop {
            self.settle().await;
            let records = self.recorded.records();
            let Some(record) = records.get(self.consumed).cloned() else {
                return Ok(decoded);
            };
            self.consumed += 1;
            // The consumer subscribes to these topics only.
            if !MessageTriggerEvents::topics().contains(&record.topic) {
                continue;
            }
            let trigger_record = MessageWrapper::<Record, MessageTriggerEvents>::new(record)
                .decode_payload()?
                .into_trigger();
            process_trigger(
                &trigger_record,
                &trigger,
                &publisher,
                &readers,
                &messages,
                &task_context,
                &project_assignments,
            )
            .await?;
            decoded.push(trigger_record);
        }
    }
}

/// The properties service as the document service composes it, publishing
/// through the test's broker.
fn properties_service(
    worker: &Worker,
    notifications: RecordingNotifications,
) -> impl PropertiesService {
    let pool = worker.pool.clone();
    PropertiesServiceImpl::new(
        PropertiesPgRepo::new(pool.clone()),
        Some(PermissionServiceImpl::new(
            pool.clone(),
            Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
                pool.clone(),
            ))),
        )),
        Some(notifications),
    )
    .with_agent_eligibility(Arc::new(
        bots::outbound::agent_eligibility::BotRepoAgentEligibility::new(PgBotsRepo::new(pool)),
    ))
    .with_event_broker(worker.broker())
}

fn person() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(PERSON)
        .expect("a person id")
        .into_owned()
}

fn edit_task(task_id: &str) -> properties::EditReceipt {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        person(),
        task_id,
        AccessEntityType::Document,
    )
}

/// What reacted to the data: sessions, discussion posts, notifications.
#[derive(Debug, PartialEq, Eq)]
struct Reactions {
    sessions: i64,
    session_sources: i64,
    messages: i64,
    notifications: i64,
    user_notifications: i64,
}

async fn reactions(pool: &Pool<Postgres>) -> anyhow::Result<Reactions> {
    let row = sqlx::query!(
        r#"
        SELECT
            (SELECT count(*) FROM agent_session) AS "sessions!",
            (SELECT count(*) FROM agent_session_source) AS "session_sources!",
            (SELECT count(*) FROM comms_messages) AS "messages!",
            (SELECT count(*) FROM notification) AS "notifications!",
            (SELECT count(*) FROM user_notification) AS "user_notifications!"
        "#
    )
    .fetch_one(pool)
    .await?;
    Ok(Reactions {
        sessions: row.sessions,
        session_sources: row.session_sources,
        messages: row.messages,
        notifications: row.notifications,
        user_notifications: row.user_notifications,
    })
}

/// The stored value of one property on one entity.
async fn stored(
    pool: &Pool<Postgres>,
    entity_id: &str,
    entity_type: &str,
    property: Uuid,
) -> anyhow::Result<Option<Value>> {
    Ok(sqlx::query_scalar!(
        r#"
        SELECT values AS "values: Value"
        FROM entity_properties
        WHERE entity_id = $1 AND entity_type::text = $2 AND property_definition_id = $3
        "#,
        entity_id,
        entity_type,
        property,
    )
    .fetch_optional(pool)
    .await?
    .flatten())
}

fn users(ids: &[&str]) -> Value {
    json!({
        "type": "EntityReference",
        "value": ids
            .iter()
            .map(|id| json!({ "entity_id": id, "entity_type": "USER" }))
            .collect::<Vec<_>>(),
    })
}

async fn assignees(pool: &Pool<Postgres>, entity_id: &str, kind: &str) -> anyhow::Result<Value> {
    Ok(
        stored(pool, entity_id, kind, SystemPropertyKey::ASSIGNEES_UUID)
            .await?
            .unwrap_or(Value::Null),
    )
}

async fn agent(pool: &Pool<Postgres>, entity_id: &str, kind: &str) -> anyhow::Result<Value> {
    Ok(stored(pool, entity_id, kind, SystemPropertyKey::AGENT_UUID)
        .await?
        .unwrap_or(Value::Null))
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn moving_agents_to_the_agent_field_starts_nothing(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    sqlx::raw_sql(SEED).execute(&pool).await?;
    let mut worker = Worker::new(pool.clone());
    let notifications = RecordingNotifications::default();
    let before = reactions(&pool).await?;
    assert_eq!(
        before,
        Reactions {
            sessions: 2,
            session_sources: 0,
            messages: 1,
            notifications: 0,
            user_notifications: 0,
        }
    );

    // The migration, with the worker live.
    sqlx::raw_sql(MIGRATION).execute(&pool).await?;
    let decoded = worker.drain().await?;

    assert!(
        worker.recorded.records().is_empty(),
        "the migration published events"
    );
    assert!(decoded.is_empty());
    assert_eq!(reactions(&pool).await?, before);
    assert!(worker.harness.0.lock().expect("harness lock").is_empty());

    // Each agent landed where it should.
    let expected = [
        (
            TASK_RECENT_SESSION,
            "TASK",
            users(&[PERSON, TEAMMATE]),
            users(&[AGENT_A]),
        ),
        (TASK_LAST_ADDED, "TASK", users(&[PERSON]), users(&[AGENT_B])),
        (TASK_ONE_AGENT, "TASK", users(&[PERSON]), users(&[AGENT_A])),
        (TASK_ONLY_AGENT, "TASK", Value::Null, users(&[AGENT_A])),
        (TASK_HAS_AGENT, "TASK", users(&[PERSON]), users(&[AGENT_C])),
        (TASK_PEOPLE, "TASK", users(&[PERSON, TEAMMATE]), Value::Null),
        (
            PROJECT_TWO_AGENTS,
            "INITIATIVE",
            users(&[TEAMMATE]),
            users(&[AGENT_B]),
        ),
        (
            PROJECT_ONLY_AGENT,
            "INITIATIVE",
            Value::Null,
            users(&[AGENT_A]),
        ),
        (DOCUMENT, "DOCUMENT", users(&[PERSON]), users(&[AGENT_A])),
    ];
    for (entity_id, kind, expected_assignees, expected_agent) in expected {
        assert_eq!(
            assignees(&pool, entity_id, kind).await?,
            expected_assignees,
            "Assignees of {entity_id}"
        );
        assert_eq!(
            agent(&pool, entity_id, kind).await?,
            expected_agent,
            "Agent of {entity_id}"
        );
    }
    // An entity with only agents keeps its Assignees row, cleared as the
    // app clears it.
    let cleared = sqlx::query_scalar!(
        r#"SELECT values = 'null'::jsonb AS "cleared!" FROM entity_properties
           WHERE entity_id = $1 AND property_definition_id = $2"#,
        TASK_ONLY_AGENT,
        SystemPropertyKey::ASSIGNEES_UUID,
    )
    .fetch_one(&pool)
    .await?;
    assert!(cleared);
    // People and teammates alone: not touched at all.
    let untouched = sqlx::query_scalar!(
        r#"SELECT updated_at = '2026-11-01T00:00:00Z' AS "untouched!" FROM entity_properties
           WHERE entity_id = $1 AND property_definition_id = $2"#,
        TASK_PEOPLE,
        SystemPropertyKey::ASSIGNEES_UUID,
    )
    .fetch_one(&pool)
    .await?;
    assert!(untouched);

    let log = sqlx::query!(
        r#"
        SELECT entity_id, entity_type::text AS "entity_type!", kept_agent_id,
               dropped_agent_ids, wrote_agent
        FROM agent_field_migration_log
        ORDER BY entity_id
        "#
    )
    .fetch_all(&pool)
    .await?
    .into_iter()
    .map(|row| {
        (
            row.entity_id,
            row.entity_type,
            row.kept_agent_id,
            row.dropped_agent_ids,
            row.wrote_agent,
        )
    })
    .collect::<Vec<_>>();
    let entry = |id: &str, kind: &str, kept: &str, dropped: &[&str], wrote: bool| {
        (
            id.to_owned(),
            kind.to_owned(),
            kept.to_owned(),
            dropped
                .iter()
                .map(|id| (*id).to_owned())
                .collect::<Vec<_>>(),
            wrote,
        )
    };
    assert_eq!(
        log,
        [
            entry(TASK_RECENT_SESSION, "TASK", AGENT_A, &[AGENT_B], true),
            entry(TASK_LAST_ADDED, "TASK", AGENT_B, &[AGENT_A], true),
            entry(TASK_ONE_AGENT, "TASK", AGENT_A, &[], true),
            entry(TASK_ONLY_AGENT, "TASK", AGENT_A, &[], true),
            entry(TASK_HAS_AGENT, "TASK", AGENT_C, &[AGENT_A], false),
            entry(PROJECT_TWO_AGENTS, "INITIATIVE", AGENT_B, &[AGENT_A], true),
            entry(PROJECT_ONLY_AGENT, "INITIATIVE", AGENT_A, &[], true),
            entry(DOCUMENT, "DOCUMENT", AGENT_A, &[], true),
        ]
    );

    // A plain document's moved Agent reads like any of its values.
    let document = EntityAccessReceipt::dangerously_assert_authenticated_user(
        person(),
        DOCUMENT,
        AccessEntityType::Document,
    );
    let properties = properties_service(&worker, notifications.clone());
    let read = properties.get_entity_properties(&document).await?;
    assert!(
        read.iter()
            .any(|property| property.property_definition_id == SystemPropertyKey::AGENT_UUID),
        "the document's Agent should read"
    );

    // An ordinary change on migrated tasks, through the properties service:
    // the trigger reads it, and doesn't take the migrated Agent as new.
    for task in [TASK_ONLY_AGENT, TASK_RECENT_SESSION] {
        properties
            .set_entity_property(
                &edit_task(task),
                SystemPropertyKey::STATUS_UUID,
                Some(SetPropertyValue::SelectOption {
                    option_id: StatusOption::IN_PROGRESS_UUID,
                }),
            )
            .await?;
    }
    let decoded = worker.drain().await?;
    assert_eq!(decoded.len(), 2, "the worker read both Status changes");
    for record in &decoded {
        assert_eq!(record.event_type, "entity_property.updated");
        assert_eq!(record.agent_change, None);
        assert_eq!(record.assignment, None);
        assert_eq!(record.project_task, None);
    }
    // Nothing published but the two changes themselves.
    assert_eq!(worker.recorded.records().len(), 2);
    assert_eq!(reactions(&pool).await?, before);
    assert!(worker.harness.0.lock().expect("harness lock").is_empty());
    assert_eq!(*notifications.0.lock().expect("notifications lock"), 0);

    // Control: the same path does see a task's Agent being set.
    properties
        .set_entity_property(
            &edit_task(TASK_CONTROL),
            SystemPropertyKey::AGENT_UUID,
            Some(SetPropertyValue::EntityReference {
                reference: EntityReference::new(AGENT_A, EntityType::User),
            }),
        )
        .await?;
    worker.settle().await;
    let control = worker
        .recorded
        .records()
        .last()
        .cloned()
        .expect("the Agent write published");
    let control = MessageWrapper::<Record, MessageTriggerEvents>::new(control)
        .decode_payload()?
        .into_trigger();
    let assignment = control.assignment.expect("setting an Agent assigns it");
    assert_eq!(assignment.bots.len(), 1);
    assert_eq!(
        assignment.bots[0].into_storage_id().as_ref(),
        AGENT_A,
        "the control assigns agent A"
    );

    Ok(())
}

/// Tasks whose Agent the clearing tests change. Agent A works on the first
/// two: A in their Agent, and A's session running, rooted in the discussion
/// its assignment opened. The other two start with no agent.
const TASK_CLEARED: &str = "00000000-0000-4000-8000-0000000000f1";
const TASK_REMOVED: &str = "00000000-0000-4000-8000-0000000000f2";
const TASK_SET: &str = "00000000-0000-4000-8000-0000000000f3";
const TASK_SET_THEN_CLEARED: &str = "00000000-0000-4000-8000-0000000000f4";
/// Agent A's running sessions on the first two tasks.
const SESSION_CLEARED: &str = "00000000-0000-7000-8000-0000000000e1";
const SESSION_REMOVED: &str = "00000000-0000-7000-8000-0000000000e2";
/// The second task's Agent row, which the test removes.
const AGENT_ROW_REMOVED: &str = "00000000-0000-7000-8000-0000000000f2";

const CLEAR_SEED: &str = r#"
INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
    ('c1111111-1111-4111-8111-111111111111', 'person@agent-field.test', 'person@agent-field.test', 'cus_person');
INSERT INTO "User" (id, email, name, "stripeCustomerId", macro_user_id) VALUES
    ('macro|person@agent-field.test', 'person@agent-field.test', 'Person', 'cus_person', 'c1111111-1111-4111-8111-111111111111');
INSERT INTO bots (id, kind, owner_user_id, name, handle, has_agent) VALUES
    ('0000000a-0000-4000-8000-00000000000a', 'owned', 'macro|person@agent-field.test', 'Agent A', 'agent-a', true);
INSERT INTO "Document" (id, name, owner) VALUES
    ('00000000-0000-4000-8000-0000000000f1', 'Cleared', 'macro|person@agent-field.test'),
    ('00000000-0000-4000-8000-0000000000f2', 'Removed', 'macro|person@agent-field.test'),
    ('00000000-0000-4000-8000-0000000000f3', 'Set', 'macro|person@agent-field.test'),
    ('00000000-0000-4000-8000-0000000000f4', 'Set then cleared', 'macro|person@agent-field.test');
INSERT INTO document_sub_type (document_id, sub_type)
SELECT id, 'task' FROM "Document" WHERE id LIKE '00000000-0000-4000-8000-0000000000f%';
INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
SELECT id::uuid, 'document', 'macro|person@agent-field.test', 'user', 'owner'
FROM "Document" WHERE id LIKE '00000000-0000-4000-8000-0000000000f%';

INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values) VALUES
    ('00000000-0000-7000-8000-0000000000f1', '00000000-0000-4000-8000-0000000000f1', 'TASK', '00000001-0000-0000-0000-000000000017',
     '{"type": "EntityReference", "value": [{"entity_id": "bot|0000000a-0000-4000-8000-00000000000a", "entity_type": "USER"}]}'),
    ('00000000-0000-7000-8000-0000000000f2', '00000000-0000-4000-8000-0000000000f2', 'TASK', '00000001-0000-0000-0000-000000000017',
     '{"type": "EntityReference", "value": [{"entity_id": "bot|0000000a-0000-4000-8000-00000000000a", "entity_type": "USER"}]}');

INSERT INTO comms_messages (id, sender_id, content, parent_entity_type, parent_entity_id) VALUES
    ('00000000-0000-7000-8000-0000000000d1', 'bot|0000000a-0000-4000-8000-00000000000a', 'Working on this task…',
     'document', '00000000-0000-4000-8000-0000000000f1'),
    ('00000000-0000-7000-8000-0000000000d2', 'bot|0000000a-0000-4000-8000-00000000000a', 'Working on this task…',
     'document', '00000000-0000-4000-8000-0000000000f2');
INSERT INTO agent_session_source (id, kind, actor_user_id, task_id) VALUES
    ('00000000-0000-7000-8000-0000000000c1', 'task_assigned', 'macro|person@agent-field.test', '00000000-0000-4000-8000-0000000000f1'),
    ('00000000-0000-7000-8000-0000000000c2', 'task_assigned', 'macro|person@agent-field.test', '00000000-0000-4000-8000-0000000000f2');
INSERT INTO agent_session (id, owner_id, bot_id, model, harness, workspace, for_warming, thread_id, source_id, turn_state) VALUES
    ('00000000-0000-7000-8000-0000000000e1', 'macro|person@agent-field.test', '0000000a-0000-4000-8000-00000000000a',
     'model', 'harness', 'workspace', false, '00000000-0000-7000-8000-0000000000d1', '00000000-0000-7000-8000-0000000000c1', 'running'),
    ('00000000-0000-7000-8000-0000000000e2', 'macro|person@agent-field.test', '0000000a-0000-4000-8000-00000000000a',
     'model', 'harness', 'workspace', false, '00000000-0000-7000-8000-0000000000d2', '00000000-0000-7000-8000-0000000000c2', 'running');
"#;

/// The stops the harness was asked for since the last look: who asked, and
/// which session. It is asked for nothing else.
fn stops(worker: &Worker) -> Vec<(String, Uuid)> {
    std::mem::take(&mut *worker.harness.0.lock().expect("harness lock"))
        .into_iter()
        .map(|(user, session, action)| {
            assert!(matches!(action, SessionAction::Stop), "{action:?}");
            (user, session)
        })
        .collect()
}

/// The stop of `session`, asked as the person whose assignment started it.
fn stop_of(session: &str) -> (String, Uuid) {
    (
        PERSON.to_owned(),
        Uuid::parse_str(session).expect("a session id"),
    )
}

/// Agent A in a task's Agent, written as the app writes it.
async fn set_agent_a(properties: &impl PropertiesService, task: &str) -> anyhow::Result<()> {
    properties
        .set_entity_property(
            &edit_task(task),
            SystemPropertyKey::AGENT_UUID,
            Some(SetPropertyValue::EntityReference {
                reference: EntityReference::new(AGENT_A, EntityType::User),
            }),
        )
        .await?;
    Ok(())
}

/// The agents an assignment asked the harness to start, from what the
/// worker published.
fn started(worker: &Worker) -> Vec<(String, String)> {
    worker
        .recorded
        .records()
        .iter()
        .filter_map(|record| serde_json::from_slice::<Value>(&record.payload).ok())
        .filter(|event| event["metadata"]["source"] == "assigned_to_task")
        .map(|event| {
            (
                event["metadata"]["parent"]["id"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                event["metadata"]["bot_id"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            )
        })
        .collect()
}

/// The document service and Markdown renderer, answering for every seeded
/// task, so an assignment can read the task it starts an agent on.
async fn task_services() -> wiremock::MockServer {
    use wiremock::matchers::{method, path_regex};
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/internal/documents/[^/]+/basic$"))
        .respond_with(|request: &Request| {
            let id = request.url.path().split('/').nth(3).unwrap_or_default();
            ResponseTemplate::new(200).set_body_json(json!({
                "documentId": id,
                "documentName": "A task",
                "owner": PERSON,
                "subType": "task",
                "deletedAt": null,
            }))
        })
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/markdown/[^/]+$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": "Do the task." })))
        .mount(&server)
        .await;
    server
}

/// Clearing a task's Agent, the way the app clears it (a write of no value
/// through the properties service), or removing the property row, stops the
/// session the agent's assignment started.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn clearing_a_tasks_agent_stops_its_running_session(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    sqlx::raw_sql(CLEAR_SEED).execute(&pool).await?;
    let mut worker = Worker::new(pool.clone());
    let properties = properties_service(&worker, RecordingNotifications::default());

    properties
        .set_entity_property(
            &edit_task(TASK_CLEARED),
            SystemPropertyKey::AGENT_UUID,
            None,
        )
        .await?;
    let decoded = worker.drain().await?;
    assert_eq!(decoded.len(), 1, "the worker read the clear");
    let change = decoded[0]
        .agent_change
        .as_ref()
        .expect("a clear is a change");
    assert_eq!(
        (change.task_id.as_str(), change.agent),
        (TASK_CLEARED, None)
    );
    assert_eq!(stops(&worker), [stop_of(SESSION_CLEARED)]);

    properties
        .delete_entity_property(
            &edit_task(TASK_REMOVED),
            Uuid::parse_str(AGENT_ROW_REMOVED)?,
        )
        .await?;
    let decoded = worker.drain().await?;
    assert_eq!(decoded.len(), 1, "the worker read the removal");
    assert_eq!(decoded[0].event_type, "entity_property.deleted");
    assert_eq!(stops(&worker), [stop_of(SESSION_REMOVED)]);
    assert!(started(&worker).is_empty());
    Ok(())
}

/// An agent set and then cleared before the worker reads the setting never
/// starts: its session would open after the clear's stop looked for one, and
/// run to the end (seen on a local stack as a set and a clear 4 ms apart, the
/// session opening 180 ms after the clear).
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_agent_cleared_before_its_assignment_is_read_never_starts(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    sqlx::raw_sql(CLEAR_SEED).execute(&pool).await?;
    let services = task_services().await;
    let mut worker = Worker::new(pool.clone());
    worker.documents_url = services.uri();
    worker.lexical_url = services.uri();
    let properties = properties_service(&worker, RecordingNotifications::default());
    let agent_a = "0000000a-0000-4000-8000-00000000000a".to_owned();

    // Control: an agent that stays set starts.
    set_agent_a(&properties, TASK_SET).await?;
    worker.drain().await?;
    assert_eq!(started(&worker), [(TASK_SET.to_owned(), agent_a.clone())]);

    // Set, then cleared before the worker reads either write.
    set_agent_a(&properties, TASK_SET_THEN_CLEARED).await?;
    properties
        .set_entity_property(
            &edit_task(TASK_SET_THEN_CLEARED),
            SystemPropertyKey::AGENT_UUID,
            None,
        )
        .await?;
    let decoded = worker.drain().await?;
    assert!(
        decoded[0].assignment.is_some(),
        "the setting still reads as an assignment"
    );
    assert_eq!(
        started(&worker),
        [(TASK_SET.to_owned(), agent_a)],
        "the cleared agent started"
    );
    let posted = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM comms_messages WHERE parent_entity_id = $1"#,
        TASK_SET_THEN_CLEARED,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        posted, 0,
        "the cleared agent posted in the task's discussion"
    );
    Ok(())
}

/// Overwrite one stored property value, as a writer other than the
/// migration would.
async fn set_stored(
    pool: &Pool<Postgres>,
    entity_id: &str,
    property: Uuid,
    value: Value,
) -> anyhow::Result<()> {
    let updated = sqlx::query!(
        r#"
        UPDATE entity_properties SET values = $3, updated_at = now()
        WHERE entity_id = $1 AND property_definition_id = $2
        "#,
        entity_id,
        property,
        value,
    )
    .execute(pool)
    .await?
    .rows_affected();
    anyhow::ensure!(updated == 1, "no {property} on {entity_id}");
    Ok(())
}

/// Every property row and log row, as text: equal snapshots mean nothing
/// was written.
async fn snapshot(pool: &Pool<Postgres>) -> anyhow::Result<(String, String)> {
    let properties = sqlx::query_scalar!(
        r#"
        SELECT coalesce(string_agg(
            concat_ws(' ', id, entity_type, values, updated_at), E'\n' ORDER BY id
        ), '') AS "properties!"
        FROM entity_properties
        "#
    )
    .fetch_one(pool)
    .await?;
    let log = sqlx::query_scalar!(
        r#"
        SELECT coalesce(string_agg(to_jsonb(log)::text, E'\n' ORDER BY entity_id), '') AS "log!"
        FROM agent_field_migration_log AS log
        "#
    )
    .fetch_one(pool)
    .await?;
    Ok((properties, log))
}

/// The post-deploy check in the migration's header: Assignees still holding
/// an agent.
async fn agents_left_in_assignees(pool: &Pool<Postgres>) -> anyhow::Result<i64> {
    Ok(sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!" FROM entity_properties
        WHERE property_definition_id = '00000001-0000-0000-0000-000000000001'
          AND entity_type IN ('TASK', 'INITIATIVE', 'DOCUMENT')
          AND (values -> 'value')::text LIKE '%"bot|%'
        "#
    )
    .fetch_one(pool)
    .await?)
}

/// One entity's log row: kept agent, dropped agents, whether it wrote the
/// Agent, and the Assignees it would restore.
async fn logged(
    pool: &Pool<Postgres>,
    entity_id: &str,
) -> anyhow::Result<Option<(String, Vec<String>, bool, Value)>> {
    Ok(sqlx::query!(
        r#"
        SELECT kept_agent_id, dropped_agent_ids, wrote_agent,
               previous_assignees AS "previous_assignees: Value"
        FROM agent_field_migration_log WHERE entity_id = $1
        "#,
        entity_id,
    )
    .fetch_optional(pool)
    .await?
    .map(|row| {
        (
            row.kept_agent_id,
            row.dropped_agent_ids,
            row.wrote_agent,
            row.previous_assignees,
        )
    }))
}

fn ids(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn moving_agents_respects_writes_reruns_and_rolls_back(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    sqlx::raw_sql(SEED).execute(&pool).await?;

    // Writes landing between the lock-free scan and the locks: one task's
    // agent is taken out, another task's list changes. The migration reads
    // both as they are once locked.
    let (scan, lock_and_move) = MIGRATION.split_at(
        MIGRATION
            .find(LOCK_STEP)
            .expect("the migration scans, then locks"),
    );
    let mut migration = pool.begin().await?;
    sqlx::raw_sql(scan).execute(&mut *migration).await?;
    set_stored(
        &pool,
        TASK_ONE_AGENT,
        SystemPropertyKey::ASSIGNEES_UUID,
        users(&[PERSON]),
    )
    .await?;
    set_stored(
        &pool,
        TASK_LAST_ADDED,
        SystemPropertyKey::ASSIGNEES_UUID,
        users(&[AGENT_A, PERSON, TEAMMATE, AGENT_B]),
    )
    .await?;
    sqlx::raw_sql(lock_and_move)
        .execute(&mut *migration)
        .await?;
    migration.commit().await?;

    assert_eq!(
        assignees(&pool, TASK_ONE_AGENT, "TASK").await?,
        users(&[PERSON])
    );
    assert_eq!(agent(&pool, TASK_ONE_AGENT, "TASK").await?, Value::Null);
    assert_eq!(logged(&pool, TASK_ONE_AGENT).await?, None);
    assert_eq!(
        assignees(&pool, TASK_LAST_ADDED, "TASK").await?,
        users(&[PERSON, TEAMMATE])
    );
    assert_eq!(
        agent(&pool, TASK_LAST_ADDED, "TASK").await?,
        users(&[AGENT_B])
    );
    assert_eq!(
        logged(&pool, TASK_LAST_ADDED).await?,
        Some((
            AGENT_B.to_owned(),
            ids(&[AGENT_A]),
            true,
            users(&[AGENT_A, PERSON, TEAMMATE, AGENT_B]),
        ))
    );
    // Everything else moved as in a run with no writes in between.
    assert_eq!(
        assignees(&pool, TASK_RECENT_SESSION, "TASK").await?,
        users(&[PERSON, TEAMMATE])
    );
    assert_eq!(
        agent(&pool, TASK_RECENT_SESSION, "TASK").await?,
        users(&[AGENT_A])
    );
    assert_eq!(
        assignees(&pool, TASK_ONLY_AGENT, "TASK").await?,
        Value::Null
    );
    assert_eq!(
        agent(&pool, TASK_HAS_AGENT, "TASK").await?,
        users(&[AGENT_C])
    );
    assert_eq!(
        agent(&pool, PROJECT_TWO_AGENTS, "INITIATIVE").await?,
        users(&[AGENT_B])
    );
    assert_eq!(agents_left_in_assignees(&pool).await?, 0);

    // Run again with nothing new: it writes nothing.
    let after_first = snapshot(&pool).await?;
    sqlx::raw_sql(MIGRATION).execute(&pool).await?;
    assert_eq!(snapshot(&pool).await?, after_first, "a second run wrote");

    // The previous release's pods add agents to Assignees after the move.
    // The post-deploy check counts them, and running the file again moves
    // them; their log rows keep every agent moved.
    set_stored(
        &pool,
        TASK_ONLY_AGENT,
        SystemPropertyKey::ASSIGNEES_UUID,
        users(&[AGENT_C]),
    )
    .await?;
    set_stored(
        &pool,
        TASK_RECENT_SESSION,
        SystemPropertyKey::ASSIGNEES_UUID,
        users(&[PERSON, TEAMMATE, AGENT_C]),
    )
    .await?;
    assert_eq!(agents_left_in_assignees(&pool).await?, 2);
    sqlx::raw_sql(MIGRATION).execute(&pool).await?;
    assert_eq!(agents_left_in_assignees(&pool).await?, 0);

    assert_eq!(
        assignees(&pool, TASK_ONLY_AGENT, "TASK").await?,
        Value::Null
    );
    assert_eq!(
        agent(&pool, TASK_ONLY_AGENT, "TASK").await?,
        users(&[AGENT_A])
    );
    assert_eq!(
        logged(&pool, TASK_ONLY_AGENT).await?,
        Some((
            AGENT_A.to_owned(),
            ids(&[AGENT_C]),
            true,
            users(&[AGENT_A, AGENT_C]),
        ))
    );
    assert_eq!(
        assignees(&pool, TASK_RECENT_SESSION, "TASK").await?,
        users(&[PERSON, TEAMMATE])
    );
    assert_eq!(
        agent(&pool, TASK_RECENT_SESSION, "TASK").await?,
        users(&[AGENT_A])
    );
    assert_eq!(
        logged(&pool, TASK_RECENT_SESSION).await?,
        Some((
            AGENT_A.to_owned(),
            ids(&[AGENT_B, AGENT_C]),
            true,
            users(&[AGENT_A, AGENT_B, PERSON, TEAMMATE, AGENT_C]),
        ))
    );

    // People edit what the move wrote: a task's Assignees, a project's Agent.
    set_stored(
        &pool,
        TASK_LAST_ADDED,
        SystemPropertyKey::ASSIGNEES_UUID,
        users(&[PERSON]),
    )
    .await?;
    set_stored(
        &pool,
        PROJECT_TWO_AGENTS,
        SystemPropertyKey::AGENT_UUID,
        users(&[AGENT_A]),
    )
    .await?;

    // Rolling back restores what nobody touched, puts the moved agents back
    // into an edited list without undoing the edit, and keeps an edited
    // Agent.
    sqlx::raw_sql(ROLLBACK).execute(&pool).await?;
    let expected = [
        (
            TASK_RECENT_SESSION,
            "TASK",
            users(&[AGENT_A, AGENT_B, PERSON, TEAMMATE, AGENT_C]),
            Value::Null,
        ),
        (
            TASK_LAST_ADDED,
            "TASK",
            users(&[PERSON, AGENT_A, AGENT_B]),
            Value::Null,
        ),
        (TASK_ONE_AGENT, "TASK", users(&[PERSON]), Value::Null),
        (
            TASK_ONLY_AGENT,
            "TASK",
            users(&[AGENT_A, AGENT_C]),
            Value::Null,
        ),
        (
            TASK_HAS_AGENT,
            "TASK",
            users(&[AGENT_A, PERSON]),
            users(&[AGENT_C]),
        ),
        (TASK_PEOPLE, "TASK", users(&[PERSON, TEAMMATE]), Value::Null),
        (
            PROJECT_TWO_AGENTS,
            "INITIATIVE",
            users(&[AGENT_A, TEAMMATE, AGENT_B]),
            users(&[AGENT_A]),
        ),
        (
            PROJECT_ONLY_AGENT,
            "INITIATIVE",
            users(&[AGENT_A]),
            Value::Null,
        ),
        (DOCUMENT, "DOCUMENT", users(&[PERSON, AGENT_A]), Value::Null),
    ];
    for (entity_id, kind, expected_assignees, expected_agent) in expected {
        assert_eq!(
            assignees(&pool, entity_id, kind).await?,
            expected_assignees,
            "Assignees of {entity_id} after the rollback"
        );
        assert_eq!(
            agent(&pool, entity_id, kind).await?,
            expected_agent,
            "Agent of {entity_id} after the rollback"
        );
    }
    let log_left = sqlx::query_scalar!(
        r#"SELECT to_regclass('agent_field_migration_log') IS NOT NULL AS "exists!""#
    )
    .fetch_one(&pool)
    .await?;
    assert!(!log_left, "the rollback drops its log");

    Ok(())
}
