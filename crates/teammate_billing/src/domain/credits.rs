//! Teammates paused because their payer is out of AI credits, and woken when
//! the payer can spend again.
//!
//! - A brain route that refuses a teammate's model call because its payer
//!   (the agent's creator, else its team's owner: `ai_billing`'s admission)
//!   is out of AI credits opens a pause ([`CreditPauses::paused`]); one is
//!   open per teammate at most. The payer's plan and billing period then are
//!   kept, to tell later what let them spend again.
//! - Every replica sweeps ([`CreditPauses::sweep`], once a [`SWEEP_EVERY`]):
//!   it asks who pays for each paused teammate now, reads each payer's
//!   standing once, and closes the pauses of payers who can spend again (a
//!   conditional close, so of replicas racing one wins). Then it wakes the
//!   teammates of closed pauses not woken yet, claiming each wake first, and
//!   retries a failed wake with backoff, at most [`MAX_WAKE_ATTEMPTS`] times.
//! - The runtime reads its closed pauses ([`CreditPauses::restored_since`])
//!   as `usage.restored` events, by a cursor it keeps.

#[cfg(test)]
mod test;

use std::{collections::HashMap, time::Duration};

use chrono::{DateTime, Utc};
use futures::future::join_all;
use macro_user_id::user_id::MacroUserIdStr;
use opentelemetry::{KeyValue, global, metrics::Counter};
use serde::Serialize;
use tracing::{Level, field::Empty};
use uuid::Uuid;

use super::{models::BillingError, ports::Clock};

/// How often each replica sweeps.
pub const SWEEP_EVERY: Duration = Duration::from_secs(60);

/// The most closed pauses one runtime read returns.
pub const RESTORED_PAGE: i64 = 100;

/// How many payers' standings, or wakes, one sweep reads or sends at once.
pub const SWEEP_CONCURRENCY: usize = 8;

/// The most wakes one sweep claims.
pub const WAKES_PER_SWEEP: i64 = 100;

/// How many times a closed pause's teammate is woken before the sweep gives
/// up; its runtime then reads the event at its next wake. The wait before
/// attempt `n + 1` is `2^n` minutes (1, 2, 4, 8, 16 after the first).
pub const MAX_WAKE_ATTEMPTS: i32 = 6;

/// Why the payer's AI was refused (`ai_billing`'s `DenyReason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
#[cfg_attr(
    feature = "outbound",
    derive(sqlx::Type),
    sqlx(type_name = "teammate_credit_denial", rename_all = "snake_case")
)]
pub enum CreditDenial {
    /// The plan's included AI is used up and no credits remain.
    AllowanceExhausted,
    /// The free plan's month of AI is used up.
    FreeAllowanceExhausted,
    /// The payer's overage cap for the period is reached.
    OverageLimitReached,
    /// An automatic credit reload failed.
    OveragePaymentFailed,
}

/// The payer's plan (`ai_billing`'s `PlanTier`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "outbound",
    derive(sqlx::Type),
    sqlx(type_name = "teammate_payer_plan", rename_all = "snake_case")
)]
pub enum PayerPlan {
    /// No subscription: a free month of AI.
    Free,
    /// Premium.
    Premium,
    /// Business.
    Business,
    /// Max.
    Max,
}

/// What let the payer spend again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, strum::IntoStaticStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
#[cfg_attr(
    feature = "outbound",
    derive(sqlx::Type),
    sqlx(type_name = "usage_restore_reason", rename_all = "snake_case")
)]
pub enum RestoreReason {
    /// In the same plan and billing period: credits bought or reloaded, a
    /// raised overage cap, a repaired reload; or a plan change.
    CreditsAdded,
    /// A paid plan's billing period started over.
    AllowanceReset,
    /// The free plan's month started over.
    MonthRolledOver,
}

/// A teammate refused for credits, as a brain route reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCreditPause {
    /// UUIDv7.
    pub id: Uuid,
    /// The teammate.
    pub agent: MacroUserIdStr<'static>,
    /// Why its payer was refused.
    pub denial: CreditDenial,
    /// When.
    pub paused_at: DateTime<Utc>,
}

