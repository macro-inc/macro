use super::*;
use rdkafka::mocking::MockCluster;
use rdkafka::producer::FutureRecord;

struct TestConsumerGroup;

impl GroupName for TestConsumerGroup {
    const GROUP_NAME: &'static str = "consumer-group";
}

struct LatestConsumerGroup;

impl GroupName for LatestConsumerGroup {
    const GROUP_NAME: &'static str = "latest-group";
    const INITIAL_OFFSET: InitialOffset = InitialOffset::Latest;
}

#[test]
fn grouped_config_starts_new_partitions_where_the_group_asks() {
    let config = grouped_config::<LatestConsumerGroup>("broker:9092");

    assert_eq!(config.get("group.id"), Some("latest-group"));
    assert_eq!(config.get("auto.offset.reset"), Some("latest"));
}

#[test]
fn consumers_log_at_least_warnings_so_offset_resets_reach_their_context() {
    let config = consumer_config("broker:9092");

    assert!(config.log_level as i32 >= RDKafkaLogLevel::Warning as i32);
}

#[test]
fn producer_config_uses_brokers_and_message_timeout() {
    let config = producer_config("broker-a:9092,broker-b:9092");

    assert_eq!(
        config.get("bootstrap.servers"),
        Some("broker-a:9092,broker-b:9092")
    );
    assert_eq!(config.get("message.timeout.ms"), Some(MESSAGE_TIMEOUT_MS));
    assert_eq!(config.get("enable.auto.commit"), None);
}

#[test]
fn grouped_config_uses_named_group_manual_commits_and_earliest_offsets() {
    let config = grouped_config::<TestConsumerGroup>("broker-a:9092,broker-b:9092");

    assert_eq!(
        config.get("bootstrap.servers"),
        Some("broker-a:9092,broker-b:9092")
    );
    assert_eq!(config.get("group.id"), Some("consumer-group"));
    assert_eq!(config.get("auto.offset.reset"), Some("earliest"));
}

#[test]
fn grouped_config_commits_only_marked_offsets_on_a_timer() {
    let config = grouped_config::<TestConsumerGroup>("broker:9092");

    assert_eq!(config.get("enable.auto.commit"), Some("true"));
    assert_eq!(
        config.get("auto.commit.interval.ms"),
        Some(COMMIT_INTERVAL_MS)
    );
    assert_eq!(config.get("enable.auto.offset.store"), Some("false"));
}

#[test]
fn grouped_config_bounds_prefetch_unless_the_group_opts_out() {
    struct UnboundedGroup;
    impl GroupName for UnboundedGroup {
        const GROUP_NAME: &'static str = "unbounded-group";
        const PREFETCH: Prefetch = Prefetch::Unbounded;
    }

    let bounded = grouped_config::<TestConsumerGroup>("broker:9092");
    let unbounded = grouped_config::<UnboundedGroup>("broker:9092");

    assert_eq!(bounded.get("queued.min.messages"), Some("500"));
    assert_eq!(bounded.get("fetch.message.max.bytes"), Some("65536"));
    assert_eq!(unbounded.get("queued.min.messages"), None);
    assert_eq!(unbounded.get("fetch.message.max.bytes"), None);
}

#[test]
fn ungrouped_config_uses_unique_internal_groups_without_offset_storage() {
    let first = ungrouped_config("broker:9092");
    let second = ungrouped_config("broker:9092");
    let first_group = first.get("group.id").unwrap();
    let second_group = second.get("group.id").unwrap();

    assert!(first_group.starts_with(UNGROUPED_GROUP_PREFIX));
    assert!(second_group.starts_with(UNGROUPED_GROUP_PREFIX));
    assert_ne!(first_group, second_group);
    assert_eq!(first.get("enable.auto.commit"), Some("false"));
    assert_eq!(first.get("enable.auto.offset.store"), Some("false"));
    assert_eq!(first.get("auto.offset.reset"), None);
}

struct BoundedPrefetchGroup;

impl GroupName for BoundedPrefetchGroup {
    const GROUP_NAME: &'static str = "bounded-prefetch-group";
    const PREFETCH: Prefetch = Prefetch::Bounded {
        records: 10,
        partition_bytes: 8 * 1024,
    };
}

