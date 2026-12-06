use crate::access::EventAccess;
use std::future::pending;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::time::Duration;

use macro_event_topics::{MacroExampleTopic, Topic};
use opentelemetry::metrics::MeterProvider as _;
use opentelemetry_sdk::metrics::data::{AggregatedMetrics, MetricData};
use opentelemetry_sdk::metrics::{InMemoryMetricExporter, SdkMeterProvider};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use super::*;
use crate::models::{Event, EventBrokerError, MacroEvent, MessageWrapper, TopicEvent};
use crate::ports::{EventConsumer, EventPublisher, MacroEventBroker, MessageParts, Spawner};

// Service tests inject runtime-only fakes; real adapters are tested outbound.
struct GlobalSpawner;

impl Spawner for GlobalSpawner {
    fn spawn<F>(&self, future: F) -> tokio::task::JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        tokio::spawn(future)
    }
}

struct TrackedTestSpawner(TaskTracker);

impl Spawner for TrackedTestSpawner {
    fn spawn<F>(&self, future: F) -> tokio::task::JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.0.spawn(future)
    }
}

/// A captured publish call: topic, key, and raw payload bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Published {
    topic: String,
    key: String,
    event_type: Option<String>,
    payload: Vec<u8>,
}

/// In-memory publisher that records every call instead of hitting a broker.
#[derive(Default)]
struct RecordingPublisher {
    calls: Mutex<Vec<Published>>,
}

impl EventPublisher for RecordingPublisher {
    async fn publish<T: Topic>(
        &self,
        key: &str,
        event_type: Option<&str>,
        payload: &[u8],
    ) -> Result<(), EventBrokerError> {
        self.calls.lock().unwrap().push(Published {
            topic: T::TOPIC_STR.to_string(),
            key: key.to_string(),
            event_type: event_type.map(str::to_owned),
            payload: payload.to_vec(),
        });
        Ok(())
    }
}

struct RecordingSpawner {
    spawn_count: Arc<AtomicUsize>,
}

impl Spawner for RecordingSpawner {
    fn spawn<F>(&self, future: F) -> tokio::task::JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.spawn_count.fetch_add(1, Ordering::SeqCst);
        tokio::spawn(future)
    }
}

struct PendingPublisher {
    started: Arc<AtomicBool>,
}

impl EventPublisher for PendingPublisher {
    async fn publish<T: Topic>(
        &self,
        _key: &str,
        _event_type: Option<&str>,
        _payload: &[u8],
    ) -> Result<(), EventBrokerError> {
        self.started.store(true, Ordering::SeqCst);
        pending().await
    }
}

struct GatedPublisher {
    started: Arc<AtomicBool>,
    release: Arc<Notify>,
}

impl EventPublisher for GatedPublisher {
    async fn publish<T: Topic>(
        &self,
        _key: &str,
        _event_type: Option<&str>,
        _payload: &[u8],
    ) -> Result<(), EventBrokerError> {
        self.started.store(true, Ordering::SeqCst);
        self.release.notified().await;
        Ok(())
    }
}

struct PublishDropGuard {
    dropped: Arc<AtomicBool>,
}

impl Drop for PublishDropGuard {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::SeqCst);
    }
}

struct HangingPublisher {
    started: Arc<AtomicBool>,
    dropped: Arc<AtomicBool>,
}

impl EventPublisher for HangingPublisher {
    async fn publish<T: Topic>(
        &self,
        _key: &str,
        _event_type: Option<&str>,
        _payload: &[u8],
    ) -> Result<(), EventBrokerError> {
        self.started.store(true, Ordering::SeqCst);
        let _drop_guard = PublishDropGuard {
            dropped: Arc::clone(&self.dropped),
        };
        pending().await
    }
}

struct FailingPublisher {
    attempted: Arc<AtomicBool>,
}

