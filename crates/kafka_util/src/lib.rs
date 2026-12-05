#![deny(missing_docs)]
//! Environment-aware Kafka producer and consumer transports.
//!
//! These adapters centralize the repository's plaintext-local versus MSK-IAM
//! transport setup. Application inbound adapters retain responsibility for
//! decoding, retries, poison-message handling, and deciding when a record is
//! handled.
//!
//! A grouped consumer marks each record handled
//! ([`KafkaEventConsumer::mark_handled`]), which only records the partition's
//! next offset in memory. The client commits the marked offsets about once a
//! second, when a rebalance takes partitions away, and when the consumer is
//! dropped. So a member that stops without closing (killed, out of memory)
//! leaves about a second of handled records to be read again (more while the
//! group rebalances or its coordinator doesn't answer commits), and no
//! commit request is queued per record: committing every record queued one
//! request each while a consumer read faster than the broker acknowledged,
//! which grew without bound working through a backlog.

#[cfg(test)]
mod test;

use std::collections::HashMap;
use std::marker::PhantomData;
use std::time::Duration;

use either::Either;
use macro_env::Environment;
use opentelemetry::propagation::{Extractor, Injector};
use opentelemetry::trace::TraceContextExt as _;
use rdkafka::config::RDKafkaLogLevel;
use rdkafka::consumer::{
    CommitMode, Consumer, ConsumerContext, DefaultConsumerContext, StreamConsumer,
};
use rdkafka::error::{KafkaError, KafkaResult};
use rdkafka::message::{BorrowedMessage, Header, Headers, Message, OwnedHeaders};
use rdkafka::producer::{FutureProducer, FutureRecord};
use rdkafka::{ClientConfig, Offset, TopicPartitionList};
use tracing_opentelemetry::OpenTelemetrySpanExt as _;
use uuid::Uuid;

pub use msk_iam::{MskIamClientContext, configure_sasl_iam};
pub use statistics::ConsumerStatistics;
use statistics::{Revoked, StatisticsContext, Unmarked};

mod msk_iam;
pub mod progress;
mod statistics;

const UNGROUPED_GROUP_PREFIX: &str = "macro-event-broker-independent";
const MESSAGE_TIMEOUT_MS: &str = "5000";
const SEND_TIMEOUT: Duration = Duration::from_secs(5);
/// How long librdkafka waits to check again a partition it found over a
/// [`Prefetch::Bounded`] queue. Its 1 s default holds every partition back that
/// long, and caps how fast a partition of quick records drains to one fetch a
/// second.
const BOUNDED_FETCH_QUEUE_BACKOFF_MS: &str = "10";
/// How often a grouped consumer commits the offsets marked handled since its
/// last commit: the most a member that stops without closing replays.
const COMMIT_INTERVAL_MS: &str = "1000";

#[derive(Default)]
struct TraceHeaderInjector(HashMap<String, String>);

impl Injector for TraceHeaderInjector {
    fn set(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }
}

struct TraceHeaderExtractor<'a, H: Headers>(&'a H);

impl<H: Headers> Extractor for TraceHeaderExtractor<'_, H> {
    fn get(&self, key: &str) -> Option<&str> {
        self.0.iter().find_map(|header| {
            (header.key == key)
                .then(|| {
                    header
                        .value
                        .and_then(|value| std::str::from_utf8(value).ok())
                })
                .flatten()
        })
    }

    fn keys(&self) -> Vec<&str> {
        self.0.iter().map(|header| header.key).collect()
    }
}

fn current_trace_headers() -> OwnedHeaders {
    let context = tracing::Span::current().context();
    let mut injector = TraceHeaderInjector::default();
    opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.inject_context(&context, &mut injector);
    });

    injector
        .0
        .into_iter()
        .fold(OwnedHeaders::new(), |headers, (key, value)| {
            headers.insert(Header {
                key: &key,
                value: Some(&value),
            })
        })
}

fn remote_trace_context<M: Message>(message: &M) -> opentelemetry::Context {
    opentelemetry::global::get_text_map_propagator(|propagator| {
        message
            .headers()
            .map_or_else(opentelemetry::Context::new, |headers| {
                // Against an empty context: a malformed header must give
                // nothing, not whatever span is current on this thread.
                propagator.extract_with_context(
                    &opentelemetry::Context::new(),
                    &TraceHeaderExtractor(headers),
                )
            })
    })
}