#[tokio::test]
async fn bounded_prefetch_keeps_a_quiet_partition_close_behind_a_backlog() {
    let cluster = MockCluster::new(1).expect("mock cluster");
    cluster
        .create_topic("backlog", 1, 1)
        .expect("backlog topic");
    cluster.create_topic("quiet", 1, 1).expect("quiet topic");
    let producer: FutureProducer = ClientConfig::new()
        .set("bootstrap.servers", cluster.bootstrap_servers())
        .set("batch.num.messages", "10")
        .create()
        .expect("producer");
    let deliveries: Vec<_> = (0..2_000)
        .map(|_| {
            producer
                .send_result(FutureRecord::<(), _>::to("backlog").payload("backlog"))
                .expect("enqueue backlog record")
        })
        .collect();
    for delivery in deliveries {
        delivery
            .await
            .expect("delivery report")
            .expect("publish backlog record");
    }

    let consumer: StreamConsumer =
        grouped_config::<BoundedPrefetchGroup>(&cluster.bootstrap_servers())
            .create()
            .expect("consumer");
    let mut assignment = TopicPartitionList::new();
    assignment
        .add_partition_offset("backlog", 0, Offset::Beginning)
        .expect("backlog assignment");
    assignment
        .add_partition_offset("quiet", 0, Offset::Beginning)
        .expect("quiet assignment");
    consumer.assign(&assignment).expect("assign");

    // The quiet record is published once 50 backlog records have arrived. By
    // then librdkafka's defaults have fetched most of the backlog ahead of it,
    // so it arrives soon after only if the consumer stopped fetching early.
    let mut backlog_received = 0;
    loop {
        let message = tokio::time::timeout(Duration::from_secs(10), consumer.recv())
            .await
            .expect("receive deadline")
            .expect("message");
        if message.topic() == "quiet" {
            break;
        }
        backlog_received += 1;
        if backlog_received == 50 {
            producer
                .send(
                    FutureRecord::<(), _>::to("quiet").payload("quiet"),
                    SEND_TIMEOUT,
                )
                .await
                .expect("publish quiet record");
        }
    }

    assert!(
        backlog_received < 500,
        "{backlog_received} backlog records arrived before the quiet record"
    );
}

#[tokio::test]
async fn position_and_cached_watermarks_show_records_not_yet_received() {
    use rdkafka::mocking::MockCluster;
    use rdkafka::producer::{FutureProducer, FutureRecord};

    let cluster = MockCluster::new(1).expect("mock broker");
    cluster.create_topic("position-test", 1, 1).expect("topic");
    let producer: FutureProducer = ClientConfig::new()
        .set("bootstrap.servers", cluster.bootstrap_servers())
        .create()
        .expect("producer");
    for _ in 0..3 {
        producer
            .send(
                FutureRecord::to("position-test")
                    .key("key")
                    .payload("payload"),
                Duration::from_secs(5),
            )
            .await
            .expect("publish");
    }
    let consumer: StreamConsumer<_> =
        grouped_config::<TestConsumerGroup>(&cluster.bootstrap_servers())
            .create_with_context(StatisticsContext {
                inner: DefaultConsumerContext,
                observer: None,
                offset_resets: statistics::offset_resets_counter(),
                revoked: Revoked::default(),
                unmarked: Unmarked::default(),
            })
            .expect("consumer");
    let mut assignment = TopicPartitionList::new();
    assignment
        .add_partition_offset("position-test", 0, Offset::Beginning)
        .expect("assignment");
    consumer.assign(&assignment).expect("manual assignment");
    let consumer = KafkaEventConsumer::<TestConsumerGroup> {
        consumer: ConsumerTransport(Either::Left(consumer)),
        marker: PhantomData,
    };

    let before = consumer.position().expect("position");
    assert_eq!(
        before
            .find_partition("position-test", 0)
            .map(|partition| partition.offset()),
        Some(Offset::Invalid),
        "nothing received yet"
    );
    drop(
        tokio::time::timeout(Duration::from_secs(5), consumer.recv())
            .await
            .expect("receive deadline")
            .expect("message"),
    );

    let after = consumer.position().expect("position");
    assert_eq!(
        after
            .find_partition("position-test", 0)
            .map(|partition| partition.offset()),
        Some(Offset::Offset(1))
    );
    let (_, high) = consumer
        .cached_watermarks("position-test", 0)
        .expect("watermarks");
    assert_eq!(high, 3, "two fetched records are still unreceived");
}

