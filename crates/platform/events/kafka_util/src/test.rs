use super::*;
use rdkafka::mocking::MockCluster;
use rdkafka::producer::FutureRecord;
use std::sync::Arc;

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
    assert_eq!(config.get("enable.auto.commit"), Some("false"));
    assert_eq!(config.get("auto.offset.reset"), Some("earliest"));
    assert_eq!(config.get("partition.assignment.strategy"), None);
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

#[tokio::test]
async fn statistics_identify_a_reassigned_partition_at_its_committed_end() {
    let cluster = MockCluster::new(1).expect("mock broker");
    cluster.create_topic("reassignment", 1, 1).expect("topic");
    let producer: FutureProducer = ClientConfig::new()
        .set("bootstrap.servers", cluster.bootstrap_servers())
        .create()
        .expect("producer");
    for _ in 0..2 {
        producer
            .send(
                FutureRecord::to("reassignment")
                    .key("key")
                    .payload("payload"),
                Duration::from_secs(5),
            )
            .await
            .expect("publish");
    }
    let (sender, mut samples) = tokio::sync::mpsc::unbounded_channel();
    let observer: ConsumerStatistics = Arc::new(move |stats| {
        let _ = sender.send((stats.time, progress::assigned_partitions(stats)));
    });
    let mut config = grouped_config::<TestConsumerGroup>(&cluster.bootstrap_servers());
    config.set("statistics.interval.ms", "100");
    let consumer: StreamConsumer<_> = config
        .create_with_context(StatisticsContext {
            inner: DefaultConsumerContext,
            observer: Some(observer),
            offset_resets: statistics::offset_resets_counter(),
        })
        .expect("consumer");
    let mut assignment = TopicPartitionList::new();
    assignment
        .add_partition_offset("reassignment", 0, Offset::Beginning)
        .expect("assignment");
    consumer.assign(&assignment).expect("assign");
    for offset in 0..2 {
        let message = tokio::time::timeout(Duration::from_secs(5), consumer.recv())
            .await
            .expect("receive deadline")
            .expect("message");
        assert_eq!(message.offset(), offset);
        consumer
            .commit_message(&message, CommitMode::Sync)
            .expect("commit");
    }
    consumer.unassign().expect("unassign");
    assignment
        .set_partition_offset("reassignment", 0, Offset::Stored)
        .expect("stored offset");
    consumer.assign(&assignment).expect("reassign at end");
    let reassigned_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("time after epoch")
        .as_secs();

    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            tokio::select! {
                message = consumer.recv() => panic!("already committed records were delivered: {message:?}"),
                sample = samples.recv() => {
                    let (generated_at, sample) = sample.expect("statistics sender");
                    // Statistics timestamps have second precision, so reject the
                    // entire reassignment second as well as any queued older sample.
                    if !u64::try_from(generated_at).is_ok_and(|time| time > reassigned_at) {
                        continue;
                    }
                    let position = consumer.position().expect("position");
                    if position.find_partition("reassignment", 0).map(|p| p.offset()) != Some(Offset::Invalid) {
                        continue;
                    }
                    if let Some(partition) = sample.iter().find(|p| p.topic == "reassignment")
                        && partition.position == Some(2)
                        && partition.pending == Some(0)
                        && partition.prefetched == Some(0)
                    {
                        break;
                    }
                }
            }
        }
    }).await.expect("caught-up statistics with unset app position");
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

struct RoundRobinGroup;

impl GroupName for RoundRobinGroup {
    const GROUP_NAME: &'static str = TestConsumerGroup::GROUP_NAME;
    const PARTITION_ASSIGNMENT: PartitionAssignment = PartitionAssignment::RoundRobin;
}

struct AssignmentContext {
    member: usize,
    assignments: tokio::sync::mpsc::UnboundedSender<(usize, Option<TopicPartitionList>)>,
}

impl rdkafka::client::ClientContext for AssignmentContext {}

impl ConsumerContext for AssignmentContext {
    fn post_rebalance(
        &self,
        _consumer: &rdkafka::consumer::BaseConsumer<Self>,
        rebalance: &rdkafka::consumer::Rebalance<'_>,
    ) {
        let assignment = match rebalance {
            rdkafka::consumer::Rebalance::Assign(partitions) => Some((*partitions).clone()),
            rdkafka::consumer::Rebalance::Revoke(_) => None,
            rdkafka::consumer::Rebalance::Error(error) => panic!("rebalance: {error}"),
        };
        let _ = self.assignments.send((self.member, assignment));
    }
}