/// The W3C trace context the message's producer sent in its headers, if any.
///
/// For a consumer that hands the record on without a span of its own, so
/// its next hop can continue the producer's trace.
pub fn record_trace_context<M: Message>(message: &M) -> Option<opentelemetry::Context> {
    let context = remote_trace_context(message);
    context.span().span_context().is_valid().then_some(context)
}

/// Creates a Kafka processing span parented to the message's propagated W3C context.
///
/// The caller should instrument the complete decode, handling, and marking future
/// with this span so the consumer operation represents all record processing.
pub fn consumer_span<M: Message>(message: &M, consumer_group: &'static str) -> tracing::Span {
    let span = tracing::info_span!(
        "kafka.process",
        otel.kind = "consumer",
        messaging.system = "kafka",
        messaging.operation.name = "process",
        messaging.operation.type = "process",
        messaging.consumer.group.name = consumer_group,
        messaging.destination.name = message.topic(),
        messaging.destination.partition.id = %message.partition(),
        messaging.kafka.offset = message.offset(),
        macro.event.id = tracing::field::Empty,
        macro.event.type = tracing::field::Empty,
        agent.session.id = tracing::field::Empty,
        otel.status_code = tracing::field::Empty,
        otel.status_description = tracing::field::Empty,
    );
    let parent = remote_trace_context(message);
    // Setting an empty context is intentional: headerless records must not
    // inherit an unrelated process- or task-lifetime ambient span.
    let _ = span.set_parent(parent);
    span
}

/// Marks a manually-created messaging span as failed.
pub fn record_span_error(span: &tracing::Span, error: &(impl std::fmt::Display + ?Sized)) {
    span.record("otel.status_code", "ERROR");
    span.record("otel.status_description", tracing::field::display(error));
}