impl EventPublisher for FailingPublisher {
    async fn publish<T: Topic>(
        &self,
        _key: &str,
        _event_type: Option<&str>,
        _payload: &[u8],
    ) -> Result<(), EventBrokerError> {
        self.attempted.store(true, Ordering::SeqCst);
        Err(EventBrokerError::Publish("test failure".to_string()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExampleCreatedMetadata {
    name: String,
    count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event_type", content = "metadata")]
pub enum ExampleTopicEvent {
    #[serde(rename = "example.created")]
    Created(ExampleCreatedMetadata),
}

impl TopicEvent for ExampleTopicEvent {
    type Topic = MacroExampleTopic;

    const SCHEMA_VERSION: u8 = 1;
}

impl EventAccess for ExampleTopicEvent {
    type PublicPayload = crate::access::Unexposed;

    fn access(
        &self,
    ) -> Result<crate::access::Access<'_, Self::PublicPayload>, crate::access::AccessError> {
        Ok(crate::access::Access::Internal {
            reason: "broker test fixture",
        })
    }
}

pub struct ExampleMacroEvent {
    key: String,
    event: Event<ExampleTopicEvent>,
}

impl ExampleMacroEvent {
    fn with_event(key: impl Into<String>, event: Event<ExampleTopicEvent>) -> Self {
        Self {
            key: key.into(),
            event,
        }
    }
}

impl MacroEvent for ExampleMacroEvent {
    type EventPayload = ExampleTopicEvent;

    fn key(&self) -> &str {
        &self.key
    }

    fn event(&self) -> &Event<Self::EventPayload> {
        &self.event
    }

    fn from_event(key: String, event: Event<Self::EventPayload>) -> Self {
        Self::with_event(key, event)
    }
}

crate::declare_topics!(DeclaredMacroEvent: ExampleMacroEvent);

struct TestMessage {
    topic: &'static str,
    key: &'static str,
    payload: Vec<u8>,
}

impl MessageParts for TestMessage {
    fn key(&self) -> Option<&str> {
        Some(self.key)
    }

    fn payload(&self) -> Option<&[u8]> {
        Some(&self.payload)
    }

    fn topic(&self) -> &str {
        self.topic
    }
}

struct TestEventConsumer {
    topic: &'static str,
    key: &'static str,
    payload: Vec<u8>,
}

impl EventConsumer<DeclaredMacroEvent> for TestEventConsumer {
    type MessageType<'a> = TestMessage;

    async fn recv<'a>(
        &'a self,
    ) -> Result<MessageWrapper<Self::MessageType<'a>, DeclaredMacroEvent>, rootcause::Report> {
        Ok(MessageWrapper::new(TestMessage {
            topic: self.topic,
            key: self.key,
            payload: self.payload.clone(),
        }))
    }
}

fn example_event() -> ExampleMacroEvent {
    ExampleMacroEvent::with_event(
        "msg-123",
        Event::with_event_id(
            Uuid::from_u128(1),
            ExampleTopicEvent::Created(ExampleCreatedMetadata {
                name: "hello".to_string(),
                count: 7,
            }),
        ),
    )
}

#[tokio::test]
async fn consumer_service_receives_and_decodes_typed_event() {
    let correlation_id = Uuid::from_u128(42);
    let mut event = example_event();
    event.event.agent_correlation_id = Some(correlation_id);
    let consumer = TestEventConsumer {
        topic: MacroExampleTopic::TOPIC_STR,
        key: "msg-123",
        payload: serde_json::to_vec(event.event()).expect("event serializes"),
    };
    let service = MacroEventConsumerService::<DeclaredMacroEvent, _>::new(consumer);

    let message = service.recv().await.expect("message is received");
    let decoded = message.decode_payload().expect("associated topic decodes");
    assert_eq!(decoded.agent_correlation_id(), Some(correlation_id));
    let DeclaredMacroEvent::ExampleMacroEvent(decoded) = decoded;
    assert_eq!(decoded.key(), "msg-123");
    assert_eq!(decoded.event(), event.event());
}

#[derive(Debug, Deserialize)]
struct UnserializableTopicEvent;

impl Serialize for UnserializableTopicEvent {
    fn serialize<S>(&self, _serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        Err(serde::ser::Error::custom("test serialization failure"))
    }
}

impl TopicEvent for UnserializableTopicEvent {
    type Topic = MacroExampleTopic;

    const SCHEMA_VERSION: u8 = 1;
}

impl EventAccess for UnserializableTopicEvent {
    type PublicPayload = crate::access::Unexposed;

    fn access(
        &self,
    ) -> Result<crate::access::Access<'_, Self::PublicPayload>, crate::access::AccessError> {
        Ok(crate::access::Access::Internal {
            reason: "broker test fixture",
        })
    }
}

struct UnserializableMacroEvent {
    event: Event<UnserializableTopicEvent>,
}

impl MacroEvent for UnserializableMacroEvent {
    type EventPayload = UnserializableTopicEvent;

