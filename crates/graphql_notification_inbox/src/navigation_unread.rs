use std::{sync::Arc, time::Duration};

use attention_feed::domain::{
    live::coalesce,
    models::{FeedError, FeedKey, FeedTrigger, FeedViewer, LiveBatch},
};
use futures::{Stream, StreamExt, future::BoxFuture};
use model_entity::EntityType;
use notification_inbox::domain::models::UnreadRows;
use opentelemetry::{KeyValue, global, metrics::Counter};
use tokio::{sync::mpsc::Receiver, time::Instant};

use crate::context::NotificationInboxGraphqlService;

#[cfg(test)]
mod test;

/// How often a stream that checks for drift compares the counts it
/// maintains with a full count. A full count is the stream's most expensive
/// read, so a check rides on a batch that is recounting anyway, at most this
/// often.
pub(crate) const DRIFT_CHECK_EVERY: Duration = Duration::from_secs(15 * 60);

/// One stream in this many checks for drift. With the interval this keeps
/// the checks' full counts under a tenth of the batches streams answer.
pub(crate) const DRIFT_CHECKED_STREAMS: u32 = 10;

/// How long a stream waits after a Mail count failed before it counts Mail
/// again, so mail that is down is asked at most this often per stream.
pub(crate) const MAIL_RETRY_AFTER: Duration = Duration::from_secs(30);

/// The highest count that changes a label: past it every label is `99+`.
const SHOWN_CAP: u32 = 100;

/// The counts a navigation number is made from.
pub(crate) trait UnreadCounts: Send + Sync {
    /// The unread rows of the viewer's whole inbox.
    fn unread_rows(&self, viewer: FeedViewer) -> BoxFuture<'_, Result<UnreadRows, FeedError>>;

    /// `unread` after `groups` changed.
    fn recount_unread_rows(
        &self,
        viewer: FeedViewer,
        unread: UnreadRows,
        groups: Vec<FeedKey>,
    ) -> BoxFuture<'_, Result<UnreadRows, FeedError>>;

    /// The threads Mail lists as unread Important.
    fn unread_mail(&self, viewer: FeedViewer) -> BoxFuture<'_, Result<u32, FeedError>>;
}

impl<T> UnreadCounts for T
where
    T: NotificationInboxGraphqlService + ?Sized,
{
    fn unread_rows(&self, viewer: FeedViewer) -> BoxFuture<'_, Result<UnreadRows, FeedError>> {
        NotificationInboxGraphqlService::unread_rows(self, viewer)
    }

    fn recount_unread_rows(
        &self,
        viewer: FeedViewer,
        unread: UnreadRows,
        groups: Vec<FeedKey>,
    ) -> BoxFuture<'_, Result<UnreadRows, FeedError>> {
        NotificationInboxGraphqlService::recount_unread_rows(self, viewer, unread, groups)
    }

    fn unread_mail(&self, viewer: FeedViewer) -> BoxFuture<'_, Result<u32, FeedError>> {
        NotificationInboxGraphqlService::unread_mail(self, viewer)
    }
}

/// What the navigation shows as unread: the inbox's rows, which the
/// Notifications and Channels numbers are read from, and Mail's own count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NavigationUnread {
    /// The unread rows of the whole inbox.
    pub(crate) inbox: UnreadRows,
    /// The threads Mail lists as unread Important. `None` until a Mail count
    /// has succeeded.
    pub(crate) mail: Option<u32>,
}

impl NavigationUnread {
    /// Everything a client is sent: the stream sends again only when this
    /// changes.
    fn counts(&self) -> impl PartialEq {
        (
            self.inbox.counts(),
            self.inbox.chat_counts(),
            self.inbox.chat_conversations(),
            self.mail,
        )
    }

    /// The number each view's label is made from, in [`VIEWS`]' order;
    /// `None` for Mail when it has not been counted. Counts past
    /// [`SHOWN_CAP`] all show the same label.
    fn shown(&self) -> [Option<u32>; 3] {
        let notifications: u32 = self.inbox.counts().values().sum();
        [
            Some(notifications.min(SHOWN_CAP)),
            Some(self.inbox.chat_conversations().min(SHOWN_CAP)),
            self.mail.map(|mail| mail.min(SHOWN_CAP)),
        ]
    }
}

/// The views with a number, as the drift metric names them.
const VIEWS: [&str; 3] = ["notifications", "channels", "mail"];

/// Counts drift checks by view and outcome.
struct DriftChecks(Counter<u64>);

