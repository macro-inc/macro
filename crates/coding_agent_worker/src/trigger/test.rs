use super::*;
use agent_trigger::domain::broker_events::{
    AgentAssignedToTaskEvent, AgentBotMentionedEvent, AgentMentionedEvent, ChannelEventMetadata,
    ExistingAgentSessionEvent, NewAgentSessionEvent, ThreadEventMetadata, ThreadMessageKind,
};
use channel_sender::ChannelSender;
use channels::domain::broker_events::ChannelMessagePostedMetadata;
use channels::domain::models::ChannelType;
use chrono::Utc;
use messages::domain::events::MessagePostedMetadata;
use messages::domain::models::MessageParent;
use std::sync::Mutex;

#[test]
fn repository_selection_survives_dispatch_and_older_events_still_decode() {
    let mut wire = serde_json::json!({"bot_id": bot_id::BotId::TEST_A, "session_id": test_session(), "owner": sender().to_string()});
    let old: AgentSessionRequestedEvent = serde_json::from_value(wire.clone()).unwrap();
    assert!(old.repo_url.is_none());
    wire["repo_url"] = serde_json::json!("https://github.com/org/project");
    let event: AgentSessionRequestedEvent = serde_json::from_value(wire).unwrap();
    let work = trigger_to_work(AgentTriggerTopicEvent::New(
        NewAgentSessionEvent::Requested(event),
    ))
    .unwrap();
    assert!(
        matches!(work, TriggerWork::OpenRequested { repo_url: Some(url), .. } if url == "https://github.com/org/project")
    );
}

fn test_session() -> AgentSessionId {
    AgentSessionId::new_from_uuid(Uuid::from_u128(0xA))
}

fn sender() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("asker@example.com").unwrap()
}

/// A channel post in the channel-only shape channel triggers travel in.
fn message(content: &str, thread_id: Option<Uuid>) -> ChannelMessagePostedMetadata {
    ChannelMessagePostedMetadata {
        channel_id: Uuid::from_u128(1),
        message_id: Uuid::from_u128(2),
        thread_id,
        sender: ChannelSender::new_from_user(sender()),
        triggered_by: None,
        channel_type: ChannelType::Public,
        content: content.to_owned(),
        mentions: vec![],
        attachments: vec![],
        created_at: Utc::now(),
    }
}

fn document() -> MessageParent {
    MessageParent::parse("document", "doc-1").unwrap()
}

fn document_message(content: &str, thread_id: Option<Uuid>) -> MessagePostedMetadata {
    MessagePostedMetadata {
        parent: document(),
        message_id: Uuid::from_u128(2),
        thread_id,
        root_id: thread_id.unwrap_or(Uuid::from_u128(2)),
        sender: ChannelSender::new_from_user(sender()),
        triggered_by: None,
        content: content.to_owned(),
        mentions: vec![],
        attachments: vec![],
        created_at: Utc::now(),
    }
}

fn mention(content: &str) -> AgentTriggerTopicEvent {
    AgentTriggerTopicEvent::New(NewAgentSessionEvent::TopLevelMentioned(
        AgentBotMentionedEvent {
            bot_id: bot_id::BotId::TEST_A,
            message: message(content, None),
            context: None,
        },
    ))
}

fn follow_up(content: &str) -> AgentTriggerTopicEvent {
    AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Channel(ChannelEventMetadata {
        bot_id: bot_id::BotId::TEST_A,
        session_id: test_session(),
        kind: ThreadMessageKind::MentionThread,
        message: message(content, Some(Uuid::from_u128(7))),
        context: None,
    }))
}

