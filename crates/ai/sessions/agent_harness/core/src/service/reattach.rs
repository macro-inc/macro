//! Restoring the sessions a runtime still serves when it dials in again.
//!
//! A runtime can list hundreds of sessions, and it redials whenever its
//! socket drops, so a dial must never stampede the replica: dormant sessions
//! cost it nothing, idle sessions wait for their next prompt, at most
//! [`MAX_EAGER_PER_DIAL`] recent ones are restored now, every dial on
//! this replica shares [`REATTACH_CONCURRENCY`] permits, each held until the
//! session's ACP restore finishes, and a harness dialing again stops its
//! previous dial from starting more (restores already running finish under
//! their permit). A harness that redials within [`REDIAL_WINDOW`] of an
//! earlier dial lost that connection, so its eager restores shrink
//! ([`EAGER_AFTER_REDIALS`]): a restore burst on a socket that keeps dropping
//! only feeds the loop.

use super::deliver::DialReattach;
use super::*;
use agent_client_protocol::schema::v1::SessionId;
use agent_session_core::connection::ListedSession;
use futures::StreamExt as _;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio_util::sync::CancellationToken;

/// How many sessions this replica attaches and restores at once, across
/// every dial. An attach claims the session and provisions its egress, and
/// its restore replays history over the runtime's socket.
pub(crate) const REATTACH_CONCURRENCY: usize = 8;
/// How many sessions one dial restores now. Sessions with work in flight or
/// waiting are always restored, even past this; the rest of the slots go to
/// the most recently active sessions, and every other one binds on its next
/// prompt or delivery.
pub(crate) const MAX_EAGER_PER_DIAL: usize = 50;
/// How long after one of its dials a harness's next dial counts as a redial.
pub(crate) const REDIAL_WINDOW: std::time::Duration = std::time::Duration::from_secs(5 * 60);
/// How many sessions a dial restores now, indexed by how many earlier dials
/// the harness made within [`REDIAL_WINDOW`] (the last entry for any more).
pub(crate) const EAGER_AFTER_REDIALS: [usize; 3] = [MAX_EAGER_PER_DIAL, 10, 2];
/// How many times a dial tries to restore one session.
const REATTACH_ATTEMPTS: u32 = 3;
/// The delay before the first retry, doubled for each later one, plus up to
/// as much again in jitter so a runtime's sessions do not retry in step.
const REATTACH_RETRY_BASE: std::time::Duration = std::time::Duration::from_secs(2);

/// Numbers dials so a finished dial only forgets itself, not a newer one.
static DIAL_GENERATION: AtomicU64 = AtomicU64::new(0);

/// One harness's dial in progress.
pub(super) struct Dial {
    generation: u64,
    cancelled: CancellationToken,
}

/// Each harness's dials within the last [`REDIAL_WINDOW`] on this replica.
/// A harness's dials land on one replica until it moves, so in memory is
/// enough.
#[derive(Default)]
pub(crate) struct RecentDials {
    dials: DashMap<harness_id::HarnessId, Vec<tokio::time::Instant>>,
}

impl RecentDials {
    /// Record `harness` dialing at `now`, and say how many sessions this
    /// dial restores eagerly.
    pub(crate) fn eager_cap(
        &self,
        harness: harness_id::HarnessId,
        now: tokio::time::Instant,
    ) -> usize {
        let recent = |at: &tokio::time::Instant| now.saturating_duration_since(*at) < REDIAL_WINDOW;
        // Forget harnesses that have not dialed for a window, so the map
        // holds only harnesses dialing now.
        self.dials.retain(|_, dials| dials.iter().any(recent));
        let mut dials = self.dials.entry(harness).or_default();
        dials.retain(recent);
        let earlier = dials.len();
        // Only the count up to the last step matters.
        if dials.len() >= EAGER_AFTER_REDIALS.len() {
            dials.remove(0);
        }
        dials.push(now);
        EAGER_AFTER_REDIALS[earlier.min(EAGER_AFTER_REDIALS.len() - 1)]
    }
}

