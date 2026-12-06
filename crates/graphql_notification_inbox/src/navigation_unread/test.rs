use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

use attention_feed::test_support::{entity, viewer};
use notification_inbox::domain::models::{InboxRowType, UnreadRow};
use tokio::sync::mpsc;

use super::*;

/// The window the tests batch triggers over.
const WINDOW: Duration = Duration::from_secs(1);

/// Counts that answer from what the test says is unread, and count how
/// often each is asked.
#[derive(Default)]
struct FakeCounts {
    /// What a full count of the inbox finds.
    inbox: Mutex<UnreadRows>,
    /// What Mail lists as unread.
    mail: AtomicU32,
    /// Recounts hand back what they were given, as if a change were missed.
    recounts_miss: AtomicBool,
    /// Full counts of the inbox.
    full_counts: AtomicU32,
    /// The number of groups each recount was given.
    recounts: Mutex<Vec<usize>>,
    /// Counts of Mail.
    mail_counts: AtomicU32,
}

impl UnreadCounts for FakeCounts {
    fn unread_rows(&self, _viewer: FeedViewer) -> BoxFuture<'_, Result<UnreadRows, FeedError>> {
        self.full_counts.fetch_add(1, Ordering::SeqCst);
        let inbox = self.inbox.lock().unwrap().clone();
        Box::pin(async move { Ok(inbox) })
    }

    fn recount_unread_rows(
        &self,
        _viewer: FeedViewer,
        unread: UnreadRows,
        groups: Vec<FeedKey>,
    ) -> BoxFuture<'_, Result<UnreadRows, FeedError>> {
        self.recounts.lock().unwrap().push(groups.len());
        let inbox = if self.recounts_miss.load(Ordering::SeqCst) {
            unread
        } else {
            self.inbox.lock().unwrap().clone()
        };
        Box::pin(async move { Ok(inbox) })
    }

    fn unread_mail(&self, _viewer: FeedViewer) -> BoxFuture<'_, Result<u32, FeedError>> {
        self.mail_counts.fetch_add(1, Ordering::SeqCst);
        let mail = self.mail.load(Ordering::SeqCst);
        Box::pin(async move { Ok(mail) })
    }
}

impl FakeCounts {
    /// Make `channels` channels unread, each with one top-level message.
    fn unread_channels(&self, channels: u128) {
        let groups = (0..channels)
            .map(|i| {
                let row = UnreadRow {
                    row_type: InboxRowType::ChannelMessages,
                    in_chat: true,
                };
                (channel(i), vec![row])
            })
            .collect::<HashMap<_, _>>();
        *self.inbox.lock().unwrap() = UnreadRows::of(groups);
    }
}

/// The key of channel `n`.
fn channel(n: u128) -> FeedKey {
    FeedKey::new(entity(EntityType::Channel, 0x1000 + n))
}

/// A change to channel `n`.
fn channel_changed(n: u128) -> FeedTrigger {
    FeedTrigger::Changed(vec![channel(n).into_entity()])
}

/// A change to email thread `n`.
fn thread_changed(n: u128) -> FeedTrigger {
    FeedTrigger::Changed(vec![entity(EntityType::EmailThread, 0x2000 + n)])
}

/// The numbers the next payload shows: Notifications, Channels, Mail.
async fn next_shown(
    stream: &mut (impl Stream<Item = Result<NavigationUnread, FeedError>> + Unpin),
) -> [u32; 3] {
    stream.next().await.unwrap().unwrap().shown()
}

#[tokio::test(start_paused = true)]
async fn a_burst_of_changes_is_answered_by_one_recount_and_one_payload() {
    let counts = Arc::new(FakeCounts::default());
    let (send, triggers) = mpsc::channel(4096);
    let stream = follow(counts.clone(), viewer(), triggers, WINDOW);
    futures::pin_mut!(stream);
    assert_eq!(next_shown(&mut stream).await, [0, 0, 0]);

    // A busy second: 1,000 changes over 40 channels and 10 threads.
    counts.unread_channels(40);
    counts.mail.store(7, Ordering::SeqCst);
    for i in 0..1_000 {
        let trigger = if i % 100 == 0 {
            thread_changed(i / 100)
        } else {
            channel_changed(i % 40)
        };
        send.send(trigger).await.unwrap();
    }
    assert_eq!(next_shown(&mut stream).await, [40, 40, 7]);

    assert_eq!(
        *counts.recounts.lock().unwrap(),
        vec![50],
        "one recount of each changed group"
    );
    assert_eq!(
        counts.full_counts.load(Ordering::SeqCst),
        1,
        "only the opening full count"
    );
    assert_eq!(
        counts.mail_counts.load(Ordering::SeqCst),
        2,
        "the opening count and one more"
    );
}