/// Records the librdkafka log lines a consumer forwards to its inner context,
/// and signals the first offset reset.
#[derive(Default)]
struct LogRecorder {
    lines: std::sync::Mutex<Vec<(String, String)>>,
    reset: tokio::sync::Notify,
}

impl rdkafka::client::ClientContext for LogRecorder {
    fn log(&self, _level: rdkafka::config::RDKafkaLogLevel, facility: &str, message: &str) {
        self.lines
            .lock()
            .expect("log lock")
            .push((facility.to_owned(), message.to_owned()));
        if facility == "OFFSET" {
            self.reset.notify_one();
        }
    }
}

impl ConsumerContext for LogRecorder {}

#[tokio::test]
async fn a_position_past_the_log_is_reset_and_counted() {
    use opentelemetry::metrics::MeterProvider as _;
    use opentelemetry_sdk::metrics::{
        InMemoryMetricExporter, SdkMeterProvider,
        data::{AggregatedMetrics, MetricData},
    };
    use rdkafka::mocking::MockCluster;
    use rdkafka::producer::{FutureProducer, FutureRecord};

    let cluster = MockCluster::new(1).expect("mock broker");
    cluster.create_topic("reset-test", 1, 1).expect("topic");
    let producer: FutureProducer = ClientConfig::new()
        .set("bootstrap.servers", cluster.bootstrap_servers())
        .create()
        .expect("producer");
    producer
        .send(
            FutureRecord::to("reset-test").key("key").payload("payload"),
            Duration::from_secs(5),
        )
        .await
        .expect("publish");
    let exporter = InMemoryMetricExporter::default();
    let provider = SdkMeterProvider::builder()
        .with_periodic_exporter(exporter.clone())
        .build();
    let consumer: StreamConsumer<_> =
        grouped_config::<TestConsumerGroup>(&cluster.bootstrap_servers())
            .create_with_context(StatisticsContext {
                inner: LogRecorder::default(),
                observer: None,
                offset_resets: provider
                    .meter("test")
                    .u64_counter("kafka.consumer.offset_resets")
                    .build(),
                revoked: Revoked::default(),
                unmarked: Unmarked::default(),
            })
            .expect("consumer");
    let mut assignment = TopicPartitionList::new();
    assignment
        .add_partition_offset("reset-test", 0, Offset::Offset(1_000))
        .expect("assignment");
    consumer.assign(&assignment).expect("manual assignment");

    // The fetch at 1000 fails out of range and librdkafka resets the
    // partition; receiving serves the log callback that counts it.
    let recorder = &consumer.context().inner;
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            tokio::select! {
                () = recorder.reset.notified() => break,
                _ = consumer.recv() => {}
            }
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "no offset reset was logged: {:?}",
            recorder.lines.lock().expect("log lock")
        )
    });

    provider.force_flush().expect("metrics flush");
    let counted: u64 = exporter
        .get_finished_metrics()
        .expect("exported metrics")
        .iter()
        .flat_map(|resource| resource.scope_metrics())
        .flat_map(|scope| scope.metrics())
        .filter(|metric| metric.name() == "kafka.consumer.offset_resets")
        .filter_map(|metric| match metric.data() {
            AggregatedMetrics::U64(MetricData::Sum(sum)) => {
                Some(sum.data_points().map(|point| point.value()).sum::<u64>())
            }
            _ => None,
        })
        .sum();
    assert_eq!(counted, 1);
    assert!(
        recorder
            .lines
            .lock()
            .expect("log lock")
            .iter()
            .any(|(facility, message)| facility == "OFFSET"
                && message.contains("reset-test [0]: offset reset")),
        "the warning still reaches the inner context"
    );
}

