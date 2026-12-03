//! A user's budget for the streamed sync across streams and server tasks,
//! counted in Redis: how often they may start a stream, and how much page
//! time their streams may spend per hour. Each server task's own limits (one
//! open stream per user, shared page slots) reset with the task; this does
//! not.
//!
//! It guards cost, not access: when Redis cannot answer, the stream runs.

use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use soup_sync_stream::PageCharge;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;
use tokio::time::Instant;
use tracing::{Instrument as _, Span, field::Empty};
use {
    rate_limit_core::RateBudgetPort, rate_limit_core::RateLimitConfig,
    rate_limit_core::RateLimitExceeded, rate_limit_core::RateLimitKey,
};

/// Stream starts per user per minute. One client's second pass streams back
/// to back, 15 to 30 s each with a 2 s pause, about 2 to 4 starts a minute;
/// the key is the user, so several devices, reloads and e2e suites signed in
/// as one user add theirs. Page time below is the cost guard; this only stops
/// a client that restarts in a loop.
const STARTS_PER_MINUTE: u64 = 30;
/// Page time per user per hour, in milliseconds. A large account's whole
/// first and second pass takes a few minutes of page time (about 2.5 minutes
/// for the benchmark's L account on a debug build).
const PAGE_MS_PER_HOUR: u64 = 30 * 60 * 1_000;
/// What a start spends of the page time: just enough to be refused once a
/// page took the hour's last millisecond.
const PAGE_MS_TO_START: u64 = 1;
/// The longest a budget read may take. Past it the budget counts as
/// unavailable and the stream runs, so a slow store never holds a stream.
const STORE_TIMEOUT: Duration = Duration::from_millis(250);
/// The Datadog Agent computes `trace.Internal.*` stats for an internal span
/// only when this attribute is the OTLP integer 1.
const DATADOG_MEASURED: i64 = 1;

fn starts() -> RateLimitConfig {
    RateLimitConfig::new(STARTS_PER_MINUTE, Duration::from_secs(60))
}

fn page_time() -> RateLimitConfig {
    RateLimitConfig::new(PAGE_MS_PER_HOUR, Duration::from_secs(60 * 60))
}

fn starts_key(user: &str) -> RateLimitKey {
    RateLimitKey::builder(&"soup-sync-stream-start")
        .append(&user)
        .finish()
}

fn page_time_key(user: &str) -> RateLimitKey {
    RateLimitKey::builder(&"soup-sync-stream-page-ms")
        .append(&user)
        .finish()
}

/// What charging a page did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Charge {
    Charged,
    /// The hour's page time is spent: the stream ends.
    Spent,
    /// The store did not answer; nothing was charged.
    Unavailable,
}

/// Whether a user may start a stream now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Admission {
    Admitted,
    /// The store did not answer: the stream runs, uncharged.
    Unavailable,
    /// Over budget: ask again after this long.
    Refused {
        retry_after: Duration,
    },
}

/// The budget, over a store of counters that expire with their window.
#[derive(Clone)]
pub(super) struct SyncStreamBudget<B> {
    counters: B,
}

impl<B: RateBudgetPort> SyncStreamBudget<B> {
    pub(super) fn new(counters: B) -> Self {
        Self { counters }
    }

    /// Spends `cost` of `key`'s budget, within [`STORE_TIMEOUT`].
    async fn spend(
        &self,
        key: RateLimitKey,
        config: RateLimitConfig,
        cost: u64,
    ) -> Result<Result<u64, RateLimitExceeded>, Report> {
        tokio::time::timeout(STORE_TIMEOUT, self.counters.spend(key, config, cost))
            .await
            .unwrap_or_else(|_| Err(rootcause::report!("the budget store timed out")))
    }

