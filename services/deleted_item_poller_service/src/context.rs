use std::sync::Arc;

use {
    macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
    macro_event_broker_outbound::spawner::GlobalSpawner,
};

pub type PollerEventBroker = MacroEventBrokerService<KafkaEventPublisher, GlobalSpawner>;

/// The databases write path the CRM Trash purge deletes pipeline entries
/// through. The purge changes no open table, so it publishes no table events.
pub type PollerDatabases = databases_outbound::wiring::PgDatabasesService<
    databases_outbound::gateway_event_publisher::NoOpTableEventPublisher,
    PollerEventBroker,
    entity_access_core::service::EntityAccessServiceImpl<
        entity_access_outbound::PgAccessRepository,
    >,
>;

#[derive(Clone)]
pub struct Context {
    pub db: sqlx::Pool<sqlx::Postgres>,
    pub macro_event_broker: PollerEventBroker,
    pub sqs_client: Arc<sqs_client::SQS>,
    pub crm_trash: Arc<crm_outbound::crm_trash::CrmTrashPurge<PollerDatabases>>,
}