/// Document triggers arrive in the parent-aware shape and become the same
/// work as channel ones, addressed to the document.
#[test]
fn document_triggers_become_work_on_the_document() {
    let opened =
        AgentTriggerTopicEvent::New(NewAgentSessionEvent::Mentioned(AgentMentionedEvent {
            bot_id: bot_id::BotId::TEST_A,
            message: document_message("summarize this", None),
            context: None,
        }));
    assert_eq!(
        trigger_to_work(opened).expect("a document mention is work"),
        TriggerWork::OpenAndPrompt {
            origin: Box::new(trigger_context::TriggerOrigin::Mentioned {
                by: trigger_context::origin::Caller::Person { user: sender() },
                message_id: Uuid::from_u128(2),
            }),
            reuse_origin_message: false,
            bot: bot_id::BotId::TEST_A,
            sender: sender(),
            parent: document(),
            thread_id: Uuid::from_u128(2),
            message_id: Uuid::from_u128(2),
            content: "summarize this".to_owned(),
            context: None,
        }
    );
    let followed =
        AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Thread(ThreadEventMetadata {
            bot_id: bot_id::BotId::TEST_A,
            session_id: test_session(),
            kind: ThreadMessageKind::Inferred,
            message: document_message("and this", Some(Uuid::from_u128(7))),
            context: None,
        }));
    assert_eq!(
        trigger_to_work(followed).expect("a document follow-up is work"),
        TriggerWork::PromptExisting {
            message_id: Uuid::from_u128(2),
            session: test_session(),
            sender: sender(),
            content: "and this".to_owned(),
            context: None,
        }
    );
}

#[test]
fn a_task_assignment_opens_and_prompts_in_the_task_discussion() {
    let event = AgentTriggerTopicEvent::New(NewAgentSessionEvent::AssignedToTask(
        AgentAssignedToTaskEvent {
            origin: trigger_context::TriggerOrigin::Unknown,
            bot_id: BotId::TEST_A,
            parent: document(),
            discussion_id: Uuid::from_u128(2),
            actor: sender(),
            prompt: "Complete the assigned task".to_owned(),
            context: None,
        },
    ));
    assert_eq!(
        trigger_to_work(event).expect("a task assignment is work"),
        TriggerWork::OpenAndPrompt {
            origin: Box::new(trigger_context::TriggerOrigin::Unknown),
            reuse_origin_message: true,
            bot: BotId::TEST_A,
            sender: sender(),
            parent: document(),
            thread_id: Uuid::from_u128(2),
            message_id: Uuid::from_u128(2),
            content: "Complete the assigned task".to_owned(),
            context: None,
        }
    );
}

#[test]
fn a_mention_becomes_open_and_prompt_rooting_its_own_thread() {
    let work = trigger_to_work(mention("fix the test")).expect("a mention is work");
    assert_eq!(
        work,
        TriggerWork::OpenAndPrompt {
            origin: Box::new(trigger_context::TriggerOrigin::Mentioned {
                by: trigger_context::origin::Caller::Person { user: sender() },
                message_id: Uuid::from_u128(2),
            }),
            reuse_origin_message: false,
            bot: bot_id::BotId::TEST_A,
            sender: sender(),
            parent: messages::domain::models::MessageParent::Channel(Uuid::from_u128(1)),
            thread_id: Uuid::from_u128(2),
            message_id: Uuid::from_u128(2),
            content: "fix the test".to_owned(),
            context: None,
        }
    );
}

#[test]
fn a_follow_up_becomes_prompt_existing() {
    let work = trigger_to_work(follow_up("keep going")).expect("a follow-up is work");
    assert_eq!(
        work,
        TriggerWork::PromptExisting {
            message_id: Uuid::from_u128(2),
            session: test_session(),
            sender: sender(),
            content: "keep going".to_owned(),
            context: None,
        }
    );
}

#[test]
fn an_unattributed_bot_message_is_skipped() {
    let mut event = mention("self talk");
    if let AgentTriggerTopicEvent::New(NewAgentSessionEvent::TopLevelMentioned(mentioned)) =
        &mut event
    {
        mentioned.message.sender = ChannelSender::new_from_bot(bot_id::BotId::TEST_B);
    }
    assert_eq!(trigger_to_work(event), Err(Skipped::NotFromUser));
}

#[test]
fn trigger_filters_name_this_bot_and_every_trigger_event() {
    let filters = trigger_filters([bot_id::BotId::TEST_A]);
    assert_eq!(filters.len(), 1);
    let filter = &filters[0];
    assert_eq!(
        filter.events,
        vec![
            "agent_trigger.new".to_owned(),
            "agent_trigger.existing".to_owned()
        ]
    );
    assert_eq!(
        filter.ids.as_deref(),
        Some([bot_id::BotId::TEST_A.to_string()].as_slice())
    );
}

/// Records executed work instead of doing anything.
#[derive(Default)]
struct RecordingExecutor {
    executed: Mutex<Vec<TriggerWork>>,
    fail: bool,
}

