//! Independent Kafka consumer of `macro.password_vault`.
//!
//! Every process receives every hint published after it starts: this adapter
//! assigns all partitions without joining a consumer group and commits no
//! offsets. A hint missed while a process restarts is covered by readers
//! re-reading the vault when they resubscribe.

use std::time::Duration;

use kafka_util::{InitialOffset, KafkaEventConsumer, Ungrouped};
use macro_event_broker::{
    EventBrokerError, KafkaConsumerAdapter, MacroEvent as _, MacroEventCollection,
    MacroEventConsumerService,
};
use password_events::vault::{PasswordVaultMacroEvent, PasswordVaultTopicEvent};
use rdkafka::message::Message as _;
use rootcause::prelude::{Report, ResultExt as _};

use crate::domain::VaultHintConsumer;

/// Maximum time to wait for topic metadata during partition assignment.
const TOPIC_METADATA_TIMEOUT: Duration = Duration::from_secs(10);

type IndependentKafkaConsumer = KafkaConsumerAdapter<Ungrouped, DeclaredMacroEvent>;
type VaultEventConsumer = MacroEventConsumerService<DeclaredMacroEvent, IndependentKafkaConsumer>;

macro_event_broker::declare_topics!(DeclaredMacroEvent: PasswordVaultMacroEvent);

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
        let consumer =
            IndependentKafkaConsumer::new(consumer, InitialOffset::Latest, TOPIC_METADATA_TIMEOUT)
                .context("failed to assign password vault topic partitions")?;
        tracing::info!(topics = ?DeclaredMacroEvent::topics(), "password vault hint consumer listening");
        Ok(Self {
            consumer: VaultEventConsumer::new(consumer),
        })
    }
}

impl VaultHintConsumer for VaultTopicConsumer {
    /// Unsupported schema versions are skipped as poison records.
    async fn recv(&self) -> Result<PasswordVaultTopicEvent, Report> {
        loop {
            let message = self
                .consumer
                .recv()
                .await
                .context("failed to receive a password vault hint")?;
            match message.decode_payload() {
                Ok(DeclaredMacroEvent::PasswordVaultMacroEvent(event)) => {
                    return Ok(event.event().event.clone());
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
