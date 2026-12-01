//! Kafka consumer of `macro.databases`: a database's changed rows or schema
//! make its kept-up-to-date shared reads due, and a deleted database stops
//! its reads. The refresher re-runs what is due.
//!
//! Each event is one indexed update, so the consumer keeps pace with every
//! write. A failed update is retried a few times, then logged and committed:
//! the hourly schedule refreshes the read anyway, and one bad event never
//! stalls its partition. A malformed event is committed at once. Each event
//! is handled under a span parented on the producer's trace context.

use std::future::Future;
use std::time::Duration;

use chrono::Utc;
use databases::domain::events::{DatabaseMacroEvent, DatabaseTopicEvent};
use kafka_util::{GroupName, InitialOffset, KafkaEventConsumer};
use macro_event_broker::{
    KafkaConsumerAdapter, MacroEvent as _, MacroEventCollection, MacroEventConsumerService,
};
use rdkafka::consumer::CommitMode;
use rdkafka::message::{BorrowedMessage, Message as _};
use tracing::Instrument as _;

use crate::domain::error::ArtifactError;
use crate::domain::shared_reads::api::SharedReadMaintenance;

mod source {
    use super::DatabaseMacroEvent;

    macro_event_broker::declare_topics!(DatabaseSourceEvent: DatabaseMacroEvent);
}
use source::DatabaseSourceEvent;

/// Consumer group for shared reads.
struct SharedReadsGroup;

impl GroupName for SharedReadsGroup {
    const GROUP_NAME: &'static str = "artifact-shared-reads";
    // A change missed while the group did not exist is caught by the hourly
    // schedule; replaying the topic's retention would only re-mark reads due.
    const INITIAL_OFFSET: InitialOffset = InitialOffset::Latest;
}

/// Attempts per event before a failing update is logged and skipped.
const MAX_ATTEMPTS: u32 = 3;
/// Delay before the first retry; it doubles with each attempt.
const FIRST_RETRY_DELAY: Duration = Duration::from_millis(500);

/// What one database event asks of shared reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DatabaseEvent {
    Changed(uuid::Uuid),
    Deleted(uuid::Uuid),
}

fn database_event(event: &DatabaseTopicEvent) -> Option<DatabaseEvent> {
    match event {
        DatabaseTopicEvent::TablesChanged(metadata) => {
            Some(DatabaseEvent::Changed(metadata.database_id.into_uuid()))
        }
        DatabaseTopicEvent::Purged(metadata) => {
            Some(DatabaseEvent::Deleted(metadata.database_id.into_uuid()))
        }
        _ => None,
    }
}

/// Consumes database events into shared reads.
pub struct DatabaseEventsConsumer<T> {
    shared_reads: T,
}

impl<T: SharedReadMaintenance> DatabaseEventsConsumer<T> {
    /// The consumer over the shared reads it maintains.
    pub fn new(shared_reads: T) -> Self {
        Self { shared_reads }
    }

    async fn apply(&self, event: DatabaseEvent) -> Result<u64, ArtifactError> {
        match event {
            DatabaseEvent::Changed(database_id) => {
                self.shared_reads
                    .database_changed(database_id, Utc::now())
                    .await
            }
            DatabaseEvent::Deleted(database_id) => {
                self.shared_reads
                    .database_deleted(database_id, Utc::now())
                    .await
            }
        }
    }

    async fn apply_with_retries(&self, event: DatabaseEvent) {
        let mut delay = FIRST_RETRY_DELAY;
        for attempt in 1..=MAX_ATTEMPTS {
            let Err(error) = self.apply(event).await else {
                return;
            };
            if attempt == MAX_ATTEMPTS {
                tracing::error!(error = %error, ?event, "giving up on a database event for shared reads");
                kafka_util::record_span_error(&tracing::Span::current(), &error);
                return;
            }
            tracing::warn!(error = %error, ?event, attempt, "a database event for shared reads failed; retrying");
            tokio::time::sleep(delay).await;
            delay *= 2;
        }
    }

