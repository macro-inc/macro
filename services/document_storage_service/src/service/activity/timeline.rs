//! Best-effort realtime delivery is isolated from durable activity ingestion.
use activity_core::timeline::TimelineActivity;
use channels_core::ports::ChannelRepo;
use connection_gateway_client::client::ConnectionGatewayClient;
use futures::StreamExt;
use messages_core::models::MessageParent;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use tokio::sync::mpsc;
use {messages_core::delivery::MessageAudienceAccess, messages_core::delivery::MessageRealtime};

const QUEUE_CAPACITY: usize = 256;
const DELIVERY_CONCURRENCY: usize = 16;

/// One timeline's newly committed activity.
type TimelineActivities = (MessageParent, Vec<TimelineActivityEvent>);

/// Preserve the timeline payload and add the sequence allocated at ingestion.
#[derive(Serialize)]
struct TimelineActivityEvent {
    #[serde(flatten)]
    activity: TimelineActivity,
    #[serde(skip_serializing_if = "Option::is_none")]
    seq: Option<i64>,
}

/// Enqueues committed timeline activity; delivery reaches the same audience as
/// live messages on that parent.
pub(crate) struct TimelinePublisher(mpsc::Sender<TimelineActivities>);

impl TimelinePublisher {
    /// Compose a bounded delivery worker for the service's tracked task lifecycle.
    pub(crate) fn new<R: MessageRealtime, A: MessageAudienceAccess, M: TimelineMembers>(
        client: ConnectionGatewayClient,
        realtime: R,
        access: A,
        members: M,
    ) -> (Self, impl Future<Output = ()> + Send) {
        let (sender, receiver) = mpsc::channel(QUEUE_CAPACITY);
        (
            Self(sender),
            deliver(receiver, client, realtime, access, members),
        )
    }
}

/// The people a parent's live messages reach whether or not they are watching
/// it: a channel's participants. A channel message goes to all of them, so its
/// timeline facts (an agent's request card among them) must too, or a card
/// posted while the viewer's tab stopped pinging appears only after a reload.
pub(crate) trait TimelineMembers: Send + Sync + 'static {
    /// Current members; empty for parents whose messages reach watchers only.
    fn members(
        &self,
        parent: &MessageParent,
    ) -> impl Future<Output = Result<HashSet<String>, rootcause::Report>> + Send;
}

/// A channel's current participants, read the way channel message delivery
/// reads them.
pub(crate) struct ChannelParticipants<R>(pub(crate) R);

impl<R: ChannelRepo> TimelineMembers for ChannelParticipants<R> {
    async fn members(&self, parent: &MessageParent) -> Result<HashSet<String>, rootcause::Report> {
        let MessageParent::Channel(channel_id) = parent else {
            return Ok(HashSet::new());
        };
        let participants = self
            .0
            .get_participants(*channel_id)
            .await
            .map_err(|error| {
                rootcause::report!("failed to read channel participants: {}", error.into())
            })?;
        Ok(participants
            .into_iter()
            .map(|participant| participant.user_id)
            .collect())
    }
}

impl activity_core::ports::ActivityRealtimePublisher for TimelinePublisher {
    async fn publish_recorded(&self, activities: &[activity_core::Activity]) {
        self.publish_recorded_with_receipts(activities, &[]).await;
    }

    async fn publish_recorded_with_receipts(
        &self,
        activities: &[activity_core::Activity],
        receipts: &[activity_core::ports::ActivityReceipt],
    ) {
        let sequences: HashMap<_, _> = receipts
            .iter()
            .filter_map(|receipt| receipt.seq.map(|seq| (receipt.activity_id, seq)))
            .collect();
        // The messages domain decides which timeline, if any, shows a fact.
        let timeline = activities.iter().filter_map(|event| {
            let parent = messages_core::ports::timeline_parent(event)?;
            Some((
                parent,
                vec![TimelineActivityEvent {
                    activity: TimelineActivity::from(event),
                    seq: sequences.get(&event.id).copied(),
                }],
            ))
        });
        for (parent, activities) in by_parent(timeline) {
            // Storage must keep progressing even when realtime delivery is unavailable.
            if let Err(error) = self.0.try_send((parent.clone(), activities)) {
                tracing::warn!(
                    ?error,
                    ?parent,
                    "activity persisted but timeline delivery could not be queued"
                );
            }
        }
    }