/// Failure to construct an environment-specific Kafka consumer.
#[derive(Debug, thiserror::Error)]
pub enum KafkaConsumerError {
    /// Failed to create the unauthenticated local consumer.
    #[error("failed to create plaintext Kafka consumer")]
    Plaintext(#[source] KafkaError),
    /// Failed to create the TLS and MSK-IAM authenticated consumer.
    #[error("failed to create MSK IAM Kafka consumer")]
    MskIam(#[source] KafkaError),
}

/// Failure to construct an environment-specific Kafka producer.
#[derive(Debug, thiserror::Error)]
pub enum KafkaProducerError {
    /// Failed to create the unauthenticated local producer.
    #[error("failed to create plaintext Kafka producer")]
    Plaintext(#[source] KafkaError),
    /// Failed to create the TLS and MSK-IAM authenticated producer.
    #[error("failed to create MSK IAM Kafka producer")]
    MskIam(#[source] KafkaError),
}

/// Underlying Kafka consumer transport selected from the runtime environment.
struct ConsumerTransport(
    Either<
        StreamConsumer<StatisticsContext<DefaultConsumerContext>>,
        StreamConsumer<StatisticsContext<MskIamClientContext>>,
    >,
);

/// Underlying Kafka producer transport selected from the runtime environment.
#[derive(Clone)]
struct ProducerTransport(Either<FutureProducer, FutureProducer<MskIamClientContext>>);

/// Type-level name for a durable Kafka consumer group.
///
/// Defining group names on marker types keeps group identities centralized and
/// prevents consumers from passing arbitrary string group IDs at construction.
pub trait GroupName {
    /// Stable Kafka consumer group ID used for partition balancing and offsets.
    const GROUP_NAME: &'static str;

    /// Where the group starts on a partition it has no committed offset for.
    ///
    /// Partitions the group already committed on resume from that offset either
    /// way; this only decides the first read of a partition the group has never
    /// consumed, such as one of a topic newly added to its subscription.
    /// `Earliest` replays everything the topic still retains there; `Latest`
    /// starts at the next record published.
    const INITIAL_OFFSET: InitialOffset = InitialOffset::Earliest;

    /// How far ahead of the application the consumer fetches.
    ///
    /// A grouped consumer reads every assigned partition from one local queue,
    /// in the order fetches return, so a record on a quiet partition waits
    /// behind every record already fetched from a backlogged one, and a
    /// consumer behind on a topic holds the whole queue in memory.
    const PREFETCH: Prefetch = Prefetch::DEFAULT;
}

/// How many records a grouped consumer keeps fetched ahead of the application,
/// across all of its partitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prefetch {
    /// librdkafka's defaults: fetch until 100,000 records or 64 MiB are
    /// queued, up to 1 MiB per partition per fetch. Only for a consumer that
    /// measured it needs more throughput than [`Prefetch::DEFAULT`] gives.
    Unbounded,
    /// Fetch a partition again only once fewer than `records` are queued, at
    /// most `partition_bytes` from it per fetch, so the queue holds about
    /// `records` plus one fetch per partition. A record batch larger than
    /// `partition_bytes` is still fetched whole.
    Bounded {
        /// Queued records below which partitions are fetched again.
        records: u32,
        /// Most bytes one fetch takes from one partition.
        partition_bytes: u32,
    },
}

impl Prefetch {
    /// Every group's read-ahead unless it sets its own: a few hundred records,
    /// enough that a consumer handling records one at a time never waits on a
    /// fetch, and a few MiB at most however far behind it is.
    pub const DEFAULT: Self = Self::Bounded {
        records: 500,
        partition_bytes: 64 * 1024,
    };
}

/// Marker type for a consumer that does not subscribe or persist offsets.
///
/// librdkafka requires a configured `group.id` for its safe manual-assignment
/// API, so this mode uses a generated internal ID. It never exposes subscription
/// or commit operations and therefore does not create durable group state.
pub struct Ungrouped;

/// Starting position for a partition a consumer has no committed offset for:
/// every partition of an ungrouped consumer, and new partitions of a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitialOffset {
    /// Consume all currently retained records before continuing with new ones.
    Earliest,
    /// Consume only records published after the partition assignment begins.
    Latest,
}

/// Where an ungrouped consumer assigned from a point in time
/// ([`KafkaEventConsumer::assign_topics_since`]) starts on one partition:
/// the records from `start` to before `end` were published before the
/// assignment (none when they are equal).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartitionRange {
    /// The partition's topic.
    pub topic: String,
    /// The partition.
    pub partition: i32,
    /// The first record published at or after the requested time, or `end`
    /// when there is none.
    pub start: i64,
    /// The partition's end offset at assignment: the first record after it.
    pub end: i64,
}

/// Shared Kafka consumer with environment-aware transport and type-safe group behavior.
///
/// Consumers parameterized by a [`GroupName`] may subscribe and commit offsets.
/// [`Ungrouped`] consumers instead manually assign every partition of their
/// requested topics and cannot subscribe or commit.
pub struct KafkaEventConsumer<T> {
    consumer: ConsumerTransport,
    marker: PhantomData<T>,
}

/// Shared Kafka producer with environment-aware transport.
#[derive(Clone)]
pub struct KafkaEventProducer {
    producer: ProducerTransport,
}

fn base_config(brokers: &str) -> ClientConfig {
    let mut config = ClientConfig::new();
    config.set("bootstrap.servers", brokers);
    config
}

fn consumer_config(brokers: &str) -> ClientConfig {
    let mut config = base_config(brokers);
    config.set("enable.auto.commit", "false");
    // librdkafka reports an out-of-range offset reset only as a warning, and
    // rust-rdkafka starts from the `log` crate's level, which can be lower.
    if (config.log_level as i32) < (RDKafkaLogLevel::Warning as i32) {
        config.set_log_level(RDKafkaLogLevel::Warning);
    }
    config
}

fn producer_config(brokers: &str) -> ClientConfig {
    let mut config = base_config(brokers);
    config.set("message.timeout.ms", MESSAGE_TIMEOUT_MS);
    config
}

fn grouped_config<T: GroupName>(brokers: &str) -> ClientConfig {
    let mut config = consumer_config(brokers);
    config
        .set("group.id", T::GROUP_NAME)
        // Commit only what the application marked handled, on a timer and when
        // partitions are revoked or the consumer closes.
        .set("enable.auto.commit", "true")
        .set("auto.commit.interval.ms", COMMIT_INTERVAL_MS)
        .set("enable.auto.offset.store", "false")
        .set(
            "auto.offset.reset",
            match T::INITIAL_OFFSET {
                InitialOffset::Earliest => "earliest",
                InitialOffset::Latest => "latest",
            },
        );
    if let Prefetch::Bounded {
        records,
        partition_bytes,
    } = T::PREFETCH
    {
        config
            .set("queued.min.messages", records.to_string())
            .set("fetch.message.max.bytes", partition_bytes.to_string())
            .set("fetch.queue.backoff.ms", BOUNDED_FETCH_QUEUE_BACKOFF_MS);
    }
    config
}

fn ungrouped_config(brokers: &str) -> ClientConfig {
    let mut config = consumer_config(brokers);
    let group_id = format!("{UNGROUPED_GROUP_PREFIX}-{}", Uuid::new_v4());
    config
        .set("group.id", group_id)
        .set("enable.auto.offset.store", "false");
    config
}

fn create_consumer_from_env<T>(
    config: ClientConfig,
    observer: Option<ConsumerStatistics>,
) -> Result<KafkaEventConsumer<T>, KafkaConsumerError> {
    let consumer = match Environment::new_or_prod() {
        Environment::Local => Either::Left(
            config
                .create_with_context(StatisticsContext {
                    inner: DefaultConsumerContext,
                    observer,
                    offset_resets: statistics::offset_resets_counter(),
                    revoked: Revoked::default(),
                    unmarked: Unmarked::default(),
                })
                .map_err(KafkaConsumerError::Plaintext)?,
        ),
        Environment::Develop | Environment::Production => {
            let config = configure_sasl_iam(config);
            Either::Right(
                config
                    .create_with_context(StatisticsContext {
                        inner: MskIamClientContext::from_env(),
                        observer,
                        offset_resets: statistics::offset_resets_counter(),
                        revoked: Revoked::default(),
                        unmarked: Unmarked::default(),
                    })
                    .map_err(KafkaConsumerError::MskIam)?,
            )
        }
    };

    Ok(KafkaEventConsumer {
        consumer: ConsumerTransport(consumer),
        marker: PhantomData,
    })
}

fn create_producer_from_env(
    config: ClientConfig,
) -> Result<KafkaEventProducer, KafkaProducerError> {
    let producer = match Environment::new_or_prod() {
        Environment::Local => Either::Left(config.create().map_err(KafkaProducerError::Plaintext)?),
        Environment::Develop | Environment::Production => {
            let config = configure_sasl_iam(config);
            Either::Right(
                config
                    .create_with_context(MskIamClientContext::from_env())
                    .map_err(KafkaProducerError::MskIam)?,
            )
        }
    };

    Ok(KafkaEventProducer {
        producer: ProducerTransport(producer),
    })
}

/// Polls the consumer once with a no-op waker so OAUTHBEARER installs its
/// initial token before a synchronous broker request (metadata, list offsets)
/// needs a connection.
fn prime_oauth_token<C: ConsumerContext + 'static>(consumer: &StreamConsumer<C>) {
    let mut recv = std::pin::pin!(consumer.recv());
    let waker = std::task::Waker::noop();
    let mut context = std::task::Context::from_waker(waker);
    let _ = std::future::Future::poll(recv.as_mut(), &mut context);
}