impl WorkExecutor for std::sync::Arc<RecordingExecutor> {
    async fn execute(
        &self,
        work: TriggerWork,
        _details: &mut TriggerDetails,
    ) -> Result<(), crate::dispatch::DispatchError> {
        self.executed.lock().unwrap().push(work);
        if self.fail {
            return Err(crate::dispatch::DispatchError::Api(
                crate::outbound::agent_session::ApiError::Refused {
                    status: reqwest::StatusCode::CONFLICT,
                    message: "response body {token: synthetic-secret} at /private/test/file"
                        .to_owned(),
                },
            ));
        }
        Ok(())
    }
}

#[tokio::test]
async fn a_mention_event_executes() {
    let executor = std::sync::Arc::new(RecordingExecutor::default());

    handle_event(
        Event::new(mention("fix it")),
        &executor,
        &OperationalLogs::default(),
    )
    .await
    .expect("a mention is work");

    assert_eq!(executor.executed.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_skipped_event_is_not_an_error() {
    let executor = std::sync::Arc::new(RecordingExecutor::default());
    let mut event = mention("self talk");
    if let AgentTriggerTopicEvent::New(NewAgentSessionEvent::TopLevelMentioned(mentioned)) =
        &mut event
    {
        mentioned.message.sender = ChannelSender::new_from_bot(bot_id::BotId::TEST_B);
    }

    handle_event(Event::new(event), &executor, &OperationalLogs::default())
        .await
        .expect("skipped events are not errors");

    assert!(executor.executed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn failed_work_is_returned() {
    let executor = std::sync::Arc::new(RecordingExecutor {
        fail: true,
        ..Default::default()
    });

    let (logs, mut next) = OperationalLogs::capture();
    let event = Event::new(mention("fix it"));
    let event_id = event.event_id;

    use opentelemetry::trace::TracerProvider as _;
    use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
    use tracing::instrument::WithSubscriber as _;
    use tracing_subscriber::layer::{Layer as _, SubscriberExt as _};

    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let captured = crate::telemetry::CapturedLogs::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .without_time()
                .with_ansi(false)
                .with_writer(move || writer.clone()),
        )
        .with(
            tracing_opentelemetry::layer()
                .with_tracer(provider.tracer("test"))
                .with_filter(tracing_subscriber::filter::filter_fn(
                    crate::telemetry::exported_span,
                )),
        );
    assert!(
        handle_event(event, &executor, &logs)
            .with_subscriber(subscriber)
            .await
            .is_err()
    );
    let spans = exporter.get_finished_spans().unwrap();
    assert!(
        spans
            .iter()
            .any(|span| span.name == "macrod.trigger.handle")
    );
    assert!(spans.iter().all(|span| span.events.is_empty()));
    assert!(!format!("{spans:?}").contains("synthetic-secret"));
    assert!(captured.text().contains("synthetic-secret"));

    let record = next().expect("one terminal record");
    assert_eq!(record["event_id"], event_id.to_string());
    assert_eq!(record["kind"], "trigger");
    assert_eq!(record["outcome"], "api_refused");
    assert_eq!(record["api_status"], 409);
    let exported = record.to_string();
    for personal in [
        "response body",
        "synthetic-secret",
        "/private/test",
        "fix it",
    ] {
        assert!(!exported.contains(personal));
    }
    assert!(next().is_none());
}

#[test]
fn attributed_bot_mentions_open_and_prompt_with_the_invoking_user() {
    let mut open = mention("fix the test");
    if let AgentTriggerTopicEvent::New(NewAgentSessionEvent::TopLevelMentioned(event)) = &mut open {
        event.message.sender = ChannelSender::new_from_bot(bot_id::MACRO_NEW_BOT_ID);
        event.message.triggered_by = Some(sender().to_string());
    }
    assert!(
        matches!(trigger_to_work(open).unwrap(), TriggerWork::OpenAndPrompt { sender: actor, .. } if actor == sender())
    );
    let mut follow_up = follow_up("continue");
    if let AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Channel(event)) =
        &mut follow_up
    {
        event.message.sender = ChannelSender::new_from_bot(bot_id::MACRO_NEW_BOT_ID);
        event.message.triggered_by = Some(sender().to_string());
    }
    assert!(
        matches!(trigger_to_work(follow_up).unwrap(), TriggerWork::PromptExisting { sender: actor, .. } if actor == sender())
    );
}

#[test]
fn a_mention_tells_the_runtime_what_opened_its_session() {
    let Ok(TriggerWork::OpenAndPrompt { origin, .. }) = trigger_to_work(mention("hello")) else {
        panic!("expected a session to open");
    };

    assert!(matches!(
        *origin,
        trigger_context::TriggerOrigin::Mentioned { .. }
    ));
}

#[test]
fn receipt_lag_is_the_time_since_the_event_id_was_minted() {
    let minted = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_795_000_000);
    let id = Uuid::new_v7(uuid::Timestamp::from_unix(
        uuid::NoContext,
        1_795_000_000,
        0,
    ));

    assert_eq!(
        receipt_lag(id, minted + std::time::Duration::from_millis(56_700)),
        Some(std::time::Duration::from_millis(56_700))
    );
    // This machine's clock behind the service's: no lag rather than a wrong one.
    assert_eq!(
        receipt_lag(id, minted - std::time::Duration::from_secs(1)),
        None
    );
}

/// The values recorded onto spans after they open, as `(field, value)`.
#[derive(Clone, Default)]
pub(crate) struct RecordedFields(std::sync::Arc<Mutex<Vec<(String, String)>>>);

impl RecordedFields {
    /// Collect recorded fields while the returned guard lives.
    pub(crate) fn capture(&self) -> tracing::subscriber::DefaultGuard {
        use tracing_subscriber::layer::SubscriberExt as _;
        tracing::subscriber::set_default(tracing_subscriber::registry().with(self.clone()))
    }

    /// The value recorded for `field`, if any.
    pub(crate) fn get(&self, field: &str) -> Option<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .find(|(name, _)| name == field)
            .map(|(_, value)| value.clone())
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for RecordedFields {
    fn on_record(
        &self,
        _span: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        struct Visitor<'a>(&'a Mutex<Vec<(String, String)>>);
        impl tracing::field::Visit for Visitor<'_> {
            fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
                self.0
                    .lock()
                    .unwrap()
                    .push((field.name().to_owned(), value.to_owned()));
            }
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                self.0
                    .lock()
                    .unwrap()
                    .push((field.name().to_owned(), format!("{value:?}")));
            }
        }
        values.record(&mut Visitor(&self.0));
    }
}

