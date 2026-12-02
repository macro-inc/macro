//! Kafka consumer fanning out `user.picture_changed` to the user's contacts.
//!
//! Subscribes to `macro.users` under the `contacts-user-picture` consumer
//! group. Realtime fan-out is best-effort: a user whose fan-out still fails
//! after [`MAX_ATTEMPTS`] is logged and skipped, and undecodable records are
//! logged and skipped, so neither wedges a partition. Records are marked
//! handled only after the batch was handled; shutting down mid-batch leaves it
//! unmarked and it replays on restart (re-notifying is harmless).
//!
//! Bursts are coalesced: after the first record the consumer keeps reading for
//! up to [`BATCH_WINDOW`] (at most [`MAX_BATCH`] records), then fans out once
//! per distinct user in the batch.

#[cfg(test)]
mod test;

use contacts_core::{
    ports::{ContactListReader, ContactsPageRepository, UserPictureNotifier},
    service::picture_fanout::{UserPictureFanout, coalesce_users},
};
use kafka_util::{GroupName, KafkaEventConsumer};
use macro_event_broker_core::{
    MacroEvent as _, MacroEventCollection as _, MacroEventConsumerService,
};
use macro_event_broker_inbound::kafka_event_consumer::KafkaConsumerAdapter;
use macro_user_id::user_id::MacroUserIdStr;
use rdkafka::message::Message;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tracing::Instrument as _;
use user_events::{UserMacroEvent, UserTopicEvent};

/// Consumer group for contact picture fan-out.
struct UserPictureConsumerGroup;

impl GroupName for UserPictureConsumerGroup {
    const GROUP_NAME: &'static str = "contacts-user-picture";
}

type UserPictureKafkaAdapter = KafkaConsumerAdapter<UserPictureConsumerGroup, DeclaredMacroEvent>;
type UserPictureKafkaConsumer =
    MacroEventConsumerService<DeclaredMacroEvent, UserPictureKafkaAdapter>;

macro_event_broker_core::declare_topics!(DeclaredMacroEvent: UserMacroEvent);

/// How long a batch keeps collecting records after its first one.
const BATCH_WINDOW: Duration = Duration::from_millis(250);

/// Most records one batch holds.
const MAX_BATCH: usize = 100;

/// Attempts per user before the fan-out is logged and skipped.
const MAX_ATTEMPTS: u32 = 3;

/// Delay before the first retry; it doubles with each attempt.
const RETRY_BASE_DELAY: Duration = Duration::from_secs(1);

/// The user a `macro.users` event asks to fan out, if any.
pub(crate) fn picture_changed_user(event: &UserTopicEvent) -> Option<MacroUserIdStr<'static>> {
    match event {
        UserTopicEvent::PictureChanged(metadata) => Some(metadata.user_id.clone()),
    }
}

async fn fan_out_with_retries<R, N>(
    fanout: &UserPictureFanout<R, N>,
    user: &MacroUserIdStr<'static>,
) where
    R: ContactsPageRepository + ContactListReader,
    N: UserPictureNotifier,
{
    let mut delay = RETRY_BASE_DELAY;
    for attempt in 1..=MAX_ATTEMPTS {
        if fanout.fan_out(user).await.is_ok() {
            return;
        }
        if attempt == MAX_ATTEMPTS {
            tracing::error!(attempts = MAX_ATTEMPTS, "giving up user picture fan-out");
            return;
        }
        tokio::time::sleep(delay).await;
        delay *= 2;
    }
}

/// The furthest record this consumer stored a mark for on each partition.
type Marked = HashMap<(String, i32), i64>;

/// The records of `messages` to mark: each partition's furthest one, when
/// it is past the furthest mark this consumer stored there (`marked`). A
/// rebalance inside the batch window can deliver a partition's earlier
/// records again after later ones, within this batch or into the next, and
/// marking those would move its mark back.
fn records_to_mark<'a, K: Message + 'a>(
    messages: impl IntoIterator<Item = &'a K>,
    marked: &Marked,
) -> Vec<&'a K> {
    let mut last: HashMap<(&str, i32), &K> = HashMap::new();
    for message in messages {
        last.entry((message.topic(), message.partition()))
            .and_modify(|kept| {
                if message.offset() > kept.offset() {
                    *kept = message;
                }
            })
            .or_insert(message);
    }
    last.into_values()
        .filter(|message| {
            marked
                .get(&(message.topic().to_owned(), message.partition()))
                .is_none_or(|mark| message.offset() > *mark)
        })
        .collect()
}

/// Records whether the mark of `message` was stored. The client refuses a
/// mark on a partition this member no longer owns and forgets the marks it
/// stored there, so a refusal forgets this consumer's too.
fn record_mark<K: Message>(message: &K, stored: bool, marked: &mut Marked) {
    let key = (message.topic().to_owned(), message.partition());
    if stored {
        marked.insert(key, message.offset());
    } else {
        marked.remove(&key);
    }
}

