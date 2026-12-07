use super::*;
use activity_core::ports::ActivityRealtimePublisher;
use uuid::Uuid;
use {activity_core::Activity, activity_core::Actor};
use {channels_core::activity::ChannelAction, channels_core::activity::ChannelActivity};

const CHANNEL: Uuid = Uuid::from_u128(10);

fn picture(channel: Uuid, ordinal: u32) -> Activity {
    Activity::from_domain(
        Uuid::from_u128(1),
        ordinal,
        Actor::new_from_user("macro|test@example.com".to_owned().try_into().unwrap()),
        None,
        ChannelActivity {
            channel_id: channel.to_string(),
            action: ChannelAction::PictureChanged,
        },
        chrono::Utc::now(),
    )
}

#[tokio::test]
async fn queue_groups_one_channels_facts_and_ignores_non_timeline_activity() {
    let (sender, mut receiver) = mpsc::channel(QUEUE_CAPACITY);
    let publisher = TimelinePublisher(sender);
    let ignored = Activity::common(
        Uuid::from_u128(2),
        0,
        Actor::new_from_user("macro|test@example.com".to_owned().try_into().unwrap()),
        None,
        activity_core::EntityType::Channel,
        CHANNEL.to_string(),
        activity_core::CommonAction::Edited,
        chrono::Utc::now(),
    );
    let (first, second) = (picture(CHANNEL, 0), picture(CHANNEL, 1));
    publisher
        .publish_recorded(&[first.clone(), second.clone(), ignored])
        .await;
    let (parent, activities, _) = receiver.try_recv().unwrap();
    assert_eq!(parent, MessageParent::Channel(CHANNEL));
    assert_eq!(
        activities.iter().map(|a| a.activity.id).collect::<Vec<_>>(),
        [first.id, second.id]
    );
    assert_eq!(activities[0].activity.action, "picture_changed");
    assert_eq!(activities[0].activity.actor_id, "macro|test@example.com");
    assert!(receiver.try_recv().is_err());
}

#[tokio::test]
async fn timeline_push_carries_each_activitys_committed_sequence() {
    let (sender, mut receiver) = mpsc::channel(QUEUE_CAPACITY);
    let publisher = TimelinePublisher(sender);
    let first = picture(CHANNEL, 0);
    let second = picture(CHANNEL, 1);
    publisher
        .publish_recorded_with_receipts(
            &[first.clone(), second.clone()],
            &[
                activity_core::ports::ActivityReceipt {
                    activity_id: first.id,
                    seq: Some(18),
                },
                activity_core::ports::ActivityReceipt {
                    activity_id: second.id,
                    seq: Some(19),
                },
            ],
        )
        .await;
    let (_, activities, _) = receiver.try_recv().unwrap();
    let payload = serde_json::to_value(activities).unwrap();
    assert_eq!(payload[0]["seq"], 18);
    assert_eq!(payload[1]["seq"], 19);
    assert_eq!(payload[0]["id"], first.id.to_string());
}

#[tokio::test]
async fn full_or_closed_delivery_queue_never_blocks_persistence() {
    let (sender, receiver) = mpsc::channel(1);
    let publisher = TimelinePublisher(sender);
    publisher.publish_recorded(&[picture(CHANNEL, 0)]).await;
    tokio::time::timeout(
        std::time::Duration::from_millis(100),
        publisher.publish_recorded(&[picture(Uuid::from_u128(11), 0)]),
    )
    .await
    .unwrap();
    drop(receiver);
    tokio::time::timeout(
        std::time::Duration::from_millis(100),
        publisher.publish_recorded(&[picture(Uuid::from_u128(12), 0)]),
    )
    .await
    .unwrap();
}

/// Subscribers of one parent; `None` when the gateway cannot say.
struct Watching(Option<HashSet<String>>);
impl MessageRealtime for Watching {
    async fn subscribers(&self, _: &MessageParent) -> Result<HashSet<String>, rootcause::Report> {
        self.0
            .clone()
            .ok_or_else(|| rootcause::report!("error decoding response body"))
    }
    async fn send(
        &self,
        _: &messages_core::ports::MessageEvent,
        _: HashSet<String>,
    ) -> Result<(), rootcause::Report> {
        unreachable!("timeline activity has its own payload")
    }
}

/// The parent's current members.
struct Members(HashSet<String>);
impl TimelineMembers for Members {
    async fn members(&self, _: &MessageParent) -> Result<HashSet<String>, rootcause::Report> {
        Ok(self.0.clone())
    }
}