fn build_assignment<C, T>(
    consumer: &T,
    topics: &[&str],
    offset: Offset,
    metadata_timeout: Duration,
) -> KafkaResult<TopicPartitionList>
where
    C: ConsumerContext,
    T: Consumer<C>,
{
    if topics.is_empty() {
        return Err(KafkaError::Subscription(
            "at least one topic is required for assignment".to_string(),
        ));
    }

    let mut assignment = TopicPartitionList::new();
    for topic in topics {
        let metadata = consumer.fetch_metadata(Some(topic), metadata_timeout)?;
        let topic_metadata = metadata
            .topics()
            .iter()
            .find(|metadata| metadata.name() == *topic)
            .ok_or_else(|| {
                KafkaError::Subscription(format!(
                    "metadata response did not include requested topic {topic}"
                ))
            })?;

        if let Some(error) = topic_metadata.error() {
            return Err(KafkaError::MetadataFetch(error.into()));
        }
        if topic_metadata.partitions().is_empty() {
            return Err(KafkaError::Subscription(format!(
                "requested topic {topic} has no partitions"
            )));
        }

        for partition in topic_metadata.partitions() {
            if let Some(error) = partition.error() {
                return Err(KafkaError::MetadataFetch(error.into()));
            }
            assignment.add_partition_offset(topic, partition.id(), offset)?;
        }
    }

    Ok(assignment)
}

