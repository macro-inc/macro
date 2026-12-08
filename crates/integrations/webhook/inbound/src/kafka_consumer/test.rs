use super::*;
use channel_sender::ChannelSender;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use uuid::Uuid;
use webhook_core::{
    events::{WebhookDeletedMetadata, WebhookMacroEvent, WebhookTopicEvent},
    ingestion::WebhookEventIngestionError,
};
use {
    call_core::notification_events::CallNotificationEvent,
    call_core::notification_events::CallNotificationMetadata,
};
use {
    channels_core::broker_events::ChannelDeletedMetadata,
    channels_core::broker_events::ChannelTopicEvent,
};
use {documents_core::events::DocumentDeletedMetadata, documents_core::events::DocumentTopicEvent};
use {
    macro_event_broker_core::Event, macro_event_broker_core::EventBrokerError,
    macro_event_broker_core::MacroEvent as _, macro_event_broker_core::MacroEventCollection as _,
    macro_event_broker_core::MessageParts,
};

struct TestMessage<'a> {
    topic: &'a str,
    payload: &'a [u8],
}

impl MessageParts for TestMessage<'_> {
    fn key(&self) -> Option<&str> {
        Some("event-key")
    }

    fn payload(&self) -> Option<&[u8]> {
        Some(self.payload)
    }

    fn topic(&self) -> &str {
        self.topic
    }
}

fn decode_message(topic: &str, payload: &[u8]) -> Result<DeclaredMacroEvent, EventBrokerError> {
    DeclaredMacroEvent::decode(&TestMessage { topic, payload })
}

fn document_event() -> Event<DocumentTopicEvent> {
    Event::new(DocumentTopicEvent::Deleted(DocumentDeletedMetadata {
        sub_type: None,
        document_id: "doc_1".to_string(),
        actor_user_id: None,
        actor: None,
        on_behalf_of: None,
        project_id: None,
    }))
}

fn webhook_event() -> Event<WebhookTopicEvent> {
    Event::new(WebhookTopicEvent::Deleted(WebhookDeletedMetadata {
        webhook_id: "wh_1".to_string(),
        workspace_id: "macro|owner@example.com".to_string(),
        actor_user_id: MacroUserIdStr::try_from("macro|owner@example.com".to_string())
            .expect("valid user id"),
    }))
}

fn declared_webhook_event() -> DeclaredMacroEvent {
    DeclaredMacroEvent::WebhookMacroEvent(WebhookMacroEvent::with_event("wh_1", webhook_event()))
}

#[test]
fn subscribes_to_all_ingestion_topics() {
    assert_eq!(
        DeclaredMacroEvent::topics(),
        [
            "macro.documents",
            "macro.channels",
            "macro.call_notifications",
            "macro.messages",
            "macro.webhooks",
            "macro.agent_sessions",
            "macro.agent_session_lifecycle",
            "macro.users",
            "macro.passwords",
            "macro.projects",
            "macro.chats",
            "macro.databases",
            "macro.forms",
            "macro.initiatives",
            "macro.properties",
            "macro.calls",
            "macro.github_pull_requests",
            "macro.email",
            "macro.calendar",
            "macro.activity",
            "macro.notifications",
            "macro.mentions",
            "macro.teams",
            "macro.bots",
            "macro.github_webhooks",
            "macro.agent_mail",
            "macro.time_entries",
            "macro.agent_approvals",
        ]
    );
}

#[test]
fn decodes_call_notifications() {
    let event = Event::new(CallNotificationEvent::Ended(CallNotificationMetadata::new(
        Uuid::nil(),
        None,
    )));
    let payload = serde_json::to_vec(&event).expect("serializable");

    let decoded = decode_message("macro.call_notifications", &payload).expect("decodable");
    match decoded {
        DeclaredMacroEvent::CallNotificationMacroEvent(decoded) => {
            assert_eq!(decoded.event(), &event);
        }
        _ => panic!("decoded into the wrong topic variant"),
    }
}