    /// Counts a stream start. Refused when the user has spent the hour's
    /// page time or started too many this minute. Page time is asked first,
    /// so a start refused for it spends no start: only a stream that can run
    /// counts one.
    #[tracing::instrument(
        name = "soup.sync_stream.budget_admit",
        skip_all,
        fields(
            _dd.measured = DATADOG_MEASURED,
            resource.name = "soup.sync_stream.budget_admit",
            sync.budget_outcome = Empty
        )
    )]
    pub(super) async fn admit(&self, user: &str) -> Admission {
        let span = tracing::Span::current();
        for (key, config, cost, budget) in [
            (
                page_time_key(user),
                page_time(),
                PAGE_MS_TO_START,
                "page_time",
            ),
            (starts_key(user), starts(), 1, "starts"),
        ] {
            match self.spend(key, config, cost).await {
                Ok(Ok(_)) => {}
                Ok(Err(exceeded)) => {
                    span.record("sync.budget_outcome", budget);
                    tracing::warn!(
                        sync.budget = budget,
                        sync.retry_after_s =
                            i64::try_from(exceeded.retry_after.as_secs()).unwrap_or(i64::MAX),
                        "soup sync stream refused: the user's budget is spent"
                    );
                    return Admission::Refused {
                        retry_after: exceeded.retry_after,
                    };
                }
                Err(error) => {
                    span.record("sync.budget_outcome", "unavailable");
                    tracing::warn!(error = ?error, sync.budget = budget, "soup sync stream budget unavailable");
                    return Admission::Unavailable;
                }
            }
        }
        span.record("sync.budget_outcome", "admitted");
        Admission::Admitted
    }

    /// Charges a page's execution time. [`Charge::Spent`] once the hour's
    /// page time is spent: the page that does not fit takes what is left, so
    /// the next start is refused until the window ends.
    #[tracing::instrument(
        name = "soup.sync_stream.budget_charge",
        skip_all,
        fields(
            _dd.measured = DATADOG_MEASURED,
            resource.name = "soup.sync_stream.budget_charge",
            sync.charge_ms = Empty,
            sync.budget_outcome = Empty
        )
    )]
    pub(super) async fn charge(&self, user: &str, ran: Duration) -> Charge {
        let span = tracing::Span::current();
        let ms = u64::try_from(ran.as_millis()).unwrap_or(u64::MAX).max(1);
        span.record("sync.charge_ms", i64::try_from(ms).unwrap_or(i64::MAX));
        let charge = match self.spend(page_time_key(user), page_time(), ms).await {
            Ok(Ok(_)) => Charge::Charged,
            Ok(Err(exceeded)) => {
                let left = exceeded.max_count.saturating_sub(exceeded.current_count);
                if left > 0 {
                    // Best effort: a store that fails now refuses nothing.
                    let _ = self.spend(page_time_key(user), page_time(), left).await;
                }
                Charge::Spent
            }
            Err(_) => Charge::Unavailable,
        };
        span.record(
            "sync.budget_outcome",
            match charge {
                Charge::Charged => "charged",
                Charge::Spent => "spent",
                Charge::Unavailable => "unavailable",
            },
        );
        charge
    }
}

/// One stream's share of the user's budget: charges each page's time once,
/// and stops asking the store for the rest of the stream once it failed to
/// answer, so an outage costs a stream one [`STORE_TIMEOUT`], not one per
/// page.
#[derive(Clone)]
pub(super) struct StreamBudget<B> {
    budget: SyncStreamBudget<B>,
    user: MacroUserIdStr<'static>,
    unavailable: Arc<AtomicBool>,
}

impl<B: RateBudgetPort + Clone> StreamBudget<B> {
    /// The stream's budget after its admission: uncharged from the start
    /// when the store did not answer it.
    pub(super) fn new(
        budget: SyncStreamBudget<B>,
        user: MacroUserIdStr<'static>,
        admission: Admission,
    ) -> Self {
        Self {
            budget,
            user,
            unavailable: Arc::new(AtomicBool::new(admission == Admission::Unavailable)),
        }
    }

    /// `slot`, a page's turn, with its charge, which runs from now: the
    /// page's time counts from when it got its turn. Keeps the current span
    /// for a charge made on drop.
    pub(super) fn turn<T>(&self, slot: T) -> ChargedTurn<B, T> {
        ChargedTurn {
            charge: Some(PendingCharge {
                budget: self.clone(),
                started: Instant::now(),
                span: Span::current(),
            }),
            _slot: slot,
        }
    }

    /// Gives back `turn`'s slot, then charges its page's time.
    pub(super) async fn charge<T>(&self, mut turn: ChargedTurn<B, T>) -> PageCharge {
        let Some(pending) = turn.charge.take() else {
            return PageCharge::Charged;
        };
        let ran = pending.started.elapsed();
        // The slot goes back before the store is asked, so a slow store holds
        // no page slot.
        drop(turn);
        self.charge_time(ran).await
    }

    async fn charge_time(&self, ran: Duration) -> PageCharge {
        if self.unavailable.load(Ordering::Relaxed) {
            return PageCharge::Unavailable;
        }
        match self.budget.charge(self.user.as_ref(), ran).await {
            Charge::Charged => PageCharge::Charged,
            Charge::Spent => PageCharge::Spent,
            Charge::Unavailable => {
                if !self.unavailable.swap(true, Ordering::Relaxed) {
                    super::metrics::METRICS.budget_unavailable();
                    tracing::warn!("soup sync stream budget unavailable; pages run uncharged");
                }
                PageCharge::Unavailable
            }
        }
    }
}

/// A page's turn and the charge for its time. [`StreamBudget::charge`]
/// takes the charge; a turn dropped before that (its stream was dropped
/// mid-page, and the page still ran on the database) charges on drop.
pub(super) struct ChargedTurn<B: RateBudgetPort + Clone, T> {
    charge: Option<PendingCharge<B>>,
    _slot: T,
}

struct PendingCharge<B> {
    budget: StreamBudget<B>,
    started: Instant,
    /// The span the turn was given in, the charge's parent.
    span: Span,
}

impl<B: RateBudgetPort + Clone, T> Drop for ChargedTurn<B, T> {
    fn drop(&mut self) {
        let Some(pending) = self.charge.take() else {
            return;
        };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let ran = pending.started.elapsed();
        let budget = pending.budget;
        runtime.spawn(
            async move {
                budget.charge_time(ran).await;
            }
            .instrument(pending.span),
        );
    }
}

#[cfg(test)]
mod test;
