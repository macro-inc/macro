use std::sync::Arc;

use {
    macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
    macro_event_broker_outbound::spawner::GlobalSpawner,
};

pub type PollerEventBroker = MacroEventBrokerService<KafkaEventPublisher, GlobalSpawner>;

#[derive(Clone)]
pub struct Context {
    pub db: sqlx::Pool<sqlx::Postgres>,
    pub macro_event_broker: PollerEventBroker,
    pub sqs_client: Arc<sqs_client::SQS>,
}