#[test]
fn decodes_document_events() {
    let event = document_event();
    let payload = serde_json::to_vec(&event).expect("serializable");

    let decoded = decode_message("macro.documents", &payload).expect("decodable");

    match decoded {
        DeclaredMacroEvent::DocumentMacroEvent(decoded) => assert_eq!(decoded.event(), &event),
        _ => panic!("decoded into the wrong topic variant"),
    }
}

#[test]
fn decodes_channel_events() {
    let event = Event::new(ChannelTopicEvent::Deleted(ChannelDeletedMetadata {
        channel_id: Uuid::nil(),
        actor: ChannelSender::try_from("macro|owner@example.com".to_string())
            .expect("valid channel sender"),
        participant_user_ids: Vec::new(),
    }));
    let payload = serde_json::to_vec(&event).expect("serializable");

    let decoded = decode_message("macro.channels", &payload).expect("decodable");

    match decoded {
        DeclaredMacroEvent::ChannelMacroEvent(decoded) => assert_eq!(decoded.event(), &event),
        _ => panic!("decoded into the wrong topic variant"),
    }
}

#[test]
fn decodes_webhook_events() {
    let event = webhook_event();
    let payload = serde_json::to_vec(&event).expect("serializable");

    let decoded = decode_message("macro.webhooks", &payload).expect("decodable");

    match decoded {
        DeclaredMacroEvent::WebhookMacroEvent(decoded) => assert_eq!(decoded.event(), &event),
        _ => panic!("decoded into the wrong topic variant"),
    }
}

#[test]
fn rejects_unknown_topics() {
    let err = decode_message("macro.example", b"{}")
        .err()
        .expect("unknown topic");
    assert!(matches!(err, EventBrokerError::UnknownTopic(topic) if topic == "macro.example"));
}

#[test]
fn rejects_malformed_webhook_payloads() {
    let err = decode_message("macro.webhooks", b"not json")
        .err()
        .expect("malformed payload");
    assert!(matches!(err, EventBrokerError::Serialization(_)));
}

/// Ingestion service that fails the first `failures` attempts, then succeeds.
#[derive(Clone)]
struct FlakyIngestionService {
    attempts: Arc<AtomicU32>,
    failures: u32,
    transient: bool,
    /// What `wants_public_topic` answers for every topic.
    wants_public: bool,
}

impl FlakyIngestionService {
    fn failure(&self) -> WebhookEventIngestionError {
        if self.transient {
            WebhookEventIngestionError::Enqueue(anyhow::anyhow!("queue unavailable"))
        } else {
            WebhookEventIngestionError::InvalidEntityId {
                entity_type: "webhook",
                entity_id: "invalid".to_string(),
            }
        }
    }

    fn ingest(&self) -> Result<(), WebhookEventIngestionError> {
        let attempt = self.attempts.fetch_add(1, Ordering::SeqCst) + 1;
        if attempt <= self.failures {
            Err(self.failure())
        } else {
            Ok(())
        }
    }
}

impl WebhookEventIngestionService for FlakyIngestionService {
    async fn wants_public_topic(&self, _topic: &str) -> Result<bool, WebhookEventIngestionError> {
        Ok(self.wants_public)
    }
    async fn ingest_public_event<E: macro_event_broker_core::TopicEvent>(
        &self,
        _event: Event<E>,
    ) -> Result<(), WebhookEventIngestionError> {
        Ok(())
    }
    async fn ingest_call_notification_event(
        &self,
        _event: macro_event_broker_core::Event<
            call_core::notification_events::CallNotificationEvent,
        >,
    ) -> Result<(), WebhookEventIngestionError> {
        self.ingest()
    }
    async fn ingest_document_event(
        &self,
        _event: Event<DocumentTopicEvent>,
    ) -> Result<(), WebhookEventIngestionError> {
        Ok(())
    }

