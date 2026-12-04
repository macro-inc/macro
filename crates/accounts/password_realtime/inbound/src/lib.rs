#![deny(missing_docs)]
//! Part of `password_realtime`: the inbound adapter that drives the core from Kafka.
//!
//! Independent Kafka consumer of `macro.password_vault`.
//!
//! Every process receives every hint published after it starts: this adapter
//! assigns all partitions without joining a consumer group and commits no
//! offsets. A hint missed while a process restarts is covered by readers
//! re-reading the vault when they resubscribe. Like the Soup consumer, it
//! assigns the partitions that exist when it is built; a partition added later
//! is read only after the process restarts.

use std::time::Duration;

use kafka_util::{InitialOffset, KafkaEventConsumer, Ungrouped};
use macro_event_broker_core::{
    EventBrokerError, MacroEvent as _, MacroEventCollection, MacroEventConsumerService,
};
use macro_event_broker_inbound::kafka_event_consumer::KafkaConsumerAdapter;
use opentelemetry::trace::TraceContextExt as _;
use password_events::vault::PasswordVaultMacroEvent;
use rdkafka::message::Message as _;
use rootcause::prelude::{Report, ResultExt as _};

use password_realtime_core::{VaultHint, VaultHintConsumer};

/// Maximum time to wait for topic metadata during partition assignment.
const TOPIC_METADATA_TIMEOUT: Duration = Duration::from_secs(10);

type IndependentKafkaConsumer = KafkaConsumerAdapter<Ungrouped, DeclaredMacroEvent>;
type VaultEventConsumer = MacroEventConsumerService<DeclaredMacroEvent, IndependentKafkaConsumer>;

macro_event_broker_core::declare_topics!(DeclaredMacroEvent: PasswordVaultMacroEvent);

/// Independent consumer of vault hints, from the end of every partition.
pub struct VaultTopicConsumer {
    consumer: VaultEventConsumer,
}

impl VaultTopicConsumer {
    /// Create a consumer and assign every current `macro.password_vault` partition.
    #[tracing::instrument(fields(brokers), err)]
    pub fn from_env(brokers: &str) -> Result<Self, Report> {
        let consumer = KafkaEventConsumer::<Ungrouped>::from_env(brokers)
            .context("failed to create the password vault hint consumer")?;
        let consumer = IndependentKafkaConsumer::new_ungrouped(
            consumer,
            InitialOffset::Latest,
            TOPIC_METADATA_TIMEOUT,
        )
        .context("failed to assign password vault topic partitions")?;
        tracing::info!(topics = ?DeclaredMacroEvent::topics(), "password vault hint consumer listening");
        Ok(Self {
            consumer: VaultEventConsumer::new(consumer),
        })
    }
}

impl VaultHintConsumer for VaultTopicConsumer {
    /// Unsupported schema versions are skipped as poison records.
    async fn recv(&self) -> Result<VaultHint, Report> {
        loop {
            let message = self
                .consumer
                .recv()
                .await
                .context("failed to receive a password vault hint")?;
            match message.decode_payload() {
                Ok(DeclaredMacroEvent::PasswordVaultMacroEvent(event)) => {
                    let origin = kafka_util::record_trace_context(&**message.inner())
                        .map(|context| context.span().span_context().clone());
                    return Ok(VaultHint {
                        event: event.event().event.clone(),
                        origin,
                    });
                }
                Err(EventBrokerError::UnsupportedSchemaVersion {
                    topic,
                    expected,
                    actual,
                }) => {
                    let kafka_message = message.inner();
                    tracing::warn!(
                        topic,
                        expected,
                        actual,
                        partition = kafka_message.partition(),
                        offset = kafka_message.offset(),
                        "dropping a password vault hint with an unsupported schema version"
                    );
                }
                Err(error) => {
                    return Err(Report::new(error)
                        .context("failed to decode a password vault hint")
                        .into_dynamic());
                }
            }
        }
    }
}