#[tokio::test(start_paused = true)]
async fn sustained_changes_recount_at_most_once_a_window() {
    let counts = Arc::new(FakeCounts::default());
    let (send, triggers) = mpsc::channel(4096);
    let stream = follow(counts.clone(), viewer(), triggers, WINDOW);
    futures::pin_mut!(stream);
    assert_eq!(next_shown(&mut stream).await, [0, 0, 0]);

    // Ten seconds of a change every 10 ms, each making one more channel
    // unread.
    let feed = tokio::spawn({
        let counts = counts.clone();
        async move {
            for i in 0..1_000 {
                counts.unread_channels(i + 1);
                send.send(channel_changed(i)).await.unwrap();
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
    });
    let mut payloads = 0;
    while let Some(payload) = stream.next().await {
        payload.unwrap();
        payloads += 1;
    }
    feed.await.unwrap();

    let recounts = counts.recounts.lock().unwrap().len();
    assert!(
        (1..=11).contains(&recounts),
        "{recounts} recounts in ten seconds"
    );
    assert!(
        payloads <= recounts,
        "{payloads} payloads for {recounts} recounts"
    );
    assert_eq!(counts.full_counts.load(Ordering::SeqCst), 1);
    assert_eq!(
        counts.mail_counts.load(Ordering::SeqCst),
        1,
        "no thread changed"
    );
}

#[tokio::test(start_paused = true)]
async fn mail_is_counted_only_when_a_thread_changed() {
    let counts = Arc::new(FakeCounts::default());
    counts.mail.store(3, Ordering::SeqCst);
    let (send, triggers) = mpsc::channel(16);
    let stream = follow(counts.clone(), viewer(), triggers, WINDOW);
    futures::pin_mut!(stream);
    assert_eq!(next_shown(&mut stream).await, [0, 0, 3]);

    // A thread read on another device arrives as its key.
    counts.mail.store(2, Ordering::SeqCst);
    send.send(thread_changed(1)).await.unwrap();
    assert_eq!(next_shown(&mut stream).await, [0, 0, 2]);
    assert_eq!(counts.mail_counts.load(Ordering::SeqCst), 2);

    counts.unread_channels(1);
    send.send(channel_changed(0)).await.unwrap();
    assert_eq!(next_shown(&mut stream).await, [1, 1, 2]);
    assert_eq!(
        counts.mail_counts.load(Ordering::SeqCst),
        2,
        "a channel change reads no mail"
    );
}

#[tokio::test(start_paused = true)]
async fn missed_changes_count_everything_again() {
    let counts = Arc::new(FakeCounts::default());
    let (send, triggers) = mpsc::channel(16);
    let stream = follow(counts.clone(), viewer(), triggers, WINDOW);
    futures::pin_mut!(stream);
    assert_eq!(next_shown(&mut stream).await, [0, 0, 0]);

    counts.unread_channels(2);
    counts.mail.store(5, Ordering::SeqCst);
    send.send(FeedTrigger::Invalidated).await.unwrap();
    assert_eq!(next_shown(&mut stream).await, [2, 2, 5]);
    assert_eq!(counts.full_counts.load(Ordering::SeqCst), 2);
    assert!(counts.recounts.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_drift_check_replaces_counts_that_missed_a_change() {
    let counts = Arc::new(FakeCounts::default());
    let (send, triggers) = mpsc::channel(16);
    let stream = follow(counts.clone(), viewer(), triggers, WINDOW);
    futures::pin_mut!(stream);
    assert_eq!(next_shown(&mut stream).await, [0, 0, 0]);

    // Three channels and four threads went unread with no trigger, and the
    // recount of the one group named does not see them.
    counts.recounts_miss.store(true, Ordering::SeqCst);
    counts.unread_channels(3);
    counts.mail.store(4, Ordering::SeqCst);

    // A check is due only after `DRIFT_CHECK_EVERY`; the batch that follows
    // it is the one that counts everything.
    tokio::time::sleep(DRIFT_CHECK_EVERY).await;
    send.send(channel_changed(9)).await.unwrap();
    assert_eq!(next_shown(&mut stream).await, [3, 3, 4]);
    assert_eq!(
        counts.full_counts.load(Ordering::SeqCst),
        2,
        "one full count per check"
    );
}

#[test]
fn a_channel_with_several_unread_rows_is_one_conversation() {
    let row = |row_type, in_chat| UnreadRow { row_type, in_chat };
    let inbox = UnreadRows::of(HashMap::from([
        (
            channel(0),
            vec![
                row(InboxRowType::ChannelMention, true),
                row(InboxRowType::ChannelMessages, true),
                row(InboxRowType::ChannelThread, false),
            ],
        ),
        // Replies alone are unread in the inbox, not in Chat.
        (channel(1), vec![row(InboxRowType::ChannelThread, false)]),
    ]));
    let unread = NavigationUnread { inbox, mail: 250 };

    assert_eq!(unread.shown(), [4, 1, 100]);
}
