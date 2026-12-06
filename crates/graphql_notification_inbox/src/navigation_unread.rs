use std::{sync::Arc, time::Duration};

use attention_feed::domain::{
    live::coalesce,
    models::{FeedError, FeedKey, FeedTrigger, FeedViewer},
};
use futures::{Stream, StreamExt, future::BoxFuture};
use model_entity::EntityType;
use notification_inbox::domain::models::UnreadRows;
use opentelemetry::{KeyValue, global, metrics::Counter};
use tokio::{sync::mpsc::Receiver, time::Instant};

use crate::context::NotificationInboxGraphqlService;

#[cfg(test)]
mod test;

/// How often one stream checks the counts it maintains against a full
/// count. A full count is the stream's most expensive read, so a check rides
/// on a batch that is recounting anyway, at most this often.
pub(crate) const DRIFT_CHECK_EVERY: Duration = Duration::from_secs(15 * 60);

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
    /// The threads Mail lists as unread Important.
    pub(crate) mail: u32,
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

    /// The number each view's label is made from, in [`VIEWS`]' order.
    /// Counts past [`SHOWN_CAP`] all show the same label.
    fn shown(&self) -> [u32; 3] {
        let notifications: u32 = self.inbox.counts().values().sum();
        [
            notifications.min(SHOWN_CAP),
            self.inbox.chat_conversations().min(SHOWN_CAP),
            self.mail.min(SHOWN_CAP),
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

    /// Record one check of `sent` against the full count `counted`.
    /// Returns whether any view had drifted.
    fn record(&self, sent: &NavigationUnread, counted: &NavigationUnread) -> bool {
        let mut drifted = false;
        for ((view, sent), counted) in VIEWS.iter().zip(sent.shown()).zip(counted.shown()) {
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

/// The viewer's navigation counts, kept live: the current counts at once,
/// then again after each burst of `triggers` that changed them.
///
/// Triggers within `window` of a burst's first are answered together, so a
/// stream counts at most once per window however busy its sources are. A
/// batch recounts only the inbox groups it names, and Mail only when it
/// names an email thread; a batch that may have missed changes counts
/// everything. The stream ends with the error of a count that failed, or
/// without one when the triggers end; either way what was sent may now be
/// wrong, and the client subscribes again.
pub(crate) fn follow<S>(
    counts: Arc<S>,
    viewer: FeedViewer,
    triggers: Receiver<FeedTrigger>,
    window: Duration,
) -> impl Stream<Item = Result<NavigationUnread, FeedError>>
where
    S: UnreadCounts + ?Sized + 'static,
{
    async_stream::try_stream! {
        let drift_checks = DriftChecks::new();
        let (inbox, mail) = futures::future::try_join(
            counts.unread_rows(viewer.clone()),
            counts.unread_mail(viewer.clone()),
        )
        .await?;
        let mut current = NavigationUnread { inbox, mail };
        let mut sent = current.clone();
        let mut checked = Instant::now();
        yield sent.clone();

        let batches = coalesce(triggers, window);
        futures::pin_mut!(batches);
        while let Some(batch) = batches.next().await {
            if batch.invalidated {
                // The groups that changed are unknown: count everything.
                let (inbox, mail) = futures::future::try_join(
                    counts.unread_rows(viewer.clone()),
                    counts.unread_mail(viewer.clone()),
                )
                .await?;
                current = NavigationUnread { inbox, mail };
                checked = Instant::now();
            } else {
                let mail_changed = names_mail(&batch.keys);
                let inbox = counts
                    .recount_unread_rows(viewer.clone(), current.inbox.clone(), batch.keys)
                    .await?;
                let mail = if mail_changed {
                    counts.unread_mail(viewer.clone()).await?
                } else {
                    current.mail
                };
                current = NavigationUnread { inbox, mail };

                if checked.elapsed() >= DRIFT_CHECK_EVERY {
                    checked = Instant::now();
                    let (inbox, mail) = futures::future::try_join(
                        counts.unread_rows(viewer.clone()),
                        counts.unread_mail(viewer.clone()),
                    )
                    .await?;
                    let counted = NavigationUnread { inbox, mail };
                    if drift_checks.record(&current, &counted) {
                        tracing::warn!(
                            maintained = ?current.shown(),
                            counted = ?counted.shown(),
                            "navigation unread counts drifted from a full count"
                        );
                    }
                    current = counted;
                }
            }
            // Groups can change without changing a count.
            if current.counts() != sent.counts() {
                sent = current.clone();
                yield sent.clone();
            }
        }
    }
}