// A span of the test's own: a callsite other tests also hit can have its
// interest cached while no subscriber is set, and miss these records.
fn outcome_span() -> tracing::Span {
    tracing::info_span!(
        "test.outcome",
        outcome = tracing::field::Empty,
        otel.status_code = tracing::field::Empty,
    )
}

#[test]
fn a_failed_outcome_marks_the_span_as_an_error() {
    let fields = RecordedFields::default();
    let _guard = fields.capture();

    record_outcome(&outcome_span(), EventOutcome::Workspace);

    assert_eq!(fields.get("outcome").as_deref(), Some("workspace"));
    assert_eq!(fields.get("otel.status_code").as_deref(), Some("ERROR"));
}

#[test]
fn done_and_skipped_outcomes_leave_the_span_ok() {
    for outcome in [EventOutcome::Ok, EventOutcome::Skipped] {
        let fields = RecordedFields::default();
        let _guard = fields.capture();

        record_outcome(&outcome_span(), outcome);

        assert_eq!(
            fields.get("outcome").as_deref(),
            Some(<&str>::from(outcome))
        );
        assert_eq!(fields.get("otel.status_code"), None);
    }
}

#[test]
fn dispatch_errors_name_their_kind_and_status_never_their_message() {
    let refused =
        crate::dispatch::DispatchError::Api(crate::outbound::agent_session::ApiError::Refused {
            status: reqwest::StatusCode::BAD_GATEWAY,
            message: "a body that must not reach a span".to_owned(),
        });
    assert_eq!(refused.outcome(), EventOutcome::ApiRefused);
    assert_eq!(refused.api_status(), Some(502));

    let workspace = crate::dispatch::DispatchError::Workspace("git: /home/x".to_owned());
    assert_eq!(workspace.outcome(), EventOutcome::Workspace);
    assert_eq!(workspace.api_status(), None);
    assert_eq!(<&str>::from(EventOutcome::ApiRefused), "api_refused");
}