    fn key(&self) -> &str {
        "unserializable"
    }

    fn event(&self) -> &Event<Self::EventPayload> {
        &self.event
    }

    fn from_event(_key: String, event: Event<Self::EventPayload>) -> Self {
        Self { event }
    }
}

fn unserializable_event() -> UnserializableMacroEvent {
    UnserializableMacroEvent {
        event: Event::with_event_id(Uuid::from_u128(2), UnserializableTopicEvent),
    }
}

#[tokio::test]
async fn dispatch_serializes_and_routes() {
    let service = MacroEventBrokerService::new(RecordingPublisher::default(), GlobalSpawner);
    let event = example_event();
    let expected_payload = serde_json::to_vec(event.event()).unwrap();

    service
        .send_event(&event)
        .expect("dispatch should succeed")
        .await
        .expect("publish task should complete")
        .expect("publish should succeed");

    let calls = service.publisher.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    assert_eq!(call.topic, MacroExampleTopic::TOPIC_STR);
    assert_eq!(call.key, "msg-123");
    assert_eq!(call.event_type.as_deref(), Some("example.created"));
    assert_eq!(call.payload, expected_payload);
}

#[tokio::test]
async fn dispatch_returns_before_publish_completes() {
    let started = Arc::new(AtomicBool::new(false));
    let service = MacroEventBrokerService::new(
        PendingPublisher {
            started: Arc::clone(&started),
        },
        GlobalSpawner,
    );

    let handle = service
        .send_event(&example_event())
        .expect("dispatch should succeed");

    assert!(!started.load(Ordering::SeqCst));
    assert!(!handle.is_finished());
    tokio::task::yield_now().await;
    assert!(started.load(Ordering::SeqCst));
    handle.abort();
}

#[tokio::test(start_paused = true)]
async fn dispatch_cancels_publish_at_six_second_timeout() {
    let started = Arc::new(AtomicBool::new(false));
    let dropped = Arc::new(AtomicBool::new(false));
    let service = MacroEventBrokerService::new(
        HangingPublisher {
            started: Arc::clone(&started),
            dropped: Arc::clone(&dropped),
        },
        GlobalSpawner,
    );

    let handle = service
        .send_event(&example_event())
        .expect("dispatch should succeed");
    tokio::task::yield_now().await;
    assert!(started.load(Ordering::SeqCst));

    tokio::time::advance(Duration::from_secs(5)).await;
    tokio::task::yield_now().await;
    assert!(!dropped.load(Ordering::SeqCst));

    tokio::time::advance(Duration::from_secs(1)).await;
    let error = handle
        .await
        .expect("publish task should complete")
        .unwrap_err();
    assert!(matches!(
        error,
        EventBrokerError::PublishTimeout { timeout } if timeout == PUBLISH_TIMEOUT
    ));
    assert!(dropped.load(Ordering::SeqCst));
}

#[tokio::test]
async fn dispatch_returns_publisher_failure_from_task() {
    let attempted = Arc::new(AtomicBool::new(false));
    let service = MacroEventBrokerService::new(
        FailingPublisher {
            attempted: Arc::clone(&attempted),
        },
        GlobalSpawner,
    );

    let error = service
        .send_event(&example_event())
        .expect("dispatch should succeed before publishing")
        .await
        .expect("publish task should complete")
        .unwrap_err();

    assert!(matches!(error, EventBrokerError::Publish(message) if message == "test failure"));
    assert!(attempted.load(Ordering::SeqCst));
}

#[tokio::test]
async fn dispatch_uses_injected_spawner_once() {
    let spawn_count = Arc::new(AtomicUsize::new(0));
    let service = MacroEventBrokerService::new(
        RecordingPublisher::default(),
        RecordingSpawner {
            spawn_count: Arc::clone(&spawn_count),
        },
    );

    service
        .send_event(&example_event())
        .expect("dispatch should succeed")
        .await
        .expect("publish task should complete")
        .expect("publish should succeed");

    assert_eq!(spawn_count.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn task_tracker_waits_for_unfinished_publish() {
    let started = Arc::new(AtomicBool::new(false));
    let release = Arc::new(Notify::new());
    let tracker = TaskTracker::new();
    let service = MacroEventBrokerService::new(
        GatedPublisher {
            started: Arc::clone(&started),
            release: Arc::clone(&release),
        },
        TrackedTestSpawner(tracker.clone()),
    );

    let handle = service
        .send_event(&example_event())
        .expect("dispatch should succeed");
    tokio::task::yield_now().await;
    assert!(started.load(Ordering::SeqCst));

    tracker.close();
    let wait = tracker.wait();
    tokio::pin!(wait);
    tokio::select! {
        () = &mut wait => panic!("tracker should wait for the unfinished publish"),
        () = tokio::task::yield_now() => {}
    }

    release.notify_one();
    handle
        .await
        .expect("publish task should complete")
        .expect("publish should succeed");
    wait.await;
}

#[tokio::test(start_paused = true)]
async fn task_tracker_drains_hanging_publish_after_timeout() {
    let started = Arc::new(AtomicBool::new(false));
    let dropped = Arc::new(AtomicBool::new(false));
    let tracker = TaskTracker::new();
    let service = MacroEventBrokerService::new(
        HangingPublisher {
            started: Arc::clone(&started),
            dropped: Arc::clone(&dropped),
        },
        TrackedTestSpawner(tracker.clone()),
    );

    let handle = service
        .send_event(&example_event())
        .expect("dispatch should succeed");
    tokio::task::yield_now().await;
    assert!(started.load(Ordering::SeqCst));

    tracker.close();
    tokio::time::advance(Duration::from_secs(5)).await;
    tokio::task::yield_now().await;
    assert!(!dropped.load(Ordering::SeqCst));

    tokio::time::advance(Duration::from_secs(1)).await;
    tracker.wait().await;
    let error = handle
        .await
        .expect("publish task should complete")
        .unwrap_err();

    assert!(matches!(
        error,
        EventBrokerError::PublishTimeout { timeout } if timeout == PUBLISH_TIMEOUT
    ));
    assert!(dropped.load(Ordering::SeqCst));
}

#[tokio::test]
async fn dispatch_returns_serialization_failure_without_publishing() {
    let service = MacroEventBrokerService::new(RecordingPublisher::default(), GlobalSpawner);

    let error = service.send_event(&unserializable_event()).unwrap_err();

    assert!(matches!(error, EventBrokerError::Serialization(_)));
    tokio::task::yield_now().await;
    assert!(service.publisher.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn serialization_failure_does_not_invoke_spawner_or_publisher() {
    let spawn_count = Arc::new(AtomicUsize::new(0));
    let service = MacroEventBrokerService::new(
        RecordingPublisher::default(),
        RecordingSpawner {
            spawn_count: Arc::clone(&spawn_count),
        },
    );

    let error = service.send_event(&unserializable_event()).unwrap_err();

    assert!(matches!(error, EventBrokerError::Serialization(_)));
    assert_eq!(spawn_count.load(Ordering::SeqCst), 0);
    assert!(service.publisher.calls.lock().unwrap().is_empty());
}

/// A meter provider whose exports `publish_counts` reads back.
fn recording_meter() -> (SdkMeterProvider, InMemoryMetricExporter) {
    let exporter = InMemoryMetricExporter::default();
    let provider = SdkMeterProvider::builder()
        .with_periodic_exporter(exporter.clone())
        .build();
    (provider, exporter)
}

/// The `event_broker.publishes` points last exported, as sorted
/// `(topic, event_type, outcome, count)` rows.
fn publish_counts(
    provider: &SdkMeterProvider,
    exporter: &InMemoryMetricExporter,
) -> Vec<(String, Option<String>, String, u64)> {
    provider.force_flush().expect("metrics flush");
    let exported = exporter.get_finished_metrics().expect("exported metrics");
    let Some(metric) = exported
        .iter()
        .rev()
        .flat_map(|resource| resource.scope_metrics())
        .flat_map(|scope| scope.metrics())
        .find(|metric| metric.name() == PUBLISHES)
    else {
        return Vec::new();
    };
    let AggregatedMetrics::U64(MetricData::Sum(sum)) = metric.data() else {
        panic!("a u64 counter; got {:?}", metric.data());
    };
    let mut rows: Vec<_> = sum
        .data_points()
        .map(|point| {
            let tag = |name: &str| {
                point
                    .attributes()
                    .find(|attribute| attribute.key.as_str() == name)
                    .map(|attribute| attribute.value.to_string())
            };
            (
                tag("topic").expect("topic tag"),
                tag("event_type"),
                tag("outcome").expect("outcome tag"),
                point.value(),
            )
        })
        .collect();
    rows.sort();
    rows
}

#[tokio::test]
async fn publishes_are_counted_by_topic_event_type_and_outcome() {
    let (provider, exporter) = recording_meter();
    let meter = provider.meter("test");
    let published =
        MacroEventBrokerService::with_meter(RecordingPublisher::default(), GlobalSpawner, &meter);
    let failing = MacroEventBrokerService::with_meter(
        FailingPublisher {
            attempted: Arc::new(AtomicBool::new(false)),
        },
        GlobalSpawner,
        &meter,
    );

    for _ in 0..2 {
        published
            .send_event(&example_event())
            .expect("dispatch")
            .await
            .expect("publish task")
            .expect("publish");
    }
    failing
        .send_event(&example_event())
        .expect("dispatch")
        .await
        .expect("publish task")
        .expect_err("publisher fails");
    published
        .send_event(&unserializable_event())
        .expect_err("serialization fails");

    let topic = MacroExampleTopic::TOPIC_STR.to_owned();
    assert_eq!(
        publish_counts(&provider, &exporter),
        vec![
            (topic.clone(), None, "unserializable".to_owned(), 1),
            (
                topic.clone(),
                Some("example.created".to_owned()),
                "failed".to_owned(),
                1
            ),
            (
                topic,
                Some("example.created".to_owned()),
                "published".to_owned(),
                2
            ),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_publish_past_its_timeout_is_counted_timed_out() {
    let (provider, exporter) = recording_meter();
    let service = MacroEventBrokerService::with_meter(
        PendingPublisher {
            started: Arc::new(AtomicBool::new(false)),
        },
        GlobalSpawner,
        &provider.meter("test"),
    );

    let result = service
        .send_event(&example_event())
        .expect("dispatch")
        .await
        .expect("publish task");

    assert!(matches!(
        result,
        Err(EventBrokerError::PublishTimeout { .. })
    ));
    assert_eq!(
        publish_counts(&provider, &exporter),
        vec![(
            MacroExampleTopic::TOPIC_STR.to_owned(),
            Some("example.created".to_owned()),
            "timed_out".to_owned(),
            1
        )]
    );
}

#[test]
fn wire_event_type_reads_the_envelope_tag() {
    let payload = serde_json::to_vec(example_event().event()).expect("event serializes");

    assert_eq!(
        wire_event_type(&payload).as_deref(),
        Some("example.created")
    );
    assert_eq!(wire_event_type(b"{\"metadata\":{}}"), None);
    assert_eq!(wire_event_type(b"not json"), None);
}

#[tokio::test]
async fn an_aborted_publish_is_counted_cancelled() {
    let (provider, exporter) = recording_meter();
    let started = Arc::new(AtomicBool::new(false));
    let service = MacroEventBrokerService::with_meter(
        PendingPublisher {
            started: Arc::clone(&started),
        },
        GlobalSpawner,
        &provider.meter("test"),
    );

    let handle = service.send_event(&example_event()).expect("dispatch");
    tokio::task::yield_now().await;
    assert!(started.load(Ordering::SeqCst), "the publish is under way");
    handle.abort();
    assert!(handle.await.expect_err("aborted").is_cancelled());

    assert_eq!(
        publish_counts(&provider, &exporter),
        vec![(
            MacroExampleTopic::TOPIC_STR.to_owned(),
            Some("example.created".to_owned()),
            "cancelled".to_owned(),
            1
        )]
    );
}

#[tokio::test]
async fn a_publish_aborted_before_it_starts_is_counted_cancelled() {
    let (provider, exporter) = recording_meter();
    let service = MacroEventBrokerService::with_meter(
        PendingPublisher {
            started: Arc::new(AtomicBool::new(false)),
        },
        GlobalSpawner,
        &provider.meter("test"),
    );

    let handle = service.send_event(&example_event()).expect("dispatch");
    handle.abort();
    let _ = handle.await;

    assert_eq!(
        publish_counts(&provider, &exporter)
            .into_iter()
            .map(|(_, _, outcome, count)| (outcome, count))
            .collect::<Vec<_>>(),
        [("cancelled".to_owned(), 1)]
    );
}