#[test]
fn a_record_hands_on_its_producers_trace_context_and_drops_a_malformed_one() {
    use opentelemetry::trace::TraceContextExt as _;
    use rdkafka::message::{OwnedMessage, Timestamp};

    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let record = |headers: Option<OwnedHeaders>| {
        OwnedMessage::new(
            None,
            None,
            "macro.messages".to_string(),
            Timestamp::NotAvailable,
            0,
            0,
            headers,
        )
    };
    let traceparent = |value: &str| {
        Some(OwnedHeaders::new().insert(Header {
            key: "traceparent",
            value: Some(value),
        }))
    };

    let context = record_trace_context(&record(traceparent(
        "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01",
    )))
    .expect("a valid context");
    let span = context.span();
    let parent = span.span_context();
    assert_eq!(
        parent.trace_id().to_string(),
        "0af7651916cd43dd8448eb211c80319c"
    );
    assert_eq!(parent.span_id().to_string(), "b7ad6b7169203331");
    assert!(record_trace_context(&record(traceparent("not-a-trace"))).is_none());
    assert!(record_trace_context(&record(None)).is_none());

    // A span current on this thread is not the producer's: a malformed
    // header still gives nothing.
    let ambient = opentelemetry::Context::new().with_remote_span_context(
        opentelemetry::trace::SpanContext::new(
            opentelemetry::trace::TraceId::from_hex("4bf92f3577b34da6a3ce929d0e0e4736").unwrap(),
            opentelemetry::trace::SpanId::from_hex("00f067aa0ba902b7").unwrap(),
            opentelemetry::trace::TraceFlags::SAMPLED,
            true,
            opentelemetry::trace::TraceState::default(),
        ),
    );
    let _attached = ambient.attach();
    assert!(record_trace_context(&record(traceparent("not-a-trace"))).is_none());
}

#[test]
fn a_partition_with_nothing_since_the_time_starts_at_its_looked_up_end() {
    let mut starts = TopicPartitionList::new();
    let mut ends = TopicPartitionList::new();
    for (partition, start, end) in [
        (0, Offset::Offset(3), Offset::Offset(7)),
        // Nothing published since the time.
        (1, Offset::End, Offset::Offset(5)),
    ] {
        starts
            .add_partition_offset("since-test", partition, start)
            .expect("start");
        ends.add_partition_offset("since-test", partition, end)
            .expect("end");
    }

    let ranges = partition_ranges(&starts, &ends).expect("ranges");

    let range = |partition, start, end| PartitionRange {
        topic: "since-test".to_owned(),
        partition,
        start,
        end,
    };
    assert_eq!(ranges, vec![range(0, 3, 7), range(1, 5, 5)]);
    let assignment = range_assignment(&ranges).expect("assignment");
    assert_eq!(
        assignment
            .find_partition("since-test", 1)
            .map(|partition| partition.offset()),
        Some(Offset::Offset(5)),
        "never a symbolic end, resolved after records were published"
    );
}

#[tokio::test]
async fn assigning_since_a_time_or_at_positions_reads_on_from_there() {
    use rdkafka::producer::FutureProducer;

    let cluster = MockCluster::new(1).expect("mock broker");
    cluster.create_topic("since-test", 2, 1).expect("topic");
    let producer: FutureProducer = ClientConfig::new()
        .set("bootstrap.servers", cluster.bootstrap_servers())
        .create()
        .expect("producer");
    let publish = |payload: &'static str| {
        producer.send(
            FutureRecord::to("since-test")
                .partition(0)
                .key("key")
                .payload(payload),
            Duration::from_secs(5),
        )
    };
    let consumer = || KafkaEventConsumer::<Ungrouped> {
        consumer: ConsumerTransport(Either::Left(
            ungrouped_config(&cluster.bootstrap_servers())
                .create_with_context(StatisticsContext {
                    inner: DefaultConsumerContext,
                    observer: None,
                    offset_resets: statistics::offset_resets_counter(),
                    revoked: Revoked::default(),
                    unmarked: Unmarked::default(),
                })
                .expect("consumer"),
        )),
        marker: PhantomData,
    };
    publish("first").await.expect("publish");
    publish("second").await.expect("publish");

    // The mock broker has no lookup by time and answers "nothing since" for
    // every partition, so each starts at its end offset.
    let since = consumer();
    let ranges = since
        .assign_topics_since(&["since-test"], 0, Duration::from_secs(5))
        .expect("assignment");
    let ends: Vec<_> = ranges
        .iter()
        .map(|range| (range.partition, range.start, range.end))
        .collect();
    assert_eq!(ends, vec![(0, 2, 2), (1, 0, 0)]);
    publish("third").await.expect("publish");
    let message = tokio::time::timeout(Duration::from_secs(10), since.recv())
        .await
        .expect("receive deadline")
        .expect("message");
    assert_eq!(message.payload(), Some(b"third".as_slice()));
    drop(message);

    // A restart resumes where the last run left off.
    let restarted = consumer();
    restarted
        .assign_topics_at(
            &["since-test"],
            |_, partition| (partition == 0).then_some(1),
            Duration::from_secs(5),
        )
        .expect("assignment");
    let message = tokio::time::timeout(Duration::from_secs(10), restarted.recv())
        .await
        .expect("receive deadline")
        .expect("message");
    assert_eq!(message.payload(), Some(b"second".as_slice()));
}

