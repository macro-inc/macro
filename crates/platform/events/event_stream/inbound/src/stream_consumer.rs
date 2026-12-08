//! The process' live stream consumer: every topic with public events (and the
//! internal ones that change access), read by each API process for its own
//! streams.
//!
//! Ungrouped: every process reads every partition, and nothing is committed.
//! A freshly started process starts [`FEED_RETENTION`] back (by broker
//! timestamp) and fills its feed with what was published before it started,
//! delivering none of it live, so a client that reconnects to it after a
//! deploy still replays its last two minutes. A restarted consumer resumes
//! from the offsets the last run reached ([`StreamConsumerState`]), so what
//! was published meanwhile arrives late rather than never. Each record is
//! normalized from its declared access and handed to [`FanOut`], which keeps
//! public events in the process' feed for two minutes. A record that cannot
//! be decoded or violates its access contract is logged and skipped. A family
//! its [`StreamSwitches`] leave off (email, until `public-event-stream-email`
//! is on) is not assigned at all, so its records are never fetched: every
//! process would otherwise fetch, decrypt and decompress them only to drop
//! them. When a switch flips, the run ends at its next heartbeat tick and the
//! caller's restart assigns the new set: a topic switched on starts at its
//! head, and one switched off forgets its position, so switching it back on
//! never replays what was published meanwhile as live. Webhooks are the
//! durable delivery.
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

use event_stream_core::fan_out::{Consumed, FanOut};
use event_stream_core::feed::{FEED_RETENTION, FILL_WAIT, StreamFeed};
use event_stream_core::invalidations::stream_record;
use event_stream_core::models::{CloseReason, STREAM_HEARTBEAT_INTERVAL};
use event_stream_core::ports::{AccessDirectory, ContactDirectory, GithubClaims, TeamDirectory};
use event_stream_core::switches::StreamSwitches;
use event_stream_core::topics::StreamMacroEvent;
use kafka_util::progress::{Progress, ProgressSample, assess};
use kafka_util::{ConsumerStatistics, KafkaEventConsumer, PartitionRange, Ungrouped};
use macro_event_broker_core::{MacroEventCollection as _, MacroEventConsumerService};
use macro_event_broker_inbound::kafka_event_consumer::KafkaConsumerAdapter;
use rdkafka::message::Message as _;
use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::time::MissedTickBehavior;

/// Time allowed for topic metadata lookup.
const METADATA_TIMEOUT: Duration = Duration::from_secs(10);

type StreamKafkaAdapter = KafkaConsumerAdapter<Ungrouped, StreamMacroEvent>;
type StreamKafkaConsumer = MacroEventConsumerService<StreamMacroEvent, StreamKafkaAdapter>;

/// What a process' live stream consumer carries from one run to the next.
#[derive(Default)]
pub struct StreamConsumerState {
    /// The next record to read on each partition, by topic.
    positions: HashMap<String, HashMap<i32, i64>>,
    /// What the fill has left to read, from the first assignment on.
    fill: Option<Fill>,
}

impl StreamConsumerState {
    fn position(&self, topic: &str, partition: i32) -> Option<i64> {
        self.positions.get(topic)?.get(&partition).copied()
    }

    /// Forget the positions of every topic but `assigned`, so one assigned
    /// again later starts at its head.
    fn forget_unassigned(&mut self, assigned: &[&str]) {
        self.positions
            .retain(|topic, _| assigned.contains(&topic.as_str()));
    }
}

/// Record that the next record to read on a partition is `next`.
fn advance(
    positions: &mut HashMap<String, HashMap<i32, i64>>,
    topic: &str,
    partition: i32,
    next: i64,
) {
    match positions.get_mut(topic) {
        Some(partitions) => {
            partitions.insert(partition, next);
        }
        None => {
            positions.insert(topic.to_owned(), HashMap::from([(partition, next)]));
        }
    }
}