/// What one dial did with the sessions its runtime listed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ReattachReport {
    /// Restored now: attached and their ACP session reopened.
    pub eager: usize,
    /// Left to bind on their next prompt or delivery, `capped` included.
    pub lazy: usize,
    /// Recently active, but left lazy because the dial had already
    /// restored its cap: [`MAX_EAGER_PER_DIAL`], less for a harness that
    /// keeps redialing (see [`EAGER_AFTER_REDIALS`]).
    pub capped: usize,
    /// Restored however many others were, because work was in flight or
    /// waiting on them; counted in `eager`, `failed` or `abandoned`.
    pub required: usize,
    /// Dormant (see [`crate::model::ListedSessions::dormant`]): left
    /// to their next prompt or delivery without any per-session work.
    pub dormant: usize,
    /// Archived, or not an external session.
    pub skipped: usize,
    /// Not restored after every attempt this dial allowed.
    pub failed: usize,
    /// Not started, or not retried, because the harness disconnected or
    /// dialed again.
    pub abandoned: usize,
    /// Attempts beyond each session's first.
    pub retries: u32,
}

/// How a dial's attempt to restore one listed session ended.
enum Outcome {
    Restored,
    Failed,
    Abandoned,
}

impl ReattachReport {
    fn count(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Restored => self.eager += 1,
            Outcome::Failed => self.failed += 1,
            Outcome::Abandoned => self.abandoned += 1,
        }
    }
}

/// Whether retrying cannot help: the session is gone, refused, archived,
/// held by another replica, or its bot is no longer served by this runtime.
fn is_permanent(error: &HarnessError) -> bool {
    matches!(
        error,
        HarnessError::Disconnected(_)
            | HarnessError::Session(
                AgentSessionError::NotFound(_)
                    | AgentSessionError::Forbidden
                    | AgentSessionError::Archived(_)
                    | AgentSessionError::Disconnected(_)
                    | AgentSessionError::ManagedElsewhere(_)
                    | AgentSessionError::Draining(_)
            )
    )
}

impl<
    Sessions,
    Containers,
    Announcer,
    Runtimes,
    PromptContext,
    PromptComposer,
    Egress,
    Lifecycle,
    Notifier,
>
    AgentHarnessService<
        Sessions,
        Containers,
        Announcer,
        Runtimes,
        PromptContext,
        PromptComposer,
        Egress,
        Lifecycle,
        Notifier,
    >
