//! The process' live stream consumer: every topic with public events (and the
//! internal ones that change access), read by each API process for its own
//! streams.
//!
//! Ungrouped and from `Latest`: every process reads every partition from now
//! on, and nothing is committed. Each record is normalized from its declared
//! access and handed to [`FanOut`], which keeps public events in the
//! process' feed for two minutes. A record that cannot be decoded or
//! violates its access contract is logged and skipped. Events published
//! while the process was not consuming are missed: webhooks are the durable
//! delivery.
//!
//! Every [`STREAM_HEARTBEAT_INTERVAL`] it also hands every stream a
//! heartbeat, but only while the consumer is making progress by its
//! librdkafka statistics ([`kafka_util::progress`]): polled within the last
//! 30 s, every partition's broker connected, and each partition caught up or
//! advancing. Heartbeats come from the same loop as fan-out, so a consumer
//! that hangs, loses its brokers or stops advancing stops them, and clients
//! reconnect.

#[cfg(test)]
mod test;

use crate::domain::fan_out::{Consumed, FanOut};
use crate::domain::invalidations::stream_record;
use crate::domain::models::{CloseReason, STREAM_HEARTBEAT_INTERVAL};
use crate::domain::ports::{AccessDirectory, ContactDirectory, GithubClaims, TeamDirectory};
use crate::topics::StreamMacroEvent;
use kafka_util::progress::{Progress, ProgressSample, assess};
use kafka_util::{ConsumerStatistics, InitialOffset, KafkaEventConsumer, Ungrouped};
use macro_event_broker::{
    KafkaConsumerAdapter, MacroEventCollection as _, MacroEventConsumerService,
};
use rdkafka::message::Message as _;
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::time::MissedTickBehavior;

/// Time allowed for topic metadata lookup.
const METADATA_TIMEOUT: Duration = Duration::from_secs(10);

type StreamKafkaAdapter = KafkaConsumerAdapter<Ungrouped, StreamMacroEvent>;
type StreamKafkaConsumer = MacroEventConsumerService<StreamMacroEvent, StreamKafkaAdapter>;

/// Consume the public topics from now on into `fan_out` until `shutdown`,
/// then close every stream. Returns an error when the consumer cannot start
/// or stops receiving; the caller restarts it.
pub async fn run_stream_consumer<A, T, C, G>(
    brokers: &str,
    fan_out: &FanOut<A, T, C, G>,
    shutdown: impl Future<Output = ()> + Send,
) -> Result<(), rootcause::Report>
where
    A: AccessDirectory,
    T: TeamDirectory,
    C: ContactDirectory,
    G: GithubClaims,
{
    let (observer, progress) = ProgressCheck::start();
    let consumer = KafkaEventConsumer::<Ungrouped>::from_env_with_statistics(brokers, observer)
        .map_err(|error| rootcause::report!(error))?;
    let consumer = StreamKafkaAdapter::new(consumer, InitialOffset::Latest, METADATA_TIMEOUT)?;
    let consumer = StreamKafkaConsumer::new(consumer);
    tracing::info!(
        topics = ?StreamMacroEvent::topics(),
        "live event stream consumer listening"
    );

    let mut heartbeat = Heartbeat::new(progress);
    let mut ticks = tokio::time::interval(STREAM_HEARTBEAT_INTERVAL);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut shutdown = std::pin::pin!(shutdown);
    loop {
        let message = tokio::select! {
            biased;
            () = &mut shutdown => {
                fan_out.close_all(CloseReason::Shutdown);
                return Ok(());
            }
            _ = ticks.tick() => {
                if heartbeat.beat() == Progress::Progressing {
                    fan_out.heartbeat();
                }
                continue;
            }
            message = consumer.recv() => message?,
        };
        let kafka_message = message.inner();
        // The publisher's context, handed on rather than spanned here: every
        // process reads every record, and most reach no stream.
        let trace = kafka_util::record_trace_context(kafka_message);
        let published_ms = kafka_message
            .timestamp()
            .to_millis()
            .and_then(|ms| u64::try_from(ms).ok());
        let event = match message.decode_payload() {
            Ok(event) => event,
            // Poison records must not wedge the process-level consumer.
            Err(error) => {
                tracing::warn!(
                    error = ?error,
                    topic = kafka_message.topic(),
                    partition = kafka_message.partition(),
                    offset = kafka_message.offset(),
                    "skipping an undecodable broker event"
                );
                continue;
            }
        };
        match stream_record(&event) {
            Ok(Some(record)) => {
                fan_out
                    .publish(Consumed {
                        record,
                        trace,
                        published_ms,
                    })
                    .await;
            }
            Ok(None) => {}
            Err(error) => {
                tracing::error!(error = ?error, "skipping a broker event that violates its access contract");
            }
        }
    }
}

/// Judges the consumer's progress from the statistics samples it delivers.
struct ProgressCheck {
    samples: watch::Receiver<Option<Arc<ProgressSample>>>,
    /// The sample the previous check judged, to see partitions advance.
    previous: Option<Arc<ProgressSample>>,
    latest: Option<Arc<ProgressSample>>,
}

impl ProgressCheck {
    /// A check, and the statistics observer that feeds it.
    fn start() -> (ConsumerStatistics, Self) {
        let (sender, samples) = watch::channel(None);
        let observer: ConsumerStatistics = Arc::new(move |stats| {
            sender.send_replace(Some(Arc::new(ProgressSample::new(stats, Instant::now()))));
        });
        (observer, Self::new(samples))
    }

    fn new(samples: watch::Receiver<Option<Arc<ProgressSample>>>) -> Self {
        Self {
            samples,
            previous: None,
            latest: None,
        }
    }

    fn check(&mut self) -> Progress {
        if self.samples.has_changed().unwrap_or(false) {
            self.previous = self.latest.take();
            self.latest = self.samples.borrow_and_update().clone();
        }
        assess(
            self.previous.as_deref(),
            self.latest.as_deref(),
            Instant::now(),
            chrono::Utc::now().timestamp(),
        )
    }
}

/// One heartbeat decision per interval, logging each change in progress.
struct Heartbeat {
    progress: ProgressCheck,
    last: Option<Progress>,
}

impl Heartbeat {
    fn new(progress: ProgressCheck) -> Self {
        Self {
            progress,
            last: None,
        }
    }

    /// The consumer's progress now: a heartbeat is due when it is
    /// `Progressing`.
    fn beat(&mut self) -> Progress {
        let current = self.progress.check();
        if self.last != Some(current) {
            if self.last == Some(Progress::Progressing) {
                tracing::warn!(
                    progress = current.as_ref(),
                    "live event stream consumer stopped progressing; heartbeats paused"
                );
            } else {
                tracing::info!(
                    progress = current.as_ref(),
                    "live event stream consumer progress changed"
                );
            }
            self.last = Some(current);
        }
        current
    }
}