const MARK_TIMEOUT: Duration = Duration::from_secs(30);

/// Publishes `count` records to each of `topic`'s `partitions`.
async fn publish(
    cluster: &MockCluster<'_, rdkafka::producer::DefaultProducerContext>,
    topic: &str,
    partitions: i32,
    count: usize,
) {
    let producer: FutureProducer = ClientConfig::new()
        .set("bootstrap.servers", cluster.bootstrap_servers())
        .create()
        .expect("producer");
    for partition in 0..partitions {
        for _ in 0..count {
            producer
                .send(
                    FutureRecord::<(), _>::to(topic)
                        .partition(partition)
                        .payload("payload"),
                    SEND_TIMEOUT,
                )
                .await
                .expect("publish");
        }
    }
}

/// A grouped consumer of `group` on the mock cluster whose timer commits
/// every `commit_interval_ms`.
fn group_member(
    brokers: &str,
    group: &str,
    commit_interval_ms: &str,
) -> KafkaEventConsumer<TestConsumerGroup> {
    let mut config = grouped_config::<TestConsumerGroup>(brokers);
    config
        .set("group.id", group)
        .set("auto.commit.interval.ms", commit_interval_ms)
        .set("session.timeout.ms", "6000")
        .set("heartbeat.interval.ms", "500");
    let consumer = config
        .create_with_context(StatisticsContext {
            inner: DefaultConsumerContext,
            observer: None,
            offset_resets: statistics::offset_resets_counter(),
            revoked: Revoked::default(),
            unmarked: Unmarked::default(),
        })
        .expect("consumer");
    KafkaEventConsumer {
        consumer: ConsumerTransport(Either::Left(consumer)),
        marker: PhantomData,
    }
}

/// The group's committed offset on each of `topic`'s `partitions`, read by a
/// client that does not join the group.
fn committed(brokers: &str, group: &str, topic: &str, partitions: i32) -> Vec<Offset> {
    let reader: StreamConsumer = consumer_config(brokers)
        .set("group.id", group)
        .create()
        .expect("reader");
    let mut wanted = TopicPartitionList::new();
    for partition in 0..partitions {
        wanted.add_partition(topic, partition);
    }
    reader
        .committed_offsets(wanted, Duration::from_secs(10))
        .expect("committed offsets")
        .elements()
        .iter()
        .map(|partition| partition.offset())
        .collect()
}

/// The group's committed offset on each of `topic`'s `partitions`, read by
/// `member` itself, so after the commits it sent before.
fn committed_by(
    member: &KafkaEventConsumer<TestConsumerGroup>,
    topic: &str,
    partitions: i32,
) -> Vec<Offset> {
    let mut wanted = TopicPartitionList::new();
    for partition in 0..partitions {
        wanted.add_partition(topic, partition);
    }
    either::for_both!(
        &member.consumer.0,
        consumer => consumer.committed_offsets(wanted, Duration::from_secs(10))
    )
    .expect("committed offsets")
    .elements()
    .iter()
    .map(|partition| partition.offset())
    .collect()
}

/// Receives the next record, or panics after [`MARK_TIMEOUT`].
async fn next(consumer: &KafkaEventConsumer<TestConsumerGroup>) -> BorrowedMessage<'_> {
    tokio::time::timeout(MARK_TIMEOUT, consumer.recv())
        .await
        .expect("receive deadline")
        .expect("message")
}

/// Signals each successful commit's offsets.
struct CommitSignal(tokio::sync::mpsc::UnboundedSender<Vec<Offset>>);