/// Only `allowed` can still view the parent.
struct Access {
    allowed: HashSet<String>,
    asked: std::sync::Mutex<usize>,
}
impl MessageAudienceAccess for Access {
    async fn viewers(
        &self,
        _: &MessageParent,
        candidates: HashSet<String>,
    ) -> Result<HashSet<String>, rootcause::Report> {
        *self.asked.lock().unwrap() += 1;
        Ok(candidates.intersection(&self.allowed).cloned().collect())
    }
}

fn users(ids: &[&str]) -> HashSet<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

#[tokio::test]
async fn live_activity_reaches_watchers_who_can_still_view() {
    let parent = MessageParent::Channel(CHANNEL);
    let access = Access {
        allowed: users(&["member", "team-viewer"]),
        asked: Default::default(),
    };
    let watching = Watching(Some(users(&["member", "team-viewer", "removed"])));
    assert_eq!(
        viewers(&watching, &access, &Members(HashSet::new()), &parent)
            .await
            .unwrap(),
        users(&["member", "team-viewer"])
    );

    // Nobody watching and no members: nothing to authorize.
    let asked = *access.asked.lock().unwrap();
    assert!(
        viewers(
            &Watching(Some(HashSet::new())),
            &access,
            &Members(HashSet::new()),
            &parent
        )
        .await
        .unwrap()
        .is_empty()
    );
    assert_eq!(*access.asked.lock().unwrap(), asked);
}

#[tokio::test]
async fn delivery_continues_the_trace_that_recorded_the_activity() {
    use opentelemetry::trace::TracerProvider as _;
    use tracing_subscriber::layer::SubscriberExt as _;

    let exporter = opentelemetry_sdk::trace::InMemorySpanExporter::default();
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::Registry::default()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let guard = tracing::subscriber::set_default(subscriber);

    let (sender, mut receiver) = mpsc::channel(QUEUE_CAPACITY);
    let publisher = TimelinePublisher(sender);
    let mut origins = Vec::new();
    for ordinal in 0..2 {
        let recording = tracing::info_span!("kafka.process");
        origins.push(recording.context().span().span_context().clone());
        publisher
            .publish_recorded(&[picture(CHANNEL, ordinal)])
            .instrument(recording)
            .await;
    }
    let mut queued = Vec::new();
    receiver.recv_many(&mut queued, QUEUE_CAPACITY).await;
    let groups = by_parent_with_origins(queued);
    assert_eq!(
        groups.len(),
        1,
        "one channel's activity is delivered together"
    );
    let (_, activities, span) = groups.into_iter().next().unwrap();
    assert_eq!(activities.len(), 2);
    drop(span);
    drop(guard);

    let delivered = exporter
        .get_finished_spans()
        .unwrap()
        .into_iter()
        .find(|span| span.name == "timeline_activity.deliver")
        .expect("delivery span exported");
    assert_eq!(delivered.span_context.trace_id(), origins[0].trace_id());
    assert_eq!(delivered.parent_span_id, origins[0].span_id());
    assert_eq!(
        delivered
            .links
            .iter()
            .map(|link| link.span_context.clone())
            .collect::<Vec<_>>(),
        [origins[1].clone()]
    );
}

/// An agent's request card reaches the channel's people like its messages do,
/// though their tab has stopped pinging the channel (a hidden tab, a lapsed
/// heartbeat).
#[tokio::test]
async fn live_activity_reaches_members_who_are_not_watching() {
    let parent = MessageParent::Channel(CHANNEL);
    let access = Access {
        allowed: users(&["owner", "agent", "team-viewer"]),
        asked: Default::default(),
    };
    assert_eq!(
        viewers(
            &Watching(Some(users(&["team-viewer"]))),
            &access,
            &Members(users(&["owner", "agent"])),
            &parent
        )
        .await
        .unwrap(),
        users(&["owner", "agent", "team-viewer"])
    );
}

/// The gateway failing to list watchers still delivers to the members.
#[tokio::test]
async fn live_activity_reaches_members_when_watchers_are_unknown() {
    let parent = MessageParent::Channel(CHANNEL);
    let access = Access {
        allowed: users(&["owner", "agent"]),
        asked: Default::default(),
    };
    assert_eq!(
        viewers(
            &Watching(None),
            &access,
            &Members(users(&["owner", "agent"])),
            &parent
        )
        .await
        .unwrap(),
        users(&["owner", "agent"])
    );
}
