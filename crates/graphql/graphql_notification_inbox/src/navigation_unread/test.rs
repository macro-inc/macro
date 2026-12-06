use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

use attention_feed_core::test_support::{entity, viewer};
use notification_inbox_core::models::{InboxRowType, UnreadRow};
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
    /// Whether a count of Mail fails.
    mail_fails: AtomicBool,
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
        let fails = self.mail_fails.load(Ordering::SeqCst);
        Box::pin(async move {
            if fails {
                return Err(FeedError::InvalidInput("mail is down"));
            }
            Ok(mail)
        })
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
    stream
        .next()
        .await
        .unwrap()
        .unwrap()
        .shown()
        .map(|shown| shown.expect("every view counted"))
}

#[tokio::test(start_paused = true)]
async fn a_burst_of_changes_is_answered_by_one_recount_and_one_payload() {
    let counts = Arc::new(FakeCounts::default());
    let (send, triggers) = mpsc::channel(4096);
    let stream = follow(counts.clone(), viewer(), triggers, WINDOW, None);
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
    let stream = follow(counts.clone(), viewer(), triggers, WINDOW, None);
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
    let stream = follow(counts.clone(), viewer(), triggers, WINDOW, None);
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
    let stream = follow(counts.clone(), viewer(), triggers, WINDOW, None);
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
    let stream = follow(
        counts.clone(),
        viewer(),
        triggers,
        WINDOW,
        Some(DRIFT_CHECK_EVERY),
    );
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

#[tokio::test(start_paused = true)]
async fn a_stream_that_does_not_check_for_drift_never_counts_everything_again() {
    let counts = Arc::new(FakeCounts::default());
    let (send, triggers) = mpsc::channel(16);
    let stream = follow(counts.clone(), viewer(), triggers, WINDOW, None);
    futures::pin_mut!(stream);
    assert_eq!(next_shown(&mut stream).await, [0, 0, 0]);

    tokio::time::sleep(DRIFT_CHECK_EVERY * 4).await;
    counts.unread_channels(1);
    send.send(channel_changed(0)).await.unwrap();
    assert_eq!(next_shown(&mut stream).await, [1, 1, 0]);
    assert_eq!(counts.full_counts.load(Ordering::SeqCst), 1);
    assert_eq!(counts.mail_counts.load(Ordering::SeqCst), 1);
}

/// Mail being down must not take the other numbers with it or make the
/// client subscribe again, which would count the whole inbox each time.
#[tokio::test(start_paused = true)]
async fn a_failed_mail_count_keeps_the_stream_and_the_last_number() {
    let counts = Arc::new(FakeCounts::default());
    counts.mail.store(3, Ordering::SeqCst);
    let (send, triggers) = mpsc::channel(16);
    let stream = follow(counts.clone(), viewer(), triggers, WINDOW, None);
    futures::pin_mut!(stream);
    assert_eq!(next_shown(&mut stream).await, [0, 0, 3]);

    // Mail goes down as a thread and a channel change.
    counts.mail_fails.store(true, Ordering::SeqCst);
    counts.mail.store(2, Ordering::SeqCst);
    counts.unread_channels(1);
    send.send(thread_changed(1)).await.unwrap();
    send.send(channel_changed(0)).await.unwrap();
    assert_eq!(next_shown(&mut stream).await, [1, 1, 3]);
    assert_eq!(counts.mail_counts.load(Ordering::SeqCst), 2);

    // Mail is back. A thread change inside the wait asks it nothing; when
    // the wait ends the stream counts it with no further trigger.
    counts.mail_fails.store(false, Ordering::SeqCst);
    send.send(thread_changed(2)).await.unwrap();
    let before = Instant::now();
    assert_eq!(next_shown(&mut stream).await, [1, 1, 2]);
    assert!(before.elapsed() >= MAIL_RETRY_AFTER - WINDOW * 2);
    assert_eq!(counts.mail_counts.load(Ordering::SeqCst), 3);
    assert_eq!(
        counts.full_counts.load(Ordering::SeqCst),
        1,
        "never reopened"
    );
}

#[tokio::test(start_paused = true)]
async fn a_stream_opens_without_mail_and_sends_it_once_counted() {
    let counts = Arc::new(FakeCounts::default());
    counts.mail.store(4, Ordering::SeqCst);
    counts.mail_fails.store(true, Ordering::SeqCst);
    counts.unread_channels(2);
    let (_send, triggers) = mpsc::channel(16);
    let stream = follow(counts.clone(), viewer(), triggers, WINDOW, None);
    futures::pin_mut!(stream);

    let first = stream.next().await.unwrap().unwrap();
    assert_eq!(first.shown(), [Some(2), Some(2), None]);

    // While mail stays down it is asked once per wait, not in a loop.
    let waited = tokio::time::timeout(MAIL_RETRY_AFTER * 3 + WINDOW, stream.next()).await;
    assert!(waited.is_err(), "nothing changed, so nothing is sent");
    assert_eq!(
        counts.mail_counts.load(Ordering::SeqCst),
        4,
        "the opening count and one per wait"
    );

    counts.mail_fails.store(false, Ordering::SeqCst);
    assert_eq!(next_shown(&mut stream).await, [2, 2, 4]);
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
    let unread = NavigationUnread {
        inbox,
        mail: Some(250),
    };

    assert_eq!(unread.shown(), [Some(4), Some(1), Some(100)]);
}