impl rdkafka::client::ClientContext for CommitSignal {}

impl ConsumerContext for CommitSignal {
    fn commit_callback(&self, result: KafkaResult<()>, offsets: &TopicPartitionList) {
        if result.is_ok() {
            let _ = self.0.send(
                offsets
                    .elements()
                    .iter()
                    .map(|partition| partition.offset())
                    .collect(),
            );
        }
    }
}

#[tokio::test]
async fn the_timer_commits_marked_records_only() {
    let cluster = MockCluster::new(1).expect("mock cluster");
    cluster.create_topic("timer", 1, 1).expect("topic");
    publish(&cluster, "timer", 1, 5).await;
    let (commits, mut committed) = tokio::sync::mpsc::unbounded_channel();
    let consumer: StreamConsumer<CommitSignal> =
        grouped_config::<TestConsumerGroup>(&cluster.bootstrap_servers())
            .set("auto.commit.interval.ms", "100")
            .create_with_context(CommitSignal(commits))
            .expect("consumer");
    consumer.subscribe(&["timer"]).expect("subscribe");
    for offset in 0..5 {
        let message = tokio::time::timeout(MARK_TIMEOUT, consumer.recv())
            .await
            .expect("receive deadline")
            .expect("message");
        // The last two records are received but not marked.
        if offset < 3 {
            consumer.store_offset_from_message(&message).expect("mark");
        }
    }

    // Commit callbacks are served while receiving; nothing more arrives. The
    // timer may commit an earlier mark first, but never one past the marks.
    let serve = async {
        loop {
            tokio::select! {
                offsets = committed.recv() => {
                    let offsets = offsets.expect("commit signal");
                    assert!(
                        offsets.iter().all(|offset| matches!(offset, Offset::Offset(at) if *at <= 3)),
                        "committed past the marks: {offsets:?}"
                    );
                    if offsets == [Offset::Offset(3)] {
                        break;
                    }
                }
                _ = consumer.recv() => panic!("no record is left to receive"),
            }
        }
    };
    tokio::time::timeout(MARK_TIMEOUT, serve)
        .await
        .expect("the timer never committed the marks");
}

#[tokio::test]
async fn a_marked_position_commits_the_records_before_it() {
    let cluster = MockCluster::new(1).expect("mock cluster");
    cluster.create_topic("position", 1, 1).expect("topic");
    publish(&cluster, "position", 1, 5).await;
    let brokers = cluster.bootstrap_servers();
    // The timer never fires during the test, so closing commits the mark.
    let consumer = group_member(&brokers, "position", "3600000");
    consumer.subscribe(&["position"]).expect("subscribe");
    for _ in 0..5 {
        next(&consumer).await;
    }
    consumer.mark_position("position", 0, 4);

    drop(consumer);

    assert_eq!(
        committed(&brokers, "position", "position", 1),
        [Offset::Offset(4)]
    );
}

#[tokio::test]
async fn a_position_at_offset_zero_is_committed() {
    let cluster = MockCluster::new(1).expect("mock cluster");
    cluster.create_topic("start", 1, 1).expect("topic");
    publish(&cluster, "start", 1, 2).await;
    let brokers = cluster.bootstrap_servers();
    // The timer never fires during the test, so closing commits the mark.
    let consumer = group_member(&brokers, "start-group", "3600000");
    consumer.subscribe(&["start"]).expect("subscribe");
    next(&consumer).await;
    // Nothing is handled yet, which a group starting at the latest offset
    // must still save, or a restart skips the records it hadn't reached.
    consumer.mark_position("start", 0, 0);

    drop(consumer);

    assert_eq!(
        committed(&brokers, "start-group", "start", 1),
        [Offset::Offset(0)]
    );
}