/// Forgets the partitions this member lost (`revoked`): the marks it stored
/// there, and the records of `batch` received before the loss, whose indexes
/// go into `unmarkable`. The client forgot its own marks there, and the
/// partition comes back at the group's committed offset, which another member
/// may have moved past those records.
fn forget_revoked<'a, K: Message + 'a>(
    revoked: &[(String, i32)],
    batch: impl IntoIterator<Item = &'a K>,
    marked: &mut Marked,
    unmarkable: &mut HashSet<usize>,
) {
    if revoked.is_empty() {
        return;
    }
    for key in revoked {
        marked.remove(key);
    }
    for (index, message) in batch.into_iter().enumerate() {
        if revoked
            .iter()
            .any(|(topic, partition)| topic == message.topic() && *partition == message.partition())
        {
            unmarkable.insert(index);
        }
    }
}

/// Run the picture fan-out consumer until `shutdown` resolves.
///
/// Callers should restart on error. Pass `std::future::pending()` as
/// `shutdown` to run until the process exits.
pub async fn run_user_picture_consumer<R, N>(
    brokers: &str,
    deps: Arc<UserPictureFanout<R, N>>,
    shutdown: impl Future<Output = ()> + Send,
) -> Result<(), rootcause::Report>
where
    R: ContactsPageRepository + ContactListReader,
    N: UserPictureNotifier,
{
    let consumer = KafkaEventConsumer::<UserPictureConsumerGroup>::from_env(brokers)?;
    let consumer = KafkaConsumerAdapter::<UserPictureConsumerGroup, ()>::new(consumer)
        .subscribe::<DeclaredMacroEvent>()
        .map_err(|error| rootcause::report!("failed to subscribe to user events: {error:?}"))?;
    let consumer = UserPictureKafkaConsumer::new(consumer);
    tracing::info!(
        topics = ?DeclaredMacroEvent::topics(),
        group = UserPictureConsumerGroup::GROUP_NAME,
        "user picture consumer listening"
    );

    let mut shutdown = std::pin::pin!(shutdown);
    let mut marked = HashMap::new();
    loop {
        let first = tokio::select! {
            _ = &mut shutdown => {
                tracing::info!("user picture consumer shutting down");
                break;
            }
            result = consumer.recv() => result,
        };
        let mut messages = Vec::new();
        // Records received before their partition was lost, by index. A
        // rebalance runs inside a receive, before the record it returns.
        let mut unmarkable = HashSet::new();
        match first {
            Ok(message) => {
                for partition in consumer.inner().take_revoked() {
                    marked.remove(&partition);
                }
                messages.push(message);
            }
            Err(error) => {
                tracing::error!(error = ?error, "kafka receive error");
                continue;
            }
        }
        let deadline = tokio::time::Instant::now() + BATCH_WINDOW;
        while messages.len() < MAX_BATCH {
            match tokio::time::timeout_at(deadline, consumer.recv()).await {
                Ok(Ok(message)) => {
                    forget_revoked(
                        &consumer.inner().take_revoked(),
                        messages.iter().map(|message| &**message.inner()),
                        &mut marked,
                        &mut unmarkable,
                    );
                    messages.push(message);
                }
                Ok(Err(error)) => tracing::error!(error = ?error, "kafka receive error"),
                Err(_) => break,
            }
        }

        // Latest record per user wins: its span parents the fan-out.
        let mut latest = Vec::new();
        for message in &messages {
            let kafka_message = &**message.inner();
            let span =
                kafka_util::consumer_span(kafka_message, UserPictureConsumerGroup::GROUP_NAME);
            match message.decode_payload() {
                Ok(DeclaredMacroEvent::UserMacroEvent(event)) => {
                    if let Some(user) = picture_changed_user(&event.event().event) {
                        latest.push((user, span));
                    }
                }
                Err(error) => tracing::error!(
                    parent: &span,
                    error = ?error,
                    topic = kafka_message.topic(),
                    partition = kafka_message.partition(),
                    offset = kafka_message.offset(),
                    "failed to decode user event"
                ),
            }
        }
        let users = coalesce_users(latest.iter().map(|(user, _)| user.clone()));
        let work = async {
            for user in &users {
                let span = latest
                    .iter()
                    .rev()
                    .find(|(candidate, _)| candidate == user)
                    .map(|(_, span)| span.clone())
                    .unwrap_or_else(tracing::Span::none);
                fan_out_with_retries(&*deps, user).instrument(span).await;
            }
        };
        tokio::select! {
            _ = &mut shutdown => {
                tracing::info!("user picture consumer shutting down mid-batch");
                break;
            }
            () = work => {}
        }
        forget_revoked(
            &consumer.inner().take_revoked(),
            messages.iter().map(|message| &**message.inner()),
            &mut marked,
            &mut unmarkable,
        );
        let markable = messages
            .iter()
            .enumerate()
            .filter(|(index, _)| !unmarkable.contains(index))
            .map(|(_, message)| &**message.inner());
        for message in records_to_mark(markable, &marked) {
            let stored = consumer.inner().mark_handled(message);
            record_mark(message, stored, &mut marked);
        }
    }

    Ok(())
}