/// A metered payer's plan and billing period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayerPeriod {
    /// The plan.
    pub plan: PayerPlan,
    /// The billing period's start.
    pub period_start: DateTime<Utc>,
}

/// An open pause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditPause {
    /// Its id.
    pub id: Uuid,
    /// The teammate.
    pub agent: MacroUserIdStr<'static>,
    /// Why its payer was refused.
    pub denial: CreditDenial,
    /// When.
    pub paused_at: DateTime<Utc>,
    /// The payer's plan and period then; none when that could not be read,
    /// or the payer wasn't metered.
    pub paused_period: Option<PayerPeriod>,
}

/// A closed pause, as the runtime reads it: one `usage.restored` event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageRestored {
    /// UUIDv7 minted at the close: the runtime's cursor. Replicas' clocks
    /// order it, so a cursor assumes their skew stays far under
    /// [`SWEEP_EVERY`].
    pub id: Uuid,
    /// When the sweep found the payer could spend again.
    pub restored_at: DateTime<Utc>,
    /// What changed.
    pub reason: RestoreReason,
    /// What the payer could still spend then, in US cents at provider cost;
    /// none when nothing bounds it (unlimited, or not metered).
    pub remaining_minor: Option<i64>,
}

/// A closed pause whose teammate is still to be woken, claimed by one sweep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimedWake {
    /// The pause.
    pub id: Uuid,
    /// The teammate.
    pub agent: MacroUserIdStr<'static>,
    /// Attempts so far, this one included.
    pub attempts: i32,
}

/// A payer's AI standing, read without admitting work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayerStanding {
    /// Whether new AI work would be admitted now.
    pub admitted: bool,
    /// The metered payer's plan and period; none when their AI isn't
    /// counted.
    pub period: Option<PayerPeriod>,
    /// What the payer can still spend, in US cents at provider cost; none
    /// when nothing bounds it.
    pub remaining_minor: Option<i64>,
}