#[tokio::test]
async fn dropping_the_consumer_commits_its_marks_and_nothing_unmarked() {
    let cluster = MockCluster::new(1).expect("mock cluster");
    cluster.create_topic("close", 1, 1).expect("topic");
    publish(&cluster, "close", 1, 5).await;
    let brokers = cluster.bootstrap_servers();
    // The timer never fires during the test, so past the first mark only
    // closing can commit.
    let consumer = group_member(&brokers, "close-group", "3600000");
    consumer.subscribe(&["close"]).expect("subscribe");
    consumer.mark_handled(&next(&consumer).await);
    assert_eq!(
        committed_by(&consumer, "close", 1),
        [Offset::Offset(1)],
        "the partition's first mark is committed at once"
    );
    consumer.mark_handled(&next(&consumer).await);
    drop(next(&consumer).await);
    assert_eq!(
        committed_by(&consumer, "close", 1),
        [Offset::Offset(1)],
        "a later mark is committed only when the consumer closes"
    );

    drop(consumer);

    assert_eq!(
        committed(&brokers, "close-group", "close", 1),
        [Offset::Offset(2)]
    );
    let next_member = group_member(&brokers, "close-group", "3600000");
    next_member.subscribe(&["close"]).expect("subscribe");
    assert_eq!(
        next(&next_member).await.offset(),
        2,
        "the record received but not marked is read again"
    );
}

#[tokio::test]
async fn a_partition_s_first_mark_is_committed_at_once() {
    let cluster = MockCluster::new(1).expect("mock cluster");
    cluster.create_topic("first", 2, 1).expect("topic");
    publish(&cluster, "first", 2, 2).await;
    let brokers = cluster.bootstrap_servers();
    // The timer never fires during the test, and the consumer is not closed
    // before the reads, as for a member killed without closing.
    let consumer = group_member(&brokers, "first-group", "3600000");
    consumer.subscribe(&["first"]).expect("subscribe");
    let mut received = Vec::new();
    for _ in 0..4 {
        received.push(next(&consumer).await);
    }
    let record = |partition, offset| {
        received
            .iter()
            .find(|message| message.partition() == partition && message.offset() == offset)
            .expect("record received")
    };

    consumer.mark_handled(record(0, 0));
    assert_eq!(
        committed_by(&consumer, "first", 2),
        [Offset::Offset(1), Offset::Invalid],
        "a partition's first mark is committed"
    );
    consumer.mark_handled(record(0, 1));
    assert_eq!(
        committed_by(&consumer, "first", 2),
        [Offset::Offset(1), Offset::Invalid],
        "a later mark waits for the timer"
    );
    consumer.mark_position("first", 1, 0);
    assert_eq!(
        committed_by(&consumer, "first", 2),
        [Offset::Offset(2), Offset::Offset(0)],
        "another partition's first mark commits every mark, as the timer does"
    );
}

#[tokio::test]
async fn a_lost_partition_is_reported_once() {
    let cluster = MockCluster::new(1).expect("mock cluster");
    cluster.create_topic("revoke", 2, 1).expect("topic");
    publish(&cluster, "revoke", 2, 1).await;
    let brokers = cluster.bootstrap_servers();
    let consumer = group_member(&brokers, "revoke-group", "3600000");
    consumer.subscribe(&["revoke"]).expect("subscribe");
    drop(next(&consumer).await);
    assert!(consumer.take_revoked().is_empty());

    either::for_both!(&consumer.consumer.0, inner => inner.unsubscribe());
    // The revocation runs inside a receive, once no record is left to return.
    while tokio::time::timeout(Duration::from_secs(2), consumer.recv())
        .await
        .is_ok()
    {}

    let mut revoked = consumer.take_revoked();
    revoked.sort();
    assert_eq!(
        revoked,
        [("revoke".to_owned(), 0), ("revoke".to_owned(), 1)]
    );
    assert!(
        consumer.take_revoked().is_empty(),
        "each loss is reported once"
    );
}

#[tokio::test]
async fn a_record_committed_handled_is_committed_before_the_call_returns() {
    let cluster = MockCluster::new(1).expect("mock cluster");
    cluster.create_topic("sync", 1, 1).expect("topic");
    publish(&cluster, "sync", 1, 3).await;
    let brokers = cluster.bootstrap_servers();
    // The timer never fires during the test, so only the call can commit.
    let consumer = group_member(&brokers, "sync-group", "3600000");
    consumer.subscribe(&["sync"]).expect("subscribe");
    let first = next(&consumer).await;

    consumer.commit_handled(&first).expect("commit");

    assert_eq!(
        committed(&brokers, "sync-group", "sync", 1),
        [Offset::Offset(1)]
    );
}