    /// Runs the consumer until `shutdown` resolves. Each event is handled
    /// under its own span, parented on the producer's trace; no span covers
    /// the loop, which would never close.
    pub async fn run(
        &self,
        brokers: &str,
        shutdown: impl Future<Output = ()> + Send,
    ) -> Result<(), anyhow::Error> {
        let consumer = KafkaEventConsumer::<SharedReadsGroup>::from_env(brokers)?;
        let consumer = KafkaConsumerAdapter::<SharedReadsGroup, ()>::new(consumer)
            .subscribe::<DatabaseSourceEvent>()
            .map_err(|error| {
                anyhow::anyhow!("failed to subscribe to the database topic: {error:?}")
            })?;
        let consumer = MacroEventConsumerService::<DatabaseSourceEvent, _>::new(consumer);
        tracing::info!(
            topics = ?DatabaseSourceEvent::topics(),
            group = SharedReadsGroup::GROUP_NAME,
            "shared read database consumer listening"
        );

        let mut shutdown = std::pin::pin!(shutdown);
        loop {
            tokio::select! {
                _ = &mut shutdown => break,
                result = consumer.recv() => {
                    let message = match result {
                        Ok(message) => message,
                        Err(error) => {
                            tracing::error!(error = ?error, "kafka receive error");
                            continue;
                        }
                    };
                    let kafka_message = message.inner();
                    let span = kafka_util::consumer_span(kafka_message, SharedReadsGroup::GROUP_NAME);
                    let decoded = {
                        let _guard = span.enter();
                        message.decode_payload()
                    };
                    let Ok(DatabaseSourceEvent::DatabaseMacroEvent(event)) = decoded else {
                        // Poison record: commit so it cannot wedge the partition.
                        commit_logged(&consumer, kafka_message);
                        continue;
                    };
                    if let Some(event) = database_event(&event.event().event) {
                        // Shutting down mid-retry leaves the event uncommitted
                        // so it replays on restart.
                        tokio::select! {
                            _ = &mut shutdown => break,
                            () = self.apply_with_retries(event).instrument(span) => {}
                        }
                    }
                    commit_logged(&consumer, kafka_message);
                }
            }
        }
        Ok(())
    }
}

fn commit_logged<C: MacroEventCollection + 'static>(
    consumer: &MacroEventConsumerService<C, KafkaConsumerAdapter<SharedReadsGroup, C>>,
    message: &BorrowedMessage<'_>,
) {
    if let Err(error) = consumer.inner().commit_message(message, CommitMode::Async) {
        tracing::error!(
            error = ?error,
            partition = message.partition(),
            offset = message.offset(),
            "failed to commit offset"
        );
    }
}

/// Re-run due shared reads until `shutdown` resolves: one round every
/// `interval`, each draining what is due in batches of `batch`, under one
/// span per round.
pub async fn run_refresher<T: SharedReadMaintenance>(
    shared_reads: T,
    interval: Duration,
    batch: i64,
    shutdown: impl Future<Output = ()> + Send,
) {
    let mut ticks = tokio::time::interval(interval);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut shutdown = std::pin::pin!(shutdown);
    loop {
        tokio::select! {
            _ = &mut shutdown => return,
            _ = ticks.tick() => {}
        }
        let round = tracing::info_span!(
            "artifact.shared_read.refresh_round",
            refreshed = tracing::field::Empty
        );
        let refreshed = async {
            let mut refreshed = 0usize;
            loop {
                match shared_reads.refresh_due(Utc::now(), batch).await {
                    Ok(claimed) => {
                        refreshed += claimed;
                        if (claimed as i64) < batch {
                            break;
                        }
                    }
                    Err(error) => {
                        tracing::error!(error = %error, "could not refresh due shared reads");
                        break;
                    }
                }
            }
            refreshed
        }
        .instrument(round.clone())
        .await;
        round.record("refreshed", refreshed);
    }
}