impl DriftChecks {
    /// The counter `notification_inbox.unread_drift_checks`.
    fn new() -> Self {
        Self(
            global::meter("graphql_notification_inbox")
                .u64_counter("notification_inbox.unread_drift_checks")
                .with_description(
                    "Checks of a navigation unread count pushed to a client against a full \
                     count, by view and outcome (match or drift).",
                )
                .build(),
        )
    }

    /// Record one check of `sent` against the full count `counted`: one
    /// outcome for each view both hold a number for. Returns whether any
    /// view had drifted.
    fn record(&self, sent: &NavigationUnread, counted: &NavigationUnread) -> bool {
        let mut drifted = false;
        for ((view, sent), counted) in VIEWS.iter().zip(sent.shown()).zip(counted.shown()) {
            let (Some(sent), Some(counted)) = (sent, counted) else {
                continue;
            };
            let outcome = if sent == counted { "match" } else { "drift" };
            drifted |= sent != counted;
            self.0.add(
                1,
                &[
                    KeyValue::new("view", *view),
                    KeyValue::new("outcome", outcome),
                ],
            );
        }
        drifted
    }
}

/// Whether a batch's keys can change what Mail lists: Soup reports a
/// received, read, archived, trashed or relabelled thread under its key.
fn names_mail(groups: &[FeedKey]) -> bool {
    groups
        .iter()
        .any(|group| group.entity().entity_type == EntityType::EmailThread)
}

/// One viewer's counts as a stream maintains them between payloads.
struct Follower<S: ?Sized> {
    /// Where the counts are read.
    counts: Arc<S>,
    /// Whose counts these are.
    viewer: FeedViewer,
    /// The counts as of the last round.
    current: NavigationUnread,
    /// Whether Mail may have changed since `current.mail` was counted.
    mail_stale: bool,
    /// The earliest the next Mail count may run after one failed.
    mail_retry_at: Instant,
    /// How often this stream checks for drift, if it does.
    drift_check_every: Option<Duration>,
    /// When the inbox was last counted in full.
    checked: Instant,
    /// The metric a drift check is recorded on.
    drift_checks: DriftChecks,
}