    async fn ingest_channel_event(
        &self,
        _event: Event<ChannelTopicEvent>,
    ) -> Result<(), WebhookEventIngestionError> {
        Ok(())
    }

    async fn ingest_message_event(
        &self,
        _event: Event<messages_core::events::MessageTopicEvent>,
    ) -> Result<(), WebhookEventIngestionError> {
        Ok(())
    }

    async fn ingest_webhook_event(
        &self,
        _event: Event<WebhookTopicEvent>,
    ) -> Result<(), WebhookEventIngestionError> {
        self.ingest()
    }

    async fn ingest_agent_trigger_event(
        &self,
        _event: Event<agent_trigger_core::broker_events::AgentTriggerTopicEvent>,
    ) -> Result<(), WebhookEventIngestionError> {
        self.ingest()
    }

    async fn ingest_agent_session_lifecycle_event(
        &self,
        _event: Event<agent_session_core::events::AgentSessionLifecycleEvent>,
    ) -> Result<(), WebhookEventIngestionError> {
        self.ingest()
    }

    async fn ingest_user_event(
        &self,
        _event: Event<user_events::UserTopicEvent>,
    ) -> Result<(), WebhookEventIngestionError> {
        self.ingest()
    }
}

fn flaky_service(failures: u32, transient: bool) -> (FlakyIngestionService, Arc<AtomicU32>) {
    let attempts = Arc::new(AtomicU32::new(0));
    let service = FlakyIngestionService {
        attempts: attempts.clone(),
        failures,
        transient,
        wants_public: true,
    };
    (service, attempts)
}

// `start_paused` auto-advances the tokio clock through the backoff sleeps.
#[tokio::test(start_paused = true)]
async fn retries_transient_webhook_failures_until_success() {
    let (service, attempts) = flaky_service(2, true);

    ingest_with_retry(&service, &declared_webhook_event(), 0, 0)
        .await
        .expect("succeeds once the transient failure clears");

    assert_eq!(attempts.load(Ordering::SeqCst), 3);
}

#[tokio::test(start_paused = true)]
async fn exhausted_transient_retries_bubble_up_for_redelivery() {
    let (service, attempts) = flaky_service(u32::MAX, true);

    ingest_with_retry(&service, &declared_webhook_event(), 0, 0)
        .await
        .expect_err("persistent transient failure aborts the consumer without committing");

    assert_eq!(attempts.load(Ordering::SeqCst), MAX_INGEST_ATTEMPTS);
}

#[tokio::test]
async fn permanent_webhook_failures_are_commit_safe_without_retry() {
    let (service, attempts) = flaky_service(u32::MAX, false);

    ingest_with_retry(&service, &declared_webhook_event(), 0, 0)
        .await
        .expect("permanent failures are skipped so the offset commits");

    assert_eq!(attempts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_public_only_topic_no_webhook_wants_is_skipped_before_decoding() {
    let (mut service, _) = flaky_service(0, false);
    service.wants_public = false;

    assert!(skippable(&service, "macro.email").await);
    // Family-ingested topics always decode: their methods do more than match
    // public events by name.
    for topic in FAMILY_INGESTED_TOPICS {
        assert!(!skippable(&service, topic).await, "{topic} was skipped");
    }

    service.wants_public = true;
    assert!(!skippable(&service, "macro.email").await);
}

#[test]
fn skipped_offsets_commit_the_next_record_once_and_yield_to_a_later_commit() {
    let mut skipped = SkippedOffsets::default();
    skipped.skip("macro.email", 0, 4);
    skipped.skip("macro.email", 0, 9);
    skipped.skip("macro.calendar", 1, 2);
    skipped.covered("macro.calendar", 1);

    let offsets = skipped.take().expect("pending offsets");
    assert_eq!(offsets.count(), 1);
    assert_eq!(
        offsets
            .find_partition("macro.email", 0)
            .map(|element| element.offset()),
        Some(rdkafka::Offset::Offset(10))
    );
    assert!(skipped.take().is_none());
}