/// Each partition's range from the offsets looked up at a time (`starts`)
/// and at the end (`ends`). A partition with no record since the time starts
/// at the end offset already looked up, not at a symbolic end resolved
/// later, so a record published in between is not skipped.
fn partition_ranges(
    starts: &TopicPartitionList,
    ends: &TopicPartitionList,
) -> KafkaResult<Vec<PartitionRange>> {
    let unknown =
        || KafkaError::OffsetFetch(rdkafka::types::RDKafkaErrorCode::UnknownTopicOrPartition);
    let mut ranges = Vec::new();
    for start in starts.elements() {
        start.error()?;
        let end = ends
            .find_partition(start.topic(), start.partition())
            .ok_or_else(unknown)?;
        end.error()?;
        let Offset::Offset(end) = end.offset() else {
            return Err(unknown());
        };
        let start_offset = match start.offset() {
            Offset::Offset(first) => first.min(end),
            _ => end,
        };
        ranges.push(PartitionRange {
            topic: start.topic().to_owned(),
            partition: start.partition(),
            start: start_offset,
            end,
        });
    }
    Ok(ranges)
}

/// An assignment at each partition's start.
fn range_assignment(ranges: &[PartitionRange]) -> KafkaResult<TopicPartitionList> {
    let mut assignment = TopicPartitionList::new();
    for range in ranges {
        assignment.add_partition_offset(
            &range.topic,
            range.partition,
            Offset::Offset(range.start),
        )?;
    }
    Ok(assignment)
}

impl KafkaEventProducer {
    /// Creates a producer, selecting plaintext or MSK IAM transport from the runtime environment.
    ///
    /// Producer creation is lazy: no broker connection or IAM token is created
    /// until a message is sent.
    pub fn from_env(brokers: &str) -> Result<Self, KafkaProducerError> {
        create_producer_from_env(producer_config(brokers))
    }

    /// Sends a keyed payload to `topic` and waits for delivery confirmation.
    /// `event_type`, the payload's event type, is recorded on the publish span.
    #[tracing::instrument(
        name = "kafka.publish",
        err,
        skip(self, event_type, payload),
        fields(
            otel.kind = "producer",
            messaging.system = "kafka",
            messaging.operation.name = "publish",
            messaging.operation.type = "send",
            messaging.destination.name = topic,
            macro.event.type = event_type,
        )
    )]
    pub async fn send(
        &self,
        topic: &str,
        key: &str,
        event_type: Option<&str>,
        payload: &[u8],
    ) -> KafkaResult<()> {
        let record = FutureRecord::to(topic)
            .key(key)
            .payload(payload)
            .headers(current_trace_headers());
        either::for_both!(&self.producer.0, producer => producer.send(record, SEND_TIMEOUT).await)
            .map(|_| ())
            .map_err(|(error, _)| error)
    }
}