#[tokio::test]
async fn every_terminal_path_records_one_outcome_without_dispatch_data() {
    use crate::dispatch::DispatchError;
    use crate::outbound::agent_session::ApiError;

    struct Once(Mutex<Option<DispatchError>>);
    impl WorkExecutor for Once {
        async fn execute(
            &self,
            _work: TriggerWork,
            _details: &mut TriggerDetails,
        ) -> Result<(), DispatchError> {
            self.0.lock().unwrap().take().map_or(Ok(()), Err)
        }
    }

    let unreachable = reqwest::Client::new()
        .get("invalid")
        .send()
        .await
        .unwrap_err();
    let failures = [
        (
            Some(DispatchError::Workspace(
                "/private/synthetic-repo".to_owned(),
            )),
            "workspace",
        ),
        (
            Some(DispatchError::Api(ApiError::Http(unreachable))),
            "api_unreachable",
        ),
        (
            Some(DispatchError::Api(ApiError::ThreadSessionExists {
                session: None,
            })),
            "api_conflict",
        ),
        (
            Some(DispatchError::Dial(
                tokio_tungstenite::tungstenite::Error::ConnectionClosed,
            )),
            "dial",
        ),
        (None, "ok"),
    ];
    for (error, expected) in failures {
        let event = Event::with_event_id(Uuid::from_u128(1), mention("synthetic-private-prompt"));
        let (logs, mut next) = OperationalLogs::capture();
        let result = handle_event(event, &Once(Mutex::new(error)), &logs).await;

        assert_eq!(result.is_ok(), expected == "ok");
        let record = next().unwrap();
        assert_eq!(record["outcome"], expected);
        assert_eq!(record["sample_rate"], if expected == "ok" { 16 } else { 1 });
        assert!(next().is_none());
        let serialized = record.to_string();
        for denied in ["/private", "synthetic-private", "@example.com", "invalid"] {
            assert!(!serialized.contains(denied), "{serialized}");
        }
    }

    let mut event = mention("synthetic-private-prompt");
    if let AgentTriggerTopicEvent::New(NewAgentSessionEvent::TopLevelMentioned(mentioned)) =
        &mut event
    {
        mentioned.message.sender = ChannelSender::new_from_bot(bot_id::BotId::TEST_B);
    }
    let (logs, mut next) = OperationalLogs::capture();
    handle_event(
        Event::with_event_id(Uuid::from_u128(1), event),
        &Once(Mutex::new(None)),
        &logs,
    )
    .await
    .unwrap();
    let record = next().unwrap();
    assert_eq!(record["outcome"], "skipped");
    assert_eq!(record["sample_rate"], 16);
    assert!(next().is_none());
}

#[tokio::test]
async fn the_exported_handle_span_keeps_only_safe_dispatch_error_fields() {
    use opentelemetry::trace::TracerProvider as _;
    use opentelemetry_sdk::{
        error::OTelSdkResult,
        trace::{SdkTracerProvider, SpanData, SpanExporter},
    };
    use std::sync::Arc;
    use tracing::instrument::WithSubscriber as _;
    use tracing_subscriber::layer::SubscriberExt as _;

    #[derive(Debug)]
    struct Collector(Arc<Mutex<Vec<SpanData>>>);
    impl SpanExporter for Collector {
        async fn export(&self, spans: Vec<SpanData>) -> OTelSdkResult {
            self.0.lock().unwrap().extend(spans);
            Ok(())
        }
    }
    let emitted = Arc::new(Mutex::new(Vec::new()));
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(Collector(emitted.clone()))
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let executor = Arc::new(RecordingExecutor {
        fail: true,
        ..Default::default()
    });
    let logs = OperationalLogs::default();

    assert!(
        handle_event(
            Event::new(mention("synthetic-private-prompt")),
            &executor,
            &logs
        )
        .with_subscriber(subscriber)
        .await
        .is_err()
    );
    let spans = emitted.lock().unwrap();
    let span = spans
        .iter()
        .find(|span| span.name == "macrod.trigger.handle")
        .unwrap();
    let captured = format!("{span:?}");
    for denied in [
        "response body",
        "synthetic-secret",
        "/private/test",
        "synthetic-private-prompt",
    ] {
        assert!(!captured.contains(denied));
    }
    assert!(captured.contains("api_refused"));
}