    /// Purges accompany entity deletion; no timeline remains to update.
    async fn publish_purged(&self, _purged: &activity_core::PurgedActivity) {}
}

fn by_parent(
    items: impl IntoIterator<Item = TimelineActivities>,
) -> HashMap<MessageParent, Vec<TimelineActivityEvent>> {
    let mut parents = HashMap::<_, Vec<_>>::new();
    for (parent, activities) in items {
        parents.entry(parent).or_default().extend(activities);
    }
    parents
}

async fn deliver<R: MessageRealtime, A: MessageAudienceAccess, M: TimelineMembers>(
    mut receiver: mpsc::Receiver<TimelineActivities>,
    client: ConnectionGatewayClient,
    realtime: R,
    access: A,
    members: M,
) {
    let mut batch = Vec::with_capacity(QUEUE_CAPACITY);
    while receiver.recv_many(&mut batch, QUEUE_CAPACITY).await > 0 {
        futures::stream::iter(by_parent(batch.drain(..)))
            .for_each_concurrent(DELIVERY_CONCURRENCY, |(parent, activities)| {
                deliver_to_viewers(&client, &realtime, &access, &members, parent, activities)
            })
            .await;
    }
}

/// The parent's members and the users watching it, of whom those who can still
/// view it. Either source alone still reaches its users when the other fails.
async fn viewers<R: MessageRealtime, A: MessageAudienceAccess, M: TimelineMembers>(
    realtime: &R,
    access: &A,
    members: &M,
    parent: &MessageParent,
) -> Result<HashSet<String>, rootcause::Report> {
    let (watching, members) = tokio::join!(realtime.subscribers(parent), members.members(parent));
    let candidates = match (watching, members) {
        (Ok(watching), Ok(members)) => watching.into_iter().chain(members).collect(),
        (Ok(found), Err(error)) | (Err(error), Ok(found)) => {
            tracing::warn!(
                ?error,
                ?parent,
                "timeline activity reaches only part of its audience"
            );
            found
        }
        (Err(error), Err(_)) => return Err(error),
    };
    if candidates.is_empty() {
        return Ok(candidates);
    }
    access.viewers(parent, candidates).await
}

/// Like `message_update`, the parent's members and anyone watching it receive
/// the facts, if they can still view it. Anyone else reads them with the
/// timeline.
async fn deliver_to_viewers<R: MessageRealtime, A: MessageAudienceAccess, M: TimelineMembers>(
    client: &ConnectionGatewayClient,
    realtime: &R,
    access: &A,
    members: &M,
    parent: MessageParent,
    activities: Vec<TimelineActivityEvent>,
) {
    let viewers = match viewers(realtime, access, members, &parent).await {
        Ok(viewers) if viewers.is_empty() => return,
        Ok(viewers) => viewers,
        Err(error) => {
            tracing::warn!(
                ?error,
                ?parent,
                "failed to resolve timeline activity viewers"
            );
            return;
        }
    };
    let _ = client
        .batch_send_message(
            "timeline_activity".into(),
            serde_json::json!({ "parent": parent, "activities": activities }),
            viewers
                .into_iter()
                .map(|user| entity_kind::EntityType::User.with_entity_string(user))
                .collect(),
        )
        .await
        .inspect_err(|error| {
            tracing::warn!(?error, ?parent, "failed to deliver timeline activity");
        });
}

#[cfg(test)]
mod test;
