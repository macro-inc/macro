use axum::extract::FromRef;
use std::sync::Arc;
use {
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::NoopMacroAuthJwtValidator,
};
use {
    macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
};

use crate::BackfillServiceImpl;
use crate::config::Config;
use crate::domain::jobs::BackfillJobs;
use crate::outbound::backfill_control::DynamoBackfillControl;

pub(crate) type AuthorizationService = MacroAuthorizationServiceImpl<NoopMacroAuthJwtValidator>;
pub(crate) type SpsEventBroker = MacroEventBrokerService<
    KafkaEventPublisher,
    macro_event_broker_outbound::spawner::TrackedSpawner,
>;

#[derive(Clone, FromRef)]
pub(crate) struct ApiContext {
    pub agent_session_indexer: Arc<crate::AgentSessionIndexer>,
    pub db: sqlx::Pool<sqlx::Postgres>,
    pub opensearch_client: Arc<opensearch_client::OpensearchClient>,
    pub authorization_state: MacroAuthorizationState<AuthorizationService>,
    pub config: Arc<Config>,
    pub backfill_service: Arc<BackfillServiceImpl>,
    pub backfill_jobs: BackfillJobs,
    /// The switch that pauses every backfill, in every task.
    pub backfill_control: DynamoBackfillControl,
    /// The cap and pause every backfill in this task passes.
    pub backfill_gate: crate::domain::backfill_gate::BackfillGate,
    pub email_attachment_status_backfill: Arc<crate::EmailAttachmentStatusBackfill>,
    pub deleted_chat_message_repair: Arc<crate::DeletedChatMessageRepair>,
    pub deleted_calendar_event_repair: Arc<crate::DeletedCalendarEventRepair>,
    pub missing_document_repair: Arc<crate::MissingDocumentRepair>,
    pub macro_event_broker: SpsEventBroker,
}
