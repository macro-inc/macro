//! Teammates paused because their payer is out of AI credits
//! (`teammate_billing_core::credits`): the brain routes open a pause at
//! the refusal, every replica sweeps the open ones a minute, a payer who can
//! spend again wakes the teammate's computer, and the runtime reads its
//! `usage.restored` events from `POST /brain/teammate/usage-restored`.

#[cfg(test)]
mod test;

use std::{future::Future, pin::Pin, sync::Arc};

use agent_credentials::rollout::PgAgentCreators;
use ai_usage_core::AiFeature;
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use computer_wake_client::WakeCause;
use macro_user_id::user_id::MacroUserIdStr;
use tracing::{Instrument, field::Empty};
use uuid::Uuid;
use {
    ai_billing_core::AiAdmissionError, ai_billing_core::AiStandingReader,
    ai_billing_core::DenyReason, ai_billing_core::PlanTier,
};
use {
    teammate_billing_core::credits::CreditDenial, teammate_billing_core::credits::CreditPauses,
    teammate_billing_core::credits::PayerPeriod, teammate_billing_core::credits::PayerPlan,
    teammate_billing_core::credits::PayerStanding, teammate_billing_core::credits::PayerStandings,
    teammate_billing_core::credits::Payers, teammate_billing_core::credits::RestoreReason,
    teammate_billing_core::credits::RestoreWakes, teammate_billing_core::credits::SWEEP_EVERY,
    teammate_billing_core::credits::UsageRestored, teammate_billing_core::ports::SystemClock,
    teammate_billing_outbound::pg_credit_pauses::PgCreditPauses,
};

use super::{TeammateRoutes, caller, refusal};
use crate::computers::agent_wake::CoalescedWaker;

/// Credit pauses as the harness runs them.
pub(crate) type Pauses = CreditPauses<PgCreditPauses, SeatPayers, AiStandings, SystemClock>;

/// Compose credit pauses: who pays from the teammates' seats, payers'
/// standing from `ai_billing`.
pub(crate) fn credit_pauses(
    pool: sqlx::PgPool,
    standings: Arc<dyn AiStandingReader>,
) -> Arc<Pauses> {
    Arc::new(CreditPauses::new(
        PgCreditPauses::new(pool.clone()),
        SeatPayers(PgAgentCreators::new(pool)),
        AiStandings(standings),
        SystemClock,
    ))
}

/// Sweep every [`SWEEP_EVERY`] on `tasks` until `shutdown`, waking teammates
/// through `waker`; each round is its own span (`teammate.credits.sweep`),
/// its failure logged there. Only a replica that runs the computer operator
/// sweeps: one without it could close a pause but never wake its teammate.
pub(crate) fn spawn_sweep(
    pauses: Arc<Pauses>,
    waker: Arc<CoalescedWaker>,
    tasks: &tokio_util::task::TaskTracker,
    shutdown: tokio_util::sync::CancellationToken,
) {
    let wakes = ComputerWakes(waker);
    tasks.spawn(async move {
        let mut every = tokio::time::interval(SWEEP_EVERY);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                () = shutdown.cancelled() => return,
                _ = every.tick() => {}
            }
            // The round's span records its error.
            let _ = pauses.sweep(&wakes).await;
        }
    });
}

/// Who pays for a teammate now: its creator, else its team's owner, as
/// admission bills it (`PgAgentCreators::seat_of`).
pub(crate) struct SeatPayers(PgAgentCreators);

impl Payers for SeatPayers {
    async fn payer_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<MacroUserIdStr<'static>>, rootcause::Report> {
        Ok(self.0.seat_of(agent).await?.map(|seat| seat.creator))
    }
}

/// Payers' standing as admission answers for a teammate's model calls.
pub(crate) struct AiStandings(Arc<dyn AiStandingReader>);

impl PayerStandings for AiStandings {
    async fn standing(
        &self,
        payer: &MacroUserIdStr<'_>,
    ) -> Result<PayerStanding, rootcause::Report> {
        let standing = self
            .0
            .standing(payer, AiFeature::AgentSession)
            .await
            .map_err(|error| rootcause::report!("{error}"))?;
        Ok(PayerStanding {
            admitted: standing.refused.is_none(),
            period: standing.metered.map(|metered| PayerPeriod {
                plan: plan_of(metered.tier),
                period_start: metered.period_start,
            }),
            remaining_minor: standing.metered.and_then(|metered| metered.remaining_cents),
        })
    }
}

/// Teammates' computers, woken through the operator.
pub(crate) struct ComputerWakes(Arc<CoalescedWaker>);

impl RestoreWakes for ComputerWakes {
    async fn wake(&self, agent: &MacroUserIdStr<'static>) -> Result<(), rootcause::Report> {
        self.0
            .wake(agent, WakeCause::UsageRestored)
            .await
            .map(|_| ())
            .map_err(|error| rootcause::report!("{error:?}"))
    }
}

/// The pause a denial opens.
pub(crate) fn denial_of(reason: DenyReason) -> CreditDenial {
    match reason {
        DenyReason::AllowanceExhausted => CreditDenial::AllowanceExhausted,
        DenyReason::FreeAllowanceExhausted => CreditDenial::FreeAllowanceExhausted,
        DenyReason::OverageLimitReached => CreditDenial::OverageLimitReached,
        DenyReason::OveragePaymentFailed => CreditDenial::OveragePaymentFailed,
    }
}