/// Consume the public topics into `fan_out` until `shutdown`, then close
/// every stream, assigning only the families `switches` leaves on. The first
/// run to get an assignment fills the feed from [`FEED_RETENTION`] back; a
/// restart, with the same `state`, resumes where the last run left off.
/// Returns `Ok` without closing streams when the switches change, and an
/// error when the consumer cannot start or stops receiving; the caller
/// restarts it either way.
pub async fn run_stream_consumer<A, T, C, G>(
    brokers: &str,
    fan_out: &FanOut<A, T, C, G>,
    switches: &StreamSwitches,
    state: &mut StreamConsumerState,
    shutdown: impl Future<Output = ()> + Send,
) -> Result<(), rootcause::Report>
where
    A: AccessDirectory,
    T: TeamDirectory,
    C: ContactDirectory,
    G: GithubClaims,
{
    let (observer, progress) = ProgressCheck::start();
    let feed = fan_out.feed();
    let consumer = KafkaEventConsumer::<Ungrouped>::from_env_with_statistics(brokers, observer)
        .map_err(|error| rootcause::report!(error))?;
    let topics = switches.enabled(StreamMacroEvent::topics());
    let consumer = if state.positions.is_empty() {
        // Nothing assigned yet: fill from the retention before now, never
        // from before an earlier attempt that failed, which `since` could not
        // replay anyway.
        let retention = i64::try_from(FEED_RETENTION.as_millis()).unwrap_or(i64::MAX);
        let since_ms = chrono::Utc::now()
            .timestamp_millis()
            .saturating_sub(retention);
        let (consumer, ranges) =
            StreamKafkaAdapter::since(consumer, &topics, since_ms, METADATA_TIMEOUT)?;
        for range in &ranges {
            advance(
                &mut state.positions,
                &range.topic,
                range.partition,
                range.start,
            );
        }
        state.fill = Some(Fill::new(&ranges));
        consumer
    } else {
        // Late rather than lost: what was published while it was down. A
        // topic switched off since forgets where it was.
        state.forget_unassigned(&topics);
        StreamKafkaAdapter::at(
            consumer,
            &topics,
            |topic, partition| state.position(topic, partition),
            METADATA_TIMEOUT,
        )?
    };
    let consumer = StreamKafkaConsumer::new(consumer);
    let StreamConsumerState {
        positions, fill, ..
    } = state;
    let fill = fill.get_or_insert_with(Fill::default);
    tracing::info!(
        topics = ?topics,
        filling_partitions = fill.pending.len(),
        "live event stream consumer listening"
    );
    fill.settle(feed);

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
                if switches.enabled(StreamMacroEvent::topics()) != topics {
                    tracing::info!("live event stream switches changed; reassigning topics");
                    return Ok(());
                }
                if heartbeat.beat() == Progress::Progressing {
                    fan_out.heartbeat();
                }
                fill.settle(feed);
                continue;
            }
            message = consumer.recv() => message?,
        };
        let kafka_message = &**message.inner();
        let (topic, partition, offset) = (
            kafka_message.topic(),
            kafka_message.partition(),
            kafka_message.offset(),
        );
        advance(positions, topic, partition, offset.saturating_add(1));
        // Before decoding: a poison record still moves its partition on.
        let backfill = fill.consumed(topic, partition, offset);
        fill.settle(feed);
        // A switch turned off acts at once on records already fetched; the
        // next tick unassigns the topic.
        if !switches.consumes(topic) {
            continue;
        }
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
                        backfill,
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

/// The records a freshly started consumer reads before it is live: those
/// published before it started, up to each partition's end offset then.
/// They are kept in the feed and delivered to no stream live, even after
/// resuming streams stopped waiting for them.
struct Fill {
    /// Each partition still filling, by its end offset at assignment.
    pending: HashMap<(String, i32), i64>,
    started: Instant,
    /// Whether the feed was marked filled: done, or given up.
    settled: bool,
}

impl Default for Fill {
    /// Nothing to fill.
    fn default() -> Self {
        Self::new(&[])
    }
}

impl Fill {
    fn new(ranges: &[PartitionRange]) -> Self {
        Self {
            pending: ranges
                .iter()
                .filter(|range| range.start < range.end)
                .map(|range| ((range.topic.clone(), range.partition), range.end))
                .collect(),
            started: Instant::now(),
            settled: false,
        }
    }

    /// Whether the record at `offset` was published before the consumer
    /// started. Its partition is filled once its last such record is read.
    fn consumed(&mut self, topic: &str, partition: i32, offset: i64) -> bool {
        if self.pending.is_empty() {
            return false;
        }
        let key = (topic.to_owned(), partition);
        let Some(&end) = self.pending.get(&key) else {
            return false;
        };
        if offset.saturating_add(1) >= end {
            self.pending.remove(&key);
        }
        offset < end
    }

    /// Whether resuming streams may replay now: every partition is filled, or
    /// resuming streams stopped waiting ([`FILL_WAIT`]), as when a
    /// partition's last offsets hold no record. Marks `feed` filled once.
    fn settle(&mut self, feed: &StreamFeed) -> bool {
        if self.settled {
            return true;
        }
        let elapsed_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        if self.pending.is_empty() {
            tracing::info!(elapsed_ms, "live event stream consumer filled the feed");
        } else if self.started.elapsed() >= FILL_WAIT {
            tracing::warn!(
                elapsed_ms,
                partitions = self.pending.len(),
                "live event stream consumer gave up waiting for the feed to fill"
            );
        } else {
            return false;
        }
        self.settled = true;
        feed.filled();
        true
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