impl<S> Follower<S>
where
    S: UnreadCounts + ?Sized,
{
    /// Count everything for a stream that is opening. Only the inbox's
    /// count can fail it: without Mail's the stream still serves the other
    /// numbers and counts Mail again later.
    #[tracing::instrument(
        name = "notification_inbox.navigation_unread_open",
        skip_all,
        fields(drift_checked = drift_check_every.is_some()),
        err
    )]
    async fn open(
        counts: Arc<S>,
        viewer: FeedViewer,
        drift_check_every: Option<Duration>,
    ) -> Result<Self, FeedError> {
        let (inbox, mail) = futures::future::join(
            counts.unread_rows(viewer.clone()),
            counts.unread_mail(viewer.clone()),
        )
        .await;
        let mut follower = Self {
            counts,
            viewer,
            current: NavigationUnread {
                inbox: inbox?,
                mail: None,
            },
            mail_stale: true,
            mail_retry_at: Instant::now(),
            drift_check_every,
            checked: Instant::now(),
            drift_checks: DriftChecks::new(),
        };
        follower.take_mail(mail);
        Ok(follower)
    }

    /// Keep a Mail count, or after a failed one keep the last number and
    /// count again no sooner than [`MAIL_RETRY_AFTER`].
    fn take_mail(&mut self, counted: Result<u32, FeedError>) {
        match counted {
            Ok(mail) => {
                self.current.mail = Some(mail);
                self.mail_stale = false;
            }
            Err(error) => {
                tracing::error!(error = ?error, "navigation unread mail count failed");
                self.mail_stale = true;
                self.mail_retry_at = Instant::now() + MAIL_RETRY_AFTER;
            }
        }
    }

    /// Count Mail if it may have changed and a failed count is not being
    /// waited out. Returns whether a count succeeded.
    async fn count_mail_if_due(&mut self) -> bool {
        if !self.mail_stale || Instant::now() < self.mail_retry_at {
            return false;
        }
        let counted = self.counts.unread_mail(self.viewer.clone()).await;
        self.take_mail(counted);
        !self.mail_stale
    }

    /// When to count Mail again without a batch asking: after a failed
    /// count, once its wait is over.
    fn mail_retry(&self) -> Option<Instant> {
        self.mail_stale.then_some(self.mail_retry_at)
    }

    /// Answer one batch of triggers: recount the inbox groups it names, and
    /// Mail when it names an email thread; count everything when changes
    /// may have been missed or a drift check is due.
    #[tracing::instrument(
        name = "notification_inbox.navigation_unread_round",
        skip_all,
        fields(
            invalidated = batch.invalidated,
            groups = batch.keys.len(),
            mail_counted = tracing::field::Empty,
            drift_checked = tracing::field::Empty,
        ),
        err
    )]
    async fn round(&mut self, batch: LiveBatch) -> Result<(), FeedError> {
        self.mail_stale |= batch.invalidated || names_mail(&batch.keys);
        let drift_check_due = !batch.invalidated
            && self
                .drift_check_every
                .is_some_and(|every| self.checked.elapsed() >= every);
        if batch.invalidated {
            // The groups that changed are unknown: count everything.
            self.current.inbox = self.counts.unread_rows(self.viewer.clone()).await?;
            self.checked = Instant::now();
        } else {
            self.current.inbox = self
                .counts
                .recount_unread_rows(self.viewer.clone(), self.current.inbox.clone(), batch.keys)
                .await?;
        }
        let mut mail_counted = self.count_mail_if_due().await;
        if drift_check_due {
            let mut maintained = self.current.clone();
            self.checked = Instant::now();
            self.current.inbox = self.counts.unread_rows(self.viewer.clone()).await?;
            // Mail is compared only when this round had not just counted it
            // and a count for the check succeeds.
            let mail_checked = !mail_counted && {
                self.mail_stale = true;
                self.count_mail_if_due().await
            };
            if !mail_checked {
                maintained.mail = None;
            }
            mail_counted |= mail_checked;
            if self.drift_checks.record(&maintained, &self.current) {
                tracing::warn!(
                    maintained = ?maintained.shown(),
                    counted = ?self.current.shown(),
                    "navigation unread counts drifted from a full count"
                );
            }
        }
        let span = tracing::Span::current();
        span.record("mail_counted", mail_counted);
        span.record("drift_checked", drift_check_due);
        Ok(())
    }

    /// Count Mail again after a failed count's wait.
    #[tracing::instrument(
        name = "notification_inbox.navigation_unread_mail_retry",
        skip_all,
        fields(mail_counted = tracing::field::Empty)
    )]
    async fn retry_mail(&mut self) {
        let mail_counted = self.count_mail_if_due().await;
        tracing::Span::current().record("mail_counted", mail_counted);
    }
}

/// The viewer's navigation counts, kept live: the current counts at once,
/// then again after each burst of `triggers` that changed them.
///
/// Triggers within `window` of a burst's first are answered together, so a
/// stream counts at most once per window however busy its sources are. A
/// batch recounts only the inbox groups it names, and Mail only when it
/// names an email thread; a batch that may have missed changes counts
/// everything. With `drift_check_every`, a batch that long after the last
/// full count also counts everything and records how the maintained counts
/// compared.
///
/// A Mail count that fails does not end the stream: the last Mail number
/// stays (none at first) and Mail is counted again after
/// [`MAIL_RETRY_AFTER`]. The stream ends with the error of an inbox count
/// that failed, or without one when the triggers end; either way what was
/// sent may now be wrong, and the client subscribes again.
pub(crate) fn follow<S>(
    counts: Arc<S>,
    viewer: FeedViewer,
    triggers: Receiver<FeedTrigger>,
    window: Duration,
    drift_check_every: Option<Duration>,
) -> impl Stream<Item = Result<NavigationUnread, FeedError>>
where
    S: UnreadCounts + ?Sized + 'static,
{
    async_stream::try_stream! {
        let mut follower = Follower::open(counts, viewer, drift_check_every).await?;
        let mut sent = follower.current.clone();
        yield sent.clone();

        let batches = coalesce(triggers, window);
        futures::pin_mut!(batches);
        loop {
            let retry = follower.mail_retry();
            let batch = tokio::select! {
                batch = batches.next() => match batch {
                    Some(batch) => Some(batch),
                    None => break,
                },
                () = tokio::time::sleep_until(retry.unwrap_or_else(Instant::now)), if retry.is_some() => None,
            };
            match batch {
                Some(batch) => follower.round(batch).await?,
                None => follower.retry_mail().await,
            }
            // Groups can change without changing a count.
            if follower.current.counts() != sent.counts() {
                sent = follower.current.clone();
                yield sent.clone();
            }
        }
    }
}