impl<T> KafkaEventConsumer<T> {
    /// Receives the next Kafka message.
    ///
    /// `StreamConsumer::recv` is cancel-safe and may be used in `tokio::select!`.
    pub async fn recv(&self) -> KafkaResult<BorrowedMessage<'_>> {
        either::for_both!(&self.consumer.0, consumer => consumer.recv().await)
    }

    /// Pauses the partition containing `message`.
    ///
    /// Grouped consumers can use this to prevent a later cumulative commit
    /// from advancing past a failed record. Ungrouped consumers can use it to
    /// stop additional delivery from a failed partition.
    pub fn pause_message_partition(&self, message: &BorrowedMessage<'_>) -> KafkaResult<()> {
        let mut partitions = TopicPartitionList::new();
        partitions.add_partition(message.topic(), message.partition());
        either::for_both!(&self.consumer.0, consumer => consumer.pause(&partitions))
    }

    /// The application's position on each assigned partition: one past the
    /// last record [`Self::recv`] returned there, or [`Offset::Invalid`] before
    /// the first. Read from the client's own state without a broker request, so
    /// it answers while the application has stopped receiving.
    pub fn position(&self) -> KafkaResult<TopicPartitionList> {
        either::for_both!(&self.consumer.0, consumer => consumer.position())
    }

    /// The low and high watermarks of `partition` as of the client's last fetch
    /// from it, without a broker request: librdkafka's fetcher updates them in
    /// the background, so they answer while the application has stopped
    /// receiving, unlike statistics callbacks. A watermark not fetched yet is
    /// negative ([`Offset::Invalid`]'s raw value).
    pub fn cached_watermarks(&self, topic: &str, partition: i32) -> KafkaResult<(i64, i64)> {
        let topic = std::ffi::CString::new(topic).map_err(|_| {
            KafkaError::MetadataFetch(rdkafka::types::RDKafkaErrorCode::InvalidArgument)
        })?;
        let client =
            either::for_both!(&self.consumer.0, consumer => consumer.client().native_ptr());
        let (mut low, mut high) = (-1, -1);
        // SAFETY: `client` stays valid while `self` owns the consumer, `topic`
        // is a NUL-terminated string that outlives the call, and librdkafka only
        // writes the two offsets, which outlive the call too.
        let error = unsafe {
            rdkafka::bindings::rd_kafka_get_watermark_offsets(
                client,
                topic.as_ptr(),
                partition,
                &raw mut low,
                &raw mut high,
            )
        };
        match rdkafka::types::RDKafkaErrorCode::from(error) {
            rdkafka::types::RDKafkaErrorCode::NoError => Ok((low, high)),
            code => Err(KafkaError::MetadataFetch(code)),
        }
    }
}

/// A list of `topic`'s `partition` at `next_offset`.
fn one_position(topic: &str, partition: i32, next_offset: i64) -> KafkaResult<TopicPartitionList> {
    let mut position = TopicPartitionList::with_capacity(1);
    position.add_partition_offset(topic, partition, Offset::Offset(next_offset))?;
    Ok(position)
}

/// Logs a mark the client refused, and says whether it was stored. A
/// partition this member no longer owns is expected after a rebalance, and its
/// new owner reads the records again.
fn log_unmarked(stored: KafkaResult<()>, topic: &str, partition: i32, next_offset: i64) -> bool {
    match stored {
        Ok(()) => true,
        Err(KafkaError::StoreOffset(rdkafka::types::RDKafkaErrorCode::State)) => {
            tracing::debug!(
                topic,
                partition,
                next_offset,
                "not marking a Kafka partition this member no longer owns"
            );
            false
        }
        Err(error) => {
            tracing::warn!(
                error = ?error,
                topic,
                partition,
                next_offset,
                "could not mark Kafka records handled"
            );
            false
        }
    }
}

impl<T: GroupName> KafkaEventConsumer<T> {
    /// Creates a named-group consumer, selecting plaintext or MSK IAM transport
    /// from the runtime environment.
    pub fn from_env(brokers: &str) -> Result<Self, KafkaConsumerError> {
        create_consumer_from_env(grouped_config::<T>(brokers), None)
    }

    /// Subscribes the consumer to exactly the provided topics.
    pub fn subscribe(&self, topics: &[&str]) -> KafkaResult<()> {
        either::for_both!(&self.consumer.0, consumer => consumer.subscribe(topics))
    }

    /// Marks `message` handled: its partition's next offset is stored in
    /// memory, and the client commits it about a second later (not while the
    /// group rebalances or its coordinator doesn't answer), when a rebalance
    /// revokes the partition, or when the consumer is dropped. A partition's
    /// first mark since it was assigned is committed at once
    /// ([`Self::commit_first_mark`]).
    ///
    /// A mark covers every earlier record of its partition. Mark each
    /// partition's records in the order received, never one after a later
    /// one: a mark that moves back can be committed, moving the group back,
    /// and closing the consumer hung after one in tests. A partition this
    /// member no longer owns cannot be marked: its new owner reads the record
    /// again (unless a `Latest` group has no committed offset there yet, when
    /// it starts at the partition's end), so the failure is only logged.
    /// Returns whether the mark was stored, for a consumer that keeps its own
    /// record of what it marked.
    pub fn mark_handled(&self, message: &BorrowedMessage<'_>) -> bool {
        let assignment = self.latest_assignment();
        let stored = either::for_both!(&self.consumer.0, consumer => consumer.store_offset_from_message(message));
        let (topic, partition, next_offset) =
            (message.topic(), message.partition(), message.offset() + 1);
        let marked = log_unmarked(stored, topic, partition, next_offset);
        if marked {
            self.commit_first_mark(topic, partition, next_offset, assignment);
        }
        marked
    }