/// Where pauses are kept.
pub trait CreditPauseStore: Send + Sync + 'static {
    /// The storage error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Open the pause unless the teammate has one open: whether this did.
    fn open(&self, pause: &NewCreditPause) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Keep the payer's plan and period when the pause opened.
    fn set_paused_period(
        &self,
        pause: Uuid,
        period: &PayerPeriod,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Every open pause, oldest first.
    fn open_pauses(&self) -> impl Future<Output = Result<Vec<CreditPause>, Self::Err>> + Send;

    /// Close the pause unless it is already closed: whether this did. Of
    /// replicas closing the same pause at once, one does.
    fn close(
        &self,
        pause: Uuid,
        restored: &UsageRestored,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Claim up to `limit` closed pauses whose teammate is not woken, has had
    /// fewer than [`MAX_WAKE_ATTEMPTS`], and whose backoff since the last
    /// attempt ran out at `now`: each counts an attempt at `now`. A pause one
    /// replica claimed is not claimed by another.
    fn claim_wakes(
        &self,
        now: DateTime<Utc>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<ClaimedWake>, Self::Err>> + Send;

    /// The pause's teammate was woken at `at`.
    fn woken(
        &self,
        pause: Uuid,
        at: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// The teammate's closed pauses after `after` (a closed pause's id), by
    /// id, at most `limit`.
    fn restored(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<Uuid>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<UsageRestored>, Self::Err>> + Send;
}

/// Who pays for a teammate's model calls now.
pub trait Payers: Send + Sync + 'static {
    /// Its creator, else its team's owner; none when it is on no team.
    fn payer_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<MacroUserIdStr<'static>>, rootcause::Report>> + Send;
}

/// Payers' AI standing, as `ai_billing` answers.
pub trait PayerStandings: Send + Sync + 'static {
    /// The payer's standing now.
    fn standing(
        &self,
        payer: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<PayerStanding, rootcause::Report>> + Send;
}

/// Wakes a teammate's computer so its runtime reads what it missed.
pub trait RestoreWakes: Send + Sync + 'static {
    /// Wake the teammate's computer for a closed pause.
    fn wake(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;
}

/// The teammate's id as telemetry records it (`agent_credentials`).
fn telemetry_id(agent: &MacroUserIdStr<'_>) -> String {
    agent_credentials::telemetry_id(agent.as_ref())
}

/// What one sweep did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SweepRound {
    /// Pauses open when it started.
    pub open: usize,
    /// Payers whose standing it read.
    pub payers: usize,
    /// Open pauses whose teammate is on no team: left open.
    pub unseated: usize,
    /// Pauses this replica closed.
    pub restored: usize,
    /// Pauses whose payer still can't spend.
    pub still_paused: usize,
    /// Pauses whose payer or standing could not be read, or whose close
    /// failed: tried again next sweep.
    pub failed: usize,
    /// Teammates woken.
    pub woken: usize,
    /// Wakes that failed: retried with backoff.
    pub wake_failed: usize,
}

/// What let the payer spend again. A new billing period on the same plan
/// resets the allowance (the free month on the free plan); anything else,
/// a plan change included, is credits added. Without the plan at the pause,
/// a period that started after the pause counts as a reset.
pub fn restore_reason(pause: &CreditPause, now: Option<&PayerPeriod>) -> RestoreReason {
    let reset = |plan_free: bool| {
        if plan_free {
            RestoreReason::MonthRolledOver
        } else {
            RestoreReason::AllowanceReset
        }
    };

    match (pause.paused_period, now) {
        (Some(then), Some(now))
            if then.plan == now.plan && now.period_start > then.period_start =>
        {
            reset(now.plan == PayerPlan::Free)
        }
        (None, Some(now)) if now.period_start > pause.paused_at => {
            reset(pause.denial == CreditDenial::FreeAllowanceExhausted)
        }
        _ => RestoreReason::CreditsAdded,
    }
}

/// The counters credit pauses keep.
struct Metrics {
    paused: Counter<u64>,
    restored: Counter<u64>,
    sweep_failures: Counter<u64>,
    wakes: Counter<u64>,
}

impl Metrics {
    fn new() -> Self {
        let meter = global::meter("teammate_billing");
        Self {
            paused: meter.u64_counter("teammate.usage.paused").build(),
            restored: meter.u64_counter("teammate.usage.restored").build(),
            sweep_failures: meter.u64_counter("teammate.usage.sweep_failures").build(),
            wakes: meter.u64_counter("teammate.usage.restore_wakes").build(),
        }
    }
}

/// Pauses for credits and their restoring.
pub struct CreditPauses<S, Y, P, C> {
    store: S,
    payers: Y,
    standings: P,
    clock: C,
    metrics: Metrics,
}

impl<S, Y, P, C> CreditPauses<S, Y, P, C>
where
    S: CreditPauseStore,
    Y: Payers,
    P: PayerStandings,
    C: Clock,
{
    /// Compose the service.
    pub fn new(store: S, payers: Y, standings: P, clock: C) -> Self {
        Self {
            store,
            payers,
            standings,
            clock,
            metrics: Metrics::new(),
        }
    }

    /// A brain route refused the teammate's model call because `payer` is
    /// out of AI credits: open its pause, unless one is open, keeping the
    /// payer's plan and period. Whether this opened it.
    #[tracing::instrument(
        name = "teammate.credits.pause",
        skip_all,
        fields(
            agent.user.id = %telemetry_id(agent),
            denial = <&'static str>::from(denial),
            opened = Empty,
            paused_period = Empty,
        ),
        err(level = Level::WARN)
    )]
    pub async fn paused(
        &self,
        agent: &MacroUserIdStr<'static>,
        payer: &MacroUserIdStr<'static>,
        denial: CreditDenial,
    ) -> Result<bool, BillingError> {
        let span = tracing::Span::current();
        let id = Uuid::now_v7();
        let opened = self
            .store
            .open(&NewCreditPause {
                id,
                agent: agent.clone(),
                denial,
                paused_at: self.clock.now(),
            })
            .await
            .map_err(BillingError::internal)?;
        span.record("opened", opened);
        self.metrics.paused.add(
            1,
            &[
                KeyValue::new("denial", <&'static str>::from(denial)),
                KeyValue::new("outcome", if opened { "opened" } else { "already" }),
            ],
        );
        if !opened {
            return Ok(false);
        }

        // Kept to tell later what let the payer spend again; a pause without
        // it still closes, its reason read from the period alone.
        let kept = match self.standings.standing(payer).await {
            Ok(PayerStanding {
                period: Some(period),
                ..
            }) => match self.store.set_paused_period(id, &period).await {
                Ok(()) => "kept",
                Err(error) => {
                    tracing::warn!(error = ?error, "could not keep a paused payer's plan");
                    "failed"
                }
            },
            Ok(PayerStanding { period: None, .. }) => "unmetered",
            Err(error) => {
                tracing::warn!(error = ?error, "could not read a paused payer's plan");
                "failed"
            }
        };
        span.record("paused_period", kept);
        Ok(true)
    }

    /// One sweep: close the pauses of payers who can spend again, then wake
    /// the teammates of closed pauses still owed a wake. A pause or wake that
    /// fails is tried again by a later sweep.
    #[tracing::instrument(
        name = "teammate.credits.sweep",
        skip_all,
        fields(
            open = Empty,
            payers = Empty,
            unseated = Empty,
            restored = Empty,
            still_paused = Empty,
            failed = Empty,
            woken = Empty,
            wake_failed = Empty,
        ),
        err
    )]
    pub async fn sweep<W: RestoreWakes>(&self, wakes: &W) -> Result<SweepRound, BillingError> {
        let mut round = self.close_restored().await?;
        self.wake_restored(wakes, &mut round).await?;

        let span = tracing::Span::current();
        span.record("open", round.open);
        span.record("payers", round.payers);
        span.record("unseated", round.unseated);
        span.record("restored", round.restored);
        span.record("still_paused", round.still_paused);
        span.record("failed", round.failed);
        span.record("woken", round.woken);
        span.record("wake_failed", round.wake_failed);
        if round.failed > 0 {
            self.metrics
                .sweep_failures
                .add(u64::try_from(round.failed).unwrap_or(u64::MAX), &[]);
        }
        Ok(round)
    }

    /// Close each open pause whose payer, asked now, can spend again. Each
    /// payer's standing is read once.
    async fn close_restored(&self) -> Result<SweepRound, BillingError> {
        let pauses = self
            .store
            .open_pauses()
            .await
            .map_err(BillingError::internal)?;
        let mut round = SweepRound {
            open: pauses.len(),
            ..SweepRound::default()
        };

        // Who pays for each paused teammate now, the pauses grouped by payer.
        let mut by_payer: HashMap<MacroUserIdStr<'static>, Vec<&CreditPause>> = HashMap::new();
        for pause in &pauses {
            match self.payers.payer_of(&pause.agent).await {
                Ok(Some(payer)) => by_payer.entry(payer).or_default().push(pause),
                Ok(None) => round.unseated += 1,
                Err(error) => {
                    tracing::warn!(
                        error = ?error,
                        agent.user.id = %telemetry_id(&pause.agent),
                        "could not tell who pays for a paused teammate"
                    );
                    round.failed += 1;
                }
            }
        }
        round.payers = by_payer.len();

        // Each payer's standing, a few at once.
        let by_payer: Vec<_> = by_payer.into_iter().collect();
        let mut standings = Vec::with_capacity(by_payer.len());
        for batch in by_payer.chunks(SWEEP_CONCURRENCY) {
            let mut reads = Vec::with_capacity(batch.len());
            for (payer, _) in batch {
                reads.push(self.standings.standing(payer));
            }
            let read = join_all(reads).await;
            standings.extend(batch.iter().map(|(_, pauses)| pauses).zip(read));
        }

        for (pauses, standing) in standings {
            let standing = match standing {
                Ok(standing) => standing,
                Err(error) => {
                    tracing::warn!(error = ?error, pauses = pauses.len(), "could not read a paused payer's standing");
                    round.failed += pauses.len();
                    continue;
                }
            };
            if !standing.admitted {
                round.still_paused += pauses.len();
                continue;
            }
            for pause in pauses {
                self.close(pause, &standing, &mut round).await;
            }
        }
        Ok(round)
    }

    /// Close one pause of a payer who can spend again.
    async fn close(&self, pause: &CreditPause, standing: &PayerStanding, round: &mut SweepRound) {
        let restored = UsageRestored {
            id: Uuid::now_v7(),
            restored_at: self.clock.now(),
            reason: restore_reason(pause, standing.period.as_ref()),
            remaining_minor: standing.remaining_minor,
        };
        match self.store.close(pause.id, &restored).await {
            Ok(true) => {
                round.restored += 1;
                self.metrics.restored.add(
                    1,
                    &[KeyValue::new(
                        "reason",
                        <&'static str>::from(restored.reason),
                    )],
                );
            }
            // Another replica closed it first.
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(
                    error = ?error,
                    agent.user.id = %telemetry_id(&pause.agent),
                    "could not close a teammate's credit pause"
                );
                round.failed += 1;
            }
        }
    }

    /// Wake the teammates of closed pauses this sweep claims, a few at once.
    async fn wake_restored<W: RestoreWakes>(
        &self,
        wakes: &W,
        round: &mut SweepRound,
    ) -> Result<(), BillingError> {
        let claimed = self
            .store
            .claim_wakes(self.clock.now(), WAKES_PER_SWEEP)
            .await
            .map_err(BillingError::internal)?;
        let mut outcomes = Vec::with_capacity(claimed.len());
        for batch in claimed.chunks(SWEEP_CONCURRENCY) {
            let mut sent = Vec::with_capacity(batch.len());
            for wake in batch {
                sent.push(wakes.wake(&wake.agent));
            }
            outcomes.extend(batch.iter().zip(join_all(sent).await));
        }

        for (wake, outcome) in outcomes {
            let agent = telemetry_id(&wake.agent);
            let result = match outcome {
                Ok(()) => match self.store.woken(wake.id, self.clock.now()).await {
                    Ok(()) => {
                        round.woken += 1;
                        "woken"
                    }
                    // Woken, but on record as owed: the next attempt wakes
                    // it again, which a running computer shrugs off.
                    Err(error) => {
                        tracing::warn!(error = ?error, agent.user.id = %agent, "could not record a teammate's wake");
                        round.wake_failed += 1;
                        "unrecorded"
                    }
                },
                Err(error) if wake.attempts >= MAX_WAKE_ATTEMPTS => {
                    tracing::error!(
                        error = ?error,
                        agent.user.id = %agent,
                        attempts = wake.attempts,
                        "gave up waking a teammate whose payer can spend again; it reads it at its next wake"
                    );
                    round.wake_failed += 1;
                    "gave_up"
                }
                Err(error) => {
                    tracing::warn!(
                        error = ?error,
                        agent.user.id = %agent,
                        attempts = wake.attempts,
                        "could not wake a teammate whose payer can spend again; retrying"
                    );
                    round.wake_failed += 1;
                    "failed"
                }
            };
            self.metrics
                .wakes
                .add(1, &[KeyValue::new("outcome", result)]);
        }
        Ok(())
    }

    /// The teammate's closed pauses after `after`, oldest first, at most
    /// [`RESTORED_PAGE`].
    #[tracing::instrument(
        name = "teammate.credits.restored_read",
        skip_all,
        fields(events = Empty),
        err(level = Level::WARN)
    )]
    pub async fn restored_since(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<Uuid>,
    ) -> Result<Vec<UsageRestored>, BillingError> {
        let events = self
            .store
            .restored(agent, after, RESTORED_PAGE)
            .await
            .map_err(BillingError::internal)?;
        tracing::Span::current().record("events", events.len());
        Ok(events)
    }
}