where
    Sessions: AgentSessionService,
    Containers: ContainerManager,
    Announcer: SessionAnnouncer,
    Runtimes: RuntimeConnections,
    PromptContext: MessagePromptContext,
    PromptComposer: AgentPromptComposer,
    Egress: SandboxEgressProvisioner,
    Lifecycle: AgentSessionLifecyclePublisher,
    Notifier: AgentSessionNotifier,
{
    /// Load the sessions a runtime that dialed in again still serves.
    ///
    /// Only sessions whose bot is bound to `harness` are touched, each on its
    /// own command worker, so a reattach waits behind whatever that session
    /// is already doing. `dial_reattach` classifies each session, reading its
    /// `updated_at` from the listing, and [`MAX_EAGER_PER_DIAL`] bounds how
    /// many recent ones are restored now, fewer when the harness redialed
    /// recently ([`RecentDials`]). A
    /// failed restore is retried with jittered backoff unless retrying cannot
    /// help. One session failing never stops the others.
    #[tracing::instrument(
        name = "agent.runtime.reattach",
        skip_all,
        fields(
            %harness,
            agent.runtime.live_sessions = acp_sessions.len(),
            agent.runtime.reattach_sessions = tracing::field::Empty,
            agent.runtime.reattach_eager_cap = tracing::field::Empty,
            agent.runtime.reattach_eager = tracing::field::Empty,
            agent.runtime.reattach_lazy = tracing::field::Empty,
            agent.runtime.reattach_capped = tracing::field::Empty,
            agent.runtime.reattach_required = tracing::field::Empty,
            agent.runtime.reattach_dormant = tracing::field::Empty,
            agent.runtime.reattach_skipped = tracing::field::Empty,
            agent.runtime.reattach_failures = tracing::field::Empty,
            agent.runtime.reattach_abandoned = tracing::field::Empty,
            agent.runtime.reattach_retries = tracing::field::Empty,
        )
    )]
    pub async fn reattach_live_sessions(
        &self,
        harness: harness_id::HarnessId,
        acp_sessions: Vec<ListedSession>,
        cause: tracing::Span,
    ) -> ReattachReport {
        tracing::Span::current().follows_from(&cause);
        let generation = DIAL_GENERATION.fetch_add(1, Ordering::Relaxed);
        let cancelled = CancellationToken::new();
        if let Some(previous) = self.inner.dials.insert(
            harness,
            Dial {
                generation,
                cancelled: cancelled.clone(),
            },
        ) {
            previous.cancelled.cancel();
        }

        let eager_cap = self
            .inner
            .recent_dials
            .eager_cap(harness, tokio::time::Instant::now());
        tracing::Span::current().record("agent.runtime.reattach_eager_cap", eager_cap);
        let report = self
            .reattach_listed(harness, acp_sessions, eager_cap, &cancelled)
            .await;
        self.inner
            .dials
            .remove_if(&harness, |_, dial| dial.generation == generation);

        let span = tracing::Span::current();
        span.record("agent.runtime.reattach_eager", report.eager);
        span.record("agent.runtime.reattach_lazy", report.lazy);
        span.record("agent.runtime.reattach_capped", report.capped);
        span.record("agent.runtime.reattach_required", report.required);
        span.record("agent.runtime.reattach_dormant", report.dormant);
        span.record("agent.runtime.reattach_skipped", report.skipped);
        span.record("agent.runtime.reattach_failures", report.failed);
        span.record("agent.runtime.reattach_abandoned", report.abandoned);
        span.record("agent.runtime.reattach_retries", report.retries);
        report
    }

    async fn reattach_listed(
        &self,
        harness: harness_id::HarnessId,
        acp_sessions: Vec<ListedSession>,
        eager_cap: usize,
        cancelled: &CancellationToken,
    ) -> ReattachReport {
        let ids: Vec<SessionId> = acp_sessions
            .iter()
            .map(|listed| listed.id.clone())
            .collect();
        let runtime_activity: HashMap<SessionId, chrono::DateTime<chrono::Utc>> = acp_sessions
            .into_iter()
            .filter_map(|listed| Some((listed.id, listed.updated_at?)))
            .collect();
        let listed = match self.inner.runtimes.sessions_on_harness(harness, &ids).await {
            Ok(listed) => listed,
            Err(error) => {
                tracing::error!(error = ?error, "could not resolve a runtime's live sessions");
                return ReattachReport::default();
            }
        };
        tracing::Span::current().record("agent.runtime.reattach_sessions", listed.live.len());

        let mut report = ReattachReport {
            dormant: listed.dormant,
            ..ReattachReport::default()
        };
        let mut required = Vec::new();
        let mut recent = Vec::new();
        let runtime_activity = &runtime_activity;
        let mut classified = futures::stream::iter(listed.live)
            .map(|session_id| async move {
                let class = self
                    .classify(harness, session_id, runtime_activity, cancelled)
                    .await;
                (session_id, class)
            })
            .buffer_unordered(REATTACH_CONCURRENCY);
        while let Some((session_id, class)) = classified.next().await {
            match class {
                Ok(DialReattach::Required) => required.push(session_id),
                Ok(DialReattach::Recent(at)) => recent.push((at, session_id)),
                Ok(DialReattach::Lazy) => report.lazy += 1,
                Ok(DialReattach::Skip) => report.skipped += 1,
                Err(outcome) => report.count(outcome),
            }
        }
        drop(classified);

        report.required = required.len();
        if required.len() > eager_cap {
            tracing::warn!(
                %harness,
                required = required.len(),
                cap = eager_cap,
                "a dial restores more sessions with work in flight than its eager cap"
            );
        }
        recent.sort_unstable_by(|(left, _), (right, _)| right.cmp(left));
        let slots = eager_cap.saturating_sub(required.len());
        report.capped = recent.len().saturating_sub(slots);
        report.lazy += report.capped;
        let eager = required.into_iter().chain(
            recent
                .into_iter()
                .take(slots)
                .map(|(_, session_id)| session_id),
        );

        let outcomes: Vec<(Outcome, u32)> = futures::stream::iter(eager)
            .map(|session_id| self.restore_with_retries(harness, session_id, cancelled))
            .buffer_unordered(REATTACH_CONCURRENCY)
            .collect()
            .await;
        for (outcome, retries) in outcomes {
            report.retries += retries;
            report.count(outcome);
        }
        report
    }

    /// What this dial does with one listed session, or why it decided
    /// nothing.
    async fn classify(
        &self,
        harness: harness_id::HarnessId,
        session_id: AgentSessionId,
        runtime_activity: &HashMap<SessionId, chrono::DateTime<chrono::Utc>>,
        cancelled: &CancellationToken,
    ) -> std::result::Result<DialReattach, Outcome> {
        if cancelled.is_cancelled() || !self.inner.runtimes.is_connected(harness) {
            return Err(Outcome::Abandoned);
        }
        self.inner
            .dial_reattach(session_id, runtime_activity)
            .await
            .map_err(|error| {
                tracing::warn!(error = ?error, %harness, %session_id, "could not decide whether to reattach a live session");
                Outcome::Failed
            })
    }

    /// Restore one listed session, with how many times it was retried.
    async fn restore_with_retries(
        &self,
        harness: harness_id::HarnessId,
        session_id: AgentSessionId,
        cancelled: &CancellationToken,
    ) -> (Outcome, u32) {
        if cancelled.is_cancelled() || !self.inner.runtimes.is_connected(harness) {
            return (Outcome::Abandoned, 0);
        }
        let mut delay = REATTACH_RETRY_BASE;
        let mut retries = 0;
        loop {
            // Cancelling the dial stops it from starting a restore, never
            // from waiting for one: the Reattach runs on the session's worker
            // whatever happens to this future, so its permit stays held until
            // the restore is done.
            let permit = tokio::select! {
                () = cancelled.cancelled() => return (Outcome::Abandoned, retries),
                permit = self.inner.reattach_permits.acquire() => permit,
            };
            let Ok(_permit) = permit else {
                return (Outcome::Abandoned, retries);
            };
            let attempt = self.restore(session_id).await;
            drop(_permit);
            let Err(error) = attempt else {
                return (Outcome::Restored, retries);
            };
            tracing::warn!(error = ?error, %harness, %session_id, retries, "could not reattach a live session");
            if is_permanent(&error) || retries + 1 == REATTACH_ATTEMPTS {
                return (Outcome::Failed, retries);
            }
            if cancelled.is_cancelled() || !self.inner.runtimes.is_connected(harness) {
                return (Outcome::Abandoned, retries);
            }
            let jitter = delay.mul_f64(rand::random::<f64>());
            tokio::select! {
                () = cancelled.cancelled() => return (Outcome::Abandoned, retries),
                () = tokio::time::sleep(delay + jitter) => {}
            }
            delay *= 2;
            retries += 1;
        }
    }

    /// Attach the session on its own worker and wait for its ACP restore.
    async fn restore(&self, session_id: AgentSessionId) -> Result<()> {
        self.execute(session_id, HarnessCommand::Reattach).await?;
        match self.inner.sessions.wait_opened(session_id).await {
            Ok(true) => Ok(()),
            Ok(false) | Err(_) => Err(HarnessError::Handshake(
                "the runtime did not restore the session".to_owned(),
            )),
        }
    }
}
