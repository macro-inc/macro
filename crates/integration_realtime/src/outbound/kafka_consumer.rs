//! Independent Kafka consumer for `macro.integrations`.
//!
//! Every process receives every message published after it starts because
//! this adapter manually assigns all `macro.integrations` partitions without
//! joining a durable consumer group. It commits nothing: a client that misses
//! a result reads the connection itself.

#[cfg(test)]
mod test;

use std::time::Duration;

use integration_events::{ConnectFinishedMetadata, IntegrationMacroEvent, IntegrationTopicEvent};
use kafka_util::{InitialOffset, KafkaEventConsumer, Ungrouped};
use macro_event_broker::{
    KafkaConsumerAdapter, MacroEvent as _, MacroEventCollection, MacroEventConsumerService,
    MessageParts, MessageWrapper,
};
use rootcause::prelude::{Report, ResultExt as _};

use crate::domain::ports::ConnectResultSource;

/// Maximum time to wait for topic metadata during partition assignment.
const TOPIC_METADATA_TIMEOUT: Duration = Duration::from_secs(10);
/// Names this consumer on its processing spans; it joins no group.
const SPAN_CONSUMER_NAME: &str = "integration-realtime-ungrouped";

type IndependentKafkaConsumer = KafkaConsumerAdapter<Ungrouped, DeclaredMacroEvent>;
type IntegrationEventConsumer =
    MacroEventConsumerService<DeclaredMacroEvent, IndependentKafkaConsumer>;

macro_event_broker::declare_topics!(DeclaredMacroEvent: IntegrationMacroEvent);

/// Independent consumer of `macro.integrations`.
///
/// Starts at the end of every current partition, so it receives only
/// messages published after construction. Partitions added after
/// construction need a new consumer to be assigned.
pub struct IntegrationTopicConsumer {
    consumer: IntegrationEventConsumer,
}

impl IntegrationTopicConsumer {
    /// Creates a consumer and assigns every current integrations partition.
    #[tracing::instrument(err)]
    pub fn from_env(brokers: &str) -> Result<Self, Report> {
        let consumer = KafkaEventConsumer::<Ungrouped>::from_env(brokers)
            .context("failed to create independent integrations topic consumer")?;
        let consumer =
            IndependentKafkaConsumer::new(consumer, InitialOffset::Latest, TOPIC_METADATA_TIMEOUT)
                .context("failed to assign integrations topic partitions")?;

        tracing::info!(
            topics = ?DeclaredMacroEvent::topics(),
            "independent integrations topic consumer listening"
        );

        Ok(Self {
            consumer: IntegrationEventConsumer::new(consumer),
        })
    }
}

impl ConnectResultSource for IntegrationTopicConsumer {
    /// Cancel-safe. A message that does not decode is logged and skipped.
    async fn recv(&self) -> Result<ConnectFinishedMetadata, Report> {
        loop {
            let message = self
                .consumer
                .recv()
                .await
                .context("failed to receive integrations topic event")?;
            let span = kafka_util::consumer_span(message.inner(), SPAN_CONSUMER_NAME);
            if let Some(result) = span.in_scope(|| decode_connect_result(&message)) {
                return Ok(result);
            }
            kafka_util::record_span_error(&span, "undecodable integrations topic event");
        }
    }
}

/// The finished connect `message` carries, or `None`, logged, when it does
/// not decode (malformed, unknown event, unsupported schema version).
fn decode_connect_result<T: MessageParts>(
    message: &MessageWrapper<T, DeclaredMacroEvent>,
) -> Option<ConnectFinishedMetadata> {
    match message.decode_payload() {
        Ok(DeclaredMacroEvent::IntegrationMacroEvent(event)) => match &event.event().event {
            IntegrationTopicEvent::ConnectFinished(result) => Some(result.clone()),
        },
        Err(error) => {
            tracing::warn!(
                error = %error,
                topic = message.inner().topic(),
                "skipping undecodable integrations topic event"
            );
            None
        }
    }
}