    /// Marks every record of `topic`'s `partition` before `next_offset`
    /// handled, for a consumer that finishes records out of order and tracks
    /// which ones itself. The same rules as [`Self::mark_handled`] apply:
    /// never mark a partition lower than this member marked it since it was
    /// last assigned it ([`Self::take_revoked`]), nor from records received
    /// before it was lost. Returns whether the mark was stored.
    pub fn mark_position(&self, topic: &str, partition: i32, next_offset: i64) -> bool {
        // `store_offsets` stores the next offset as given, so offset 0 (nothing
        // handled yet on a new partition) can be marked too; `store_offset`
        // takes the last handled one and can't.
        let assignment = self.latest_assignment();
        let stored = one_position(topic, partition, next_offset).and_then(|position| {
            either::for_both!(
                &self.consumer.0,
                consumer => consumer.store_offsets(&position)
            )
        });
        let marked = log_unmarked(stored, topic, partition, next_offset);
        if marked {
            self.commit_first_mark(topic, partition, next_offset, assignment);
        }
        marked
    }

    /// The latest assignment, read before storing a mark, so a mark stored
    /// before a partition's assignment is not taken for its first.
    fn latest_assignment(&self) -> u64 {
        either::for_both!(&self.consumer.0, consumer => consumer.context().unmarked.latest())
    }

    /// When this is a partition's first mark since it was assigned, commits
    /// the client's marks at once, as the timer would, without waiting for
    /// the broker. On a partition the group has no committed offset for, a
    /// member killed before the timer's first commit would leave none, and a
    /// `Latest` group would resume at the partition's end, skipping what this
    /// member hadn't reached; now the window closes once this commit lands,
    /// usually within a round trip. It is tried once per assignment: if the broker refuses it, later marks
    /// wait for the next commit, unlike committing each record. It commits
    /// what the client holds, never an offset given here: a revocation
    /// forgets a lost partition's marks, so a mark from before a loss can't be
    /// committed. Like the timer's, a commit the coordinator asks to retry can
    /// land after a later one and move the group back, so its records are read
    /// again; this adds one such commit per partition per assignment. The
    /// context logs a commit the broker refuses, and the timer commits the
    /// marks later.
    fn commit_first_mark(&self, topic: &str, partition: i32, next_offset: i64, assignment: u64) {
        let first = either::for_both!(
            &self.consumer.0,
            consumer => consumer.context().unmarked.first_mark(topic, partition, assignment)
        );
        if !first {
            return;
        }
        let committed = either::for_both!(
            &self.consumer.0,
            consumer => consumer.commit_consumer_state(CommitMode::Async)
        );
        if let Err(error) = committed {
            tracing::warn!(
                error = ?error,
                topic,
                partition,
                next_offset,
                "could not commit a Kafka partition's first mark"
            );
        }
    }

    /// Commits `message` handled now, waiting for the broker to accept it.
    ///
    /// For a consumer whose replay of a handled record would be seen, such as
    /// one starting agent work it cannot deduplicate: a member killed without
    /// closing replays nothing it committed. It costs a broker round trip per
    /// record, so every other consumer uses [`Self::mark_handled`].
    pub fn commit_handled(&self, message: &BorrowedMessage<'_>) -> KafkaResult<()> {
        either::for_both!(
            &self.consumer.0,
            consumer => consumer.commit_message(message, CommitMode::Sync)
        )
    }

    /// The partitions currently assigned to this group member.
    pub fn assignment(&self) -> KafkaResult<TopicPartitionList> {
        either::for_both!(&self.consumer.0, consumer => consumer.assignment())
    }

    /// The partitions this member lost since the last call, as `(topic,
    /// partition)`. The client forgets a lost partition's marks, and whoever
    /// is assigned it next, this member included, reads from the group's
    /// committed offset. A consumer that keeps its own record of a
    /// partition's marks or unfinished records forgets the partition's here.
    /// Rebalances run inside [`Self::recv`], so call it after each receive.
    pub fn take_revoked(&self) -> Vec<(String, i32)> {
        either::for_both!(&self.consumer.0, consumer => consumer.context().revoked.take())
    }
}