/// The plan a pause keeps.
fn plan_of(tier: PlanTier) -> PayerPlan {
    match tier {
        PlanTier::Free => PayerPlan::Free,
        PlanTier::Premium => PayerPlan::Premium,
        PlanTier::Business => PayerPlan::Business,
        PlanTier::Max => PayerPlan::Max,
    }
}

/// Where a brain route reports that it refused a teammate's model call
/// because its payer is out of AI credits. Object-safe: every brain route
/// holds an `Arc<dyn CreditPauseRecorder>`.
pub(crate) trait CreditPauseRecorder: Send + Sync + 'static {
    /// Open the teammate's pause, unless one is open. A failure is logged
    /// here; the refusal stands either way.
    fn out_of_credits<'a>(
        &'a self,
        agent: &'a MacroUserIdStr<'static>,
        payer: &'a MacroUserIdStr<'static>,
        reason: DenyReason,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>>;
}

impl CreditPauseRecorder for Pauses {
    fn out_of_credits<'a>(
        &'a self,
        agent: &'a MacroUserIdStr<'static>,
        payer: &'a MacroUserIdStr<'static>,
        reason: DenyReason,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(async move {
            // The pause's span records its error.
            let _ = self.paused(agent, payer, denial_of(reason)).await;
        })
    }
}

/// After admission refused a teammate's payer: the denial, once the
/// teammate's pause is opened, when the payer is out of credits; none when
/// admission could not be checked.
pub(crate) async fn refused_for_credits(
    pauses: &dyn CreditPauseRecorder,
    agent: &MacroUserIdStr<'static>,
    payer: &MacroUserIdStr<'static>,
    error: AiAdmissionError,
) -> Option<DenyReason> {
    let AiAdmissionError::Denied(reason) = error else {
        return None;
    };
    pauses.out_of_credits(agent, payer, reason).await;
    Some(reason)
}

/// The runtime's cursor: the last event it handled.
#[derive(serde::Deserialize)]
pub(super) struct RestoredQuery {
    after: Option<Uuid>,
}

/// What the payer could still spend.
#[derive(serde::Serialize)]
struct Remaining {
    /// US cents at provider cost.
    minor: i64,
    currency: &'static str,
}

/// One `usage.restored` event.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct RestoredEvent {
    id: Uuid,
    restored_at: chrono::DateTime<chrono::Utc>,
    reason: RestoreReason,
    remaining: Option<Remaining>,
}

impl From<UsageRestored> for RestoredEvent {
    fn from(restored: UsageRestored) -> Self {
        Self {
            id: restored.id,
            restored_at: restored.restored_at,
            reason: restored.reason,
            remaining: restored.remaining_minor.map(|minor| Remaining {
                minor,
                currency: "USD",
            }),
        }
    }
}

#[derive(serde::Serialize)]
struct RestoredPage {
    events: Vec<RestoredEvent>,
}

/// `POST /brain/teammate/usage-restored` `{"after": <event id> | null}`
/// (POST, as every brain route through the relay): the teammate's
/// `usage.restored` events after its cursor, oldest first, a page at most.
/// The runtime advances its cursor once it handled each.
pub(super) async fn restored(
    State(state): State<Arc<TeammateRoutes>>,
    headers: HeaderMap,
    Json(query): Json<RestoredQuery>,
) -> Response {
    let span = tracing::info_span!(
        "teammate.credits.restored_request",
        agent.user.id = Empty,
        agent.team.id = Empty,
        events = Empty,
        outcome = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    async {
        let brain = match caller(&state, &headers, &span).await {
            Ok(brain) => brain,
            Err(response) => return response,
        };
        match state
            .credit_pauses
            .restored_since(&brain.user_id, query.after)
            .await
        {
            Ok(events) => {
                span.record("events", events.len());
                span.record("outcome", "read");
                span.record("http.response.status_code", 200);
                Json(RestoredPage {
                    events: events.into_iter().map(RestoredEvent::from).collect(),
                })
                .into_response()
            }
            Err(error) => {
                tracing::error!(parent: &span, error = ?error, "could not read a teammate's restored usage");
                refusal(
                    &span,
                    StatusCode::SERVICE_UNAVAILABLE,
                    "unavailable",
                    "try again",
                )
            }
        }
    }
    .instrument(span.clone())
    .await
}

/// Pauses a brain route opened, in memory, for the routes' tests.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct RecordedPauses(pub(crate) std::sync::Mutex<Vec<(String, String, DenyReason)>>);

#[cfg(test)]
impl CreditPauseRecorder for RecordedPauses {
    fn out_of_credits<'a>(
        &'a self,
        agent: &'a MacroUserIdStr<'static>,
        payer: &'a MacroUserIdStr<'static>,
        reason: DenyReason,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        self.0.lock().unwrap().push((
            agent.as_ref().to_string(),
            payer.as_ref().to_string(),
            reason,
        ));
        Box::pin(async {})
    }
}
