use super::*;
use crate::domain::stream::FeedItem;
use kafka_util::progress::{PartitionProgress, STALE_AFTER};
use rdkafka::message::OwnedMessage;
use tokio::sync::broadcast::error::TryRecvError;

fn sample(received_at: Instant, pending: u64) -> Option<Arc<ProgressSample>> {
    Some(Arc::new(ProgressSample {
        received_at,
        sampled_at: chrono::Utc::now().timestamp(),
        partitions: vec![PartitionProgress {
            topic: "macro.agent_sessions".to_owned(),
            partition: 0,
            broker_up: true,
            position: Some(7),
            pending: Some(pending),
            prefetched: Some(0),
        }],
    }))
}

fn heartbeats_sent(receiver: &mut tokio::sync::broadcast::Receiver<FeedItem>) -> usize {
    let mut sent = 0;
    loop {
        match receiver.try_recv() {
            Ok(FeedItem::Heartbeat) => sent += 1,
            Ok(FeedItem::Event(_)) => panic!("only heartbeats were sent"),
            Err(TryRecvError::Empty) => return sent,
            Err(error) => panic!("{error:?}"),
        }
    }
}

#[test]
fn heartbeats_flow_only_while_the_consumer_is_progressing() {
    let feed = StreamFeed::new(16, 0);
    let (_, mut receiver) = feed.subscribe_after(None);
    let (samples, observed) = watch::channel(None);
    let mut heartbeat = Heartbeat::new(ProgressCheck::new(observed));

    assert_eq!(heartbeat.beat(&feed), Progress::NoSample);
    assert_eq!(heartbeats_sent(&mut receiver), 0);

    samples.send_replace(sample(Instant::now(), 0));
    assert_eq!(heartbeat.beat(&feed), Progress::Progressing);
    assert_eq!(heartbeats_sent(&mut receiver), 1);

    let long_ago = Instant::now().checked_sub(STALE_AFTER).expect("uptime");
    samples.send_replace(sample(long_ago, 0));
    assert_eq!(heartbeat.beat(&feed), Progress::Stale);
    assert_eq!(heartbeats_sent(&mut receiver), 0);

    // The same backlog position in two samples, the check between them.
    samples.send_replace(sample(Instant::now(), 3));
    heartbeat.beat(&feed);
    samples.send_replace(sample(Instant::now(), 5));
    assert_eq!(heartbeat.beat(&feed), Progress::Stuck);
    assert_eq!(heartbeats_sent(&mut receiver), 0);
}

/// Hands out its records once, then fails, ending `consume`.
struct RecordedConsumer(std::sync::Mutex<std::collections::VecDeque<OwnedMessage>>);

impl EventConsumer<DeclaredMacroEvent> for RecordedConsumer {
    type MessageType<'a> = OwnedMessage;

    async fn recv(
        &self,
    ) -> Result<
        macro_event_broker::MessageWrapper<OwnedMessage, DeclaredMacroEvent>,
        rootcause::Report,
    > {
        let next = self.0.lock().expect("records").pop_front();
        next.map(macro_event_broker::MessageWrapper::new)
            .ok_or_else(|| rootcause::report!("no more records"))
    }
}

/// Never asked: only user events resolve workspaces.
#[derive(Clone)]
struct NoWorkspaces;

impl WebhookWorkspaceResolver for NoWorkspaces {
    type Err = anyhow::Error;

    async fn resolve_workspace_ids(
        &self,
        _people: Vec<macro_user_id::user_id::MacroUserIdStr<'static>>,
    ) -> Result<Vec<String>, Self::Err> {
        unimplemented!("no user events here")
    }

    async fn get_user_team_workspace_id(
        &self,
        _user_id: macro_user_id::user_id::MacroUserIdStr<'static>,
    ) -> Result<Option<String>, Self::Err> {
        unimplemented!("no user events here")
    }
}

#[tokio::test]
async fn a_published_candidate_carries_its_records_trace_context() {
    use channels::domain::broker_events::{ChannelDeletedMetadata, ChannelTopicEvent};
    use opentelemetry::trace::TraceContextExt as _;
    use rdkafka::message::{Header, OwnedHeaders, Timestamp};

    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let event =
        macro_event_broker::Event::new(ChannelTopicEvent::Deleted(ChannelDeletedMetadata {
            channel_id: uuid::Uuid::nil(),
            actor: channel_sender::ChannelSender::try_from("macro|owner@example.com".to_string())
                .expect("valid channel sender"),
            participant_user_ids: Vec::new(),
        }));
    let record = |traceparent: Option<&str>| {
        OwnedMessage::new(
            Some(serde_json::to_vec(&event).expect("serializable")),
            Some(b"event-key".to_vec()),
            "macro.channels".to_string(),
            Timestamp::NotAvailable,
            0,
            0,
            traceparent.map(|value| {
                OwnedHeaders::new().insert(Header {
                    key: "traceparent",
                    value: Some(value),
                })
            }),
        )
    };
    let consumer = MacroEventConsumerService::new(RecordedConsumer(std::sync::Mutex::new(
        [
            record(Some(
                "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01",
            )),
            record(None),
        ]
        .into(),
    )));
    let feed = StreamFeed::new(16, 0);
    let (_, mut receiver) = feed.subscribe_after(None);

    let ended = consume(&consumer, &feed, &NoWorkspaces).await;

    assert!(ended.is_err(), "ends when the records run out");
    let mut published = Vec::new();
    while let Ok(item) = receiver.try_recv() {
        match item {
            FeedItem::Event(candidate) => {
                published.push(candidate.trace_context.as_ref().map(|context| {
                    let span = context.span();
                    let parent = span.span_context();
                    (parent.trace_id().to_string(), parent.span_id().to_string())
                }))
            }
            FeedItem::Heartbeat => panic!("no heartbeats here"),
        }
    }
    assert_eq!(
        published,
        vec![
            Some((
                "0af7651916cd43dd8448eb211c80319c".to_string(),
                "b7ad6b7169203331".to_string()
            )),
            None,
        ]
    );
}