impl KafkaEventConsumer<Ungrouped> {
    /// Creates an ungrouped consumer, selecting plaintext or MSK IAM transport
    /// from the runtime environment.
    ///
    /// Call [`Self::assign_topics`] before receiving messages.
    pub fn from_env(brokers: &str) -> Result<Self, KafkaConsumerError> {
        create_consumer_from_env(ungrouped_config(brokers), None)
    }

    /// Creates an independent consumer with statistics sampled every ten seconds.
    /// The observer does not join a group, store offsets, or issue broker calls.
    pub fn from_env_with_statistics(
        brokers: &str,
        observer: ConsumerStatistics,
    ) -> Result<Self, KafkaConsumerError> {
        let mut config = ungrouped_config(brokers);
        config.set("statistics.interval.ms", "10000");
        create_consumer_from_env(config, Some(observer))
    }

    /// Manually assigns every current partition of `topics` at its first
    /// record published at or after `since_ms` (Unix milliseconds), or at its
    /// end offset when it has none, and returns where each starts and its end
    /// offset at assignment.
    ///
    /// Like [`Self::assign_topics`] it joins no group and persists nothing.
    pub fn assign_topics_since(
        &self,
        topics: &[&str],
        since_ms: i64,
        metadata_timeout: Duration,
    ) -> KafkaResult<Vec<PartitionRange>> {
        either::for_both!(&self.consumer.0, consumer => {
            prime_oauth_token(consumer);
            let at_time =
                build_assignment(consumer, topics, Offset::Offset(since_ms), metadata_timeout)?;
            // A timestamp of -1 (`Offset::End`) asks for each end offset.
            let mut at_end = TopicPartitionList::new();
            for element in at_time.elements() {
                at_end.add_partition_offset(element.topic(), element.partition(), Offset::End)?;
            }
            let starts = consumer.offsets_for_times(at_time, metadata_timeout)?;
            let ends = consumer.offsets_for_times(at_end, metadata_timeout)?;
            let ranges = partition_ranges(&starts, &ends)?;
            consumer.assign(&range_assignment(&ranges)?)?;
            Ok(ranges)
        })
    }

    /// Manually assigns every current partition of `topics` at the offset
    /// `position` gives for it (the next record to read), or at its end when
    /// it gives none, as a partition added since.
    ///
    /// Like [`Self::assign_topics`] it joins no group and persists nothing.
    pub fn assign_topics_at(
        &self,
        topics: &[&str],
        position: impl Fn(&str, i32) -> Option<i64>,
        metadata_timeout: Duration,
    ) -> KafkaResult<()> {
        either::for_both!(&self.consumer.0, consumer => {
            prime_oauth_token(consumer);
            let mut assignment = build_assignment(consumer, topics, Offset::End, metadata_timeout)?;
            let positioned: Vec<(String, i32, i64)> = assignment
                .elements()
                .iter()
                .filter_map(|element| {
                    position(element.topic(), element.partition())
                        .map(|offset| (element.topic().to_owned(), element.partition(), offset))
                })
                .collect();
            for (topic, partition, offset) in positioned {
                assignment.set_partition_offset(&topic, partition, Offset::Offset(offset))?;
            }
            consumer.assign(&assignment)
        })
    }

    /// Manually assigns every current partition of `topics` at `initial_offset`.
    ///
    /// Manual assignment does not join a consumer group, persist offsets, or
    /// automatically discover partitions added after this call. Reconnect to
    /// discover partition-count changes.
    pub fn assign_topics(
        &self,
        topics: &[&str],
        initial_offset: InitialOffset,
        metadata_timeout: Duration,
    ) -> KafkaResult<()> {
        either::for_both!(&self.consumer.0, consumer => {
            prime_oauth_token(consumer);
            let offset = match initial_offset {
                InitialOffset::Earliest => Offset::Beginning,
                InitialOffset::Latest => Offset::End,
            };
            let assignment = build_assignment(consumer, topics, offset, metadata_timeout)?;
            consumer.assign(&assignment)
        })
    }
}