// Model the service's disjoint subscriptions: ten live and ten email members
// share one group. Only new members opt in; the others keep the deployed default.
async fn records_per_live_member(new_members: usize, brokers: Option<&str>) -> Vec<usize> {
    use std::collections::HashSet;

    let cluster = brokers
        .is_none()
        .then(|| MockCluster::new(1).expect("mock cluster"));
    let brokers = brokers
        .map(str::to_owned)
        .unwrap_or_else(|| cluster.as_ref().expect("mock").bootstrap_servers());
    let run = Uuid::now_v7();
    let live_topics: Vec<_> = [
        "macro.agent_session_lifecycle",
        "macro.calendar",
        "macro.calls",
        "macro.channels",
        "macro.chats",
        "macro.documents",
        "macro.messages",
        "macro.projects",
        "macro.properties",
    ]
    .into_iter()
    .map(|topic| format!("{topic}-{run}"))
    .collect();
    let email_topic = format!("macro.email-{run}");
    let topics: Vec<_> = live_topics
        .iter()
        .map(String::as_str)
        .chain([email_topic.as_str()])
        .collect();
    if let Some(cluster) = &cluster {
        for topic in &topics {
            cluster.create_topic(topic, 6, 1).expect("topic");
        }
    } else {
        use rdkafka::admin::{AdminClient, AdminOptions, NewTopic, TopicReplication};
        let admin: AdminClient<_> = ClientConfig::new()
            .set("bootstrap.servers", &brokers)
            .create()
            .expect("admin");
        let new_topics: Vec<_> = topics
            .iter()
            .map(|topic| NewTopic::new(topic, 6, TopicReplication::Fixed(1)))
            .collect();
        for result in admin
            .create_topics(&new_topics, &AdminOptions::new())
            .await
            .expect("create topics")
        {
            result.expect("topic created");
        }
    }
    let (assignment_tx, mut assignment_rx) = tokio::sync::mpsc::unbounded_channel();
    let (record_tx, mut record_rx) = tokio::sync::mpsc::unbounded_channel();
    let mut tasks = tokio::task::JoinSet::new();
    for member in 0..20 {
        let mut config = if member < new_members {
            grouped_config::<RoundRobinGroup>(&brokers)
        } else {
            grouped_config::<TestConsumerGroup>(&brokers)
        };
        config
            .set("group.id", format!("assignment-{run}"))
            .set("session.timeout.ms", "6000")
            .set("heartbeat.interval.ms", "500");
        let consumer: StreamConsumer<AssignmentContext> = config
            .create_with_context(AssignmentContext {
                member,
                assignments: assignment_tx.clone(),
            })
            .expect("consumer");
        let topics = if member < 10 {
            live_topics.iter().map(String::as_str).collect::<Vec<_>>()
        } else {
            vec![email_topic.as_str()]
        };
        consumer.subscribe(&topics).expect("subscribe");
        let records = record_tx.clone();
        tasks.spawn(async move {
            loop {
                let message = consumer.recv().await.expect("receive");
                records
                    .send((member, message.topic().to_owned(), message.partition()))
                    .expect("record observer");
            }
        });
    }
    let mut assignments = vec![None; 20];
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let (member, assignment) = assignment_rx.recv().await.expect("assignment callback");
            assignments[member] = assignment;
            if assignments.iter().any(Option::is_none) {
                continue;
            }
            let mut partitions = HashSet::new();
            let mut count = 0;
            for (member, assignment) in assignments.iter().enumerate() {
                for partition in assignment.as_ref().expect("assigned").elements() {
                    assert_eq!(partition.topic() == email_topic, member >= 10);
                    partitions.insert((partition.topic().to_owned(), partition.partition()));
                    count += 1;
                }
            }
            if count == 60 && partitions.len() == 60 {
                break;
            }
        }
    })
    .await
    .expect("all members assigned without an incompatible-protocol stall");

    let producer: FutureProducer = producer_config(&brokers).create().expect("producer");
    for topic in live_topics
        .iter()
        .map(String::as_str)
        .chain([email_topic.as_str()])
    {
        for partition in 0..6 {
            producer
                .send(
                    FutureRecord::<(), _>::to(topic)
                        .partition(partition)
                        .payload("record"),
                    SEND_TIMEOUT,
                )
                .await
                .expect("publish");
        }
    }
    let counts = tokio::time::timeout(Duration::from_secs(30), async {
        let mut received = HashSet::new();
        let mut counts = vec![0; 20];
        while received.len() < 60 {
            let (member, topic, partition) = record_rx.recv().await.expect("record");
            assert_eq!(topic == email_topic, member >= 10);
            assert!(
                received.insert((topic, partition)),
                "partition delivered twice"
            );
            counts[member] += 1;
        }
        counts
    })
    .await
    .expect("every partition consumed");
    tasks.abort_all();
    while tasks.join_next().await.is_some() {}
    assert_eq!(counts[10..].iter().sum::<usize>(), 6);
    counts[..10].to_vec()
}

#[tokio::test]
async fn round_robin_uses_all_live_members() {
    let old = records_per_live_member(0, None).await;
    assert_eq!(old.iter().filter(|count| **count > 0).count(), 6);
    let counts = records_per_live_member(20, None).await;
    assert_eq!(counts.iter().sum::<usize>(), 54);
    assert_eq!(
        counts.iter().filter(|count| **count > 0).count(),
        10,
        "records: {counts:?}"
    );
    assert!(counts.iter().all(|count| (4..=6).contains(count)));
}

#[tokio::test]
#[ignore = "requires an isolated local Kafka broker; the mock cannot negotiate differing first strategies"]
async fn round_robin_is_compatible_with_deployed_range_preference() {
    let brokers = std::env::var("KAFKA_ASSIGNMENT_TEST_BROKERS").expect("isolated local broker");
    assert!(
        brokers.starts_with("127.0.0.1:"),
        "use only an isolated local broker"
    );
    let counts = records_per_live_member(1, Some(&brokers)).await;
    assert_eq!(counts.iter().sum::<usize>(), 54);
    assert_eq!(
        counts.iter().filter(|count| **count > 0).count(),
        10,
        "records: {counts:?}"
    );
}
