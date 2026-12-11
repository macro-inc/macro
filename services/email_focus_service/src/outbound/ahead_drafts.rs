//! Drafts ahead of time: for a thread whose new mail Focus says needs a
//! reply, ask the email service to draft one as the thread's owner, when the
//! owner has Draft reply. The email service decides whether the owner turned
//! drafts ahead of time on, keeps to the day's cap, and never writes over a
//! draft; this only asks, off the classification path.

use email_service_rpc::api::DraftAheadOutcome;
use email_service_rpc::client::EmailRpcClient;
use email_service_rpc::{CallError, DraftReplies};
use feature_flags_core::FeatureFlags;
use feature_flags_outbound::LocalFeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;
use tokio::sync::Semaphore;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::Instrument;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Drafts asked for at once; each holds a model call of several seconds.
const MAX_CONCURRENT_DRAFTS: usize = 4;
/// Drafts asked for or waiting their turn. Past it a request is dropped, as a
/// failed one is: when mail needing replies arrives faster than drafts are
/// written, the wait would only grow.
const MAX_PENDING_DRAFTS: usize = 64;

/// Draft reply's rollout, which the email service checks too.
pub const DRAFT_REPLY_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_EMAIL_DRAFT_REPLY;

/// Whose threads may be drafted ahead of time.
#[derive(Clone)]
pub enum AheadRollout {
    /// Everyone, for tests that don't exercise the rollout.
    #[cfg(test)]
    Everyone,
    /// Owners with [`DRAFT_REPLY_FLAG`], evaluated locally from definitions
    /// polled for this flag alone, so it can never fail Focus's own flag reads.
    Flagged(LocalFeatureFlags),
}

impl AheadRollout {
    async fn allows(&self, owner: &MacroUserIdStr<'_>) -> bool {
        match self {
            #[cfg(test)]
            Self::Everyone => true,
            Self::Flagged(flags) => flags
                .load(owner)
                .await
                .inspect_err(|error| {
                    tracing::warn!(?error, "draft reply flag unreadable; not asking");
                })
                .is_ok_and(|snapshot| snapshot.is_enabled(DRAFT_REPLY_FLAG)),
        }
    }
}

/// Asks the email service for drafts written ahead of time.
pub struct AheadDrafts<Drafts = EmailRpcClient> {
    inner: Arc<Inner<Drafts>>,
}

impl<Drafts> Clone for AheadDrafts<Drafts> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

struct Inner<Drafts> {
    drafts: Drafts,
    rollout: AheadRollout,
    slots: Arc<Semaphore>,
    pending: Arc<Semaphore>,
    tracker: TaskTracker,
    shutdown: CancellationToken,
}

impl<Drafts: DraftReplies> AheadDrafts<Drafts> {
    /// Ask `drafts`, the process's email service client, for owners
    /// `rollout` allows; requests run on `tracker` and stop at `shutdown`.
    /// Never retried (the client sends a draft once): a repeated request
    /// could repeat a model call, and the next new message asks again.
    pub fn new(
        drafts: Drafts,
        rollout: AheadRollout,
        tracker: TaskTracker,
        shutdown: CancellationToken,
    ) -> Self {
        Self::with_pending_limit(drafts, rollout, tracker, shutdown, MAX_PENDING_DRAFTS)
    }

    fn with_pending_limit(
        drafts: Drafts,
        rollout: AheadRollout,
        tracker: TaskTracker,
        shutdown: CancellationToken,
        pending: usize,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                drafts,
                rollout,
                slots: Arc::new(Semaphore::new(MAX_CONCURRENT_DRAFTS)),
                pending: Arc::new(Semaphore::new(pending)),
                tracker,
                shutdown,
            }),
        }
    }

    /// Ask for a draft for `owner`'s thread in the background, in the
    /// current trace, unless too many already wait.
    pub fn request(&self, owner: MacroUserIdStr<'static>, thread_id: Uuid) {
        let Ok(place) = Arc::clone(&self.inner.pending).try_acquire_owned() else {
            tracing::warn!(%thread_id, "too many drafts ahead of time waiting; dropped one");
            return;
        };
        let inner = Arc::clone(&self.inner);
        let span = tracing::info_span!(
            "email_focus.draft_ahead",
            %thread_id,
            outcome = tracing::field::Empty,
        );
        self.inner.tracker.spawn(
            async move {
                let _place = place;
                let request = async {
                    if !inner.rollout.allows(&owner).await {
                        tracing::Span::current().record("outcome", "not_enabled");
                        return;
                    }
                    let Ok(_slot) = Arc::clone(&inner.slots).acquire_owned().await else {
                        return;
                    };
                    let outcome = inner.send(&owner, thread_id).await;
                    tracing::Span::current().record("outcome", outcome);
                };
                tokio::select! {
                    () = inner.shutdown.cancelled() => {}
                    () = request => {}
                }
            }
            .instrument(span),
        );
    }
}

impl<Drafts: DraftReplies> Inner<Drafts> {
    /// What the request came to, as the span records it.
    async fn send(&self, owner: &MacroUserIdStr<'static>, thread_id: Uuid) -> &'static str {
        match self.drafts.draft_ahead(owner.clone(), thread_id).await {
            Ok(DraftAheadOutcome::Created { .. }) => "created",
            Ok(DraftAheadOutcome::Existing { .. }) => "existing",
            Ok(DraftAheadOutcome::Skipped(reason)) => reason.into(),
            Err(error) => match error.code() {
                Some(code) => {
                    // The code alone: a message can quote the mail.
                    tracing::warn!(code = %code, "draft ahead of time refused");
                    code.into()
                }
                None => {
                    tracing::warn!(error = ?error, "draft ahead of time failed");
                    "failed"
                }
            },
        }
    }
}
