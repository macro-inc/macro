//! Solver runs: the budget an agent teammate's CAPTCHA run spends. Every
//! `/brain/fireworks` model call, `/brain/captcha/solve` and
//! `/brain/captcha/recognize` takes one unit from a live run named by the
//! `x-macro-solver-run` header, and every
//! count lives in Postgres ([`pg::PgSolverRuns`]), so the caps hold across
//! replicas and deploys.
//!
//! A run lives [`RunLimits::lifetime`] and allows
//! [`RunLimits::model_calls`] model calls, [`RunLimits::model_calls_in_flight`]
//! of them at once, [`RunLimits::solves`] solves and
//! [`RunLimits::recognitions`] recognitions. An agent has at most
//! [`RunLimits::concurrent`] unexpired runs and starts at most
//! [`RunLimits::hourly`] an hour and [`RunLimits::daily`] a day, so the
//! per-run call cap is also the calls-per-hour bound (runs an hour × calls a
//! run). A run ends when its tool ends it (`POST /brain/captcha/runs/{id}/end`)
//! or its last solve finishes; expiry is only the backstop for a run whose
//! process died.

use std::sync::Arc;
use std::time::Duration;

use ai_usage_core::UsageTracking;
use async_trait::async_trait;
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use {ai_usage_core::financial::FinalizeInvocation, ai_usage_core::financial::InvocationId};

use crate::captcha_gateway::{RecognitionKind, RecognizeOutcome, SolveOutcome};

pub(crate) mod pg;

#[cfg(test)]
pub(crate) mod test;

/// The header naming the run a call or solve spends.
pub(crate) const SOLVER_RUN_HEADER: &str = "x-macro-solver-run";

/// The run named by [`SOLVER_RUN_HEADER`], if it is a UUID.
pub(crate) fn run_header(headers: &HeaderMap) -> Option<SolverRunId> {
    headers
        .get(SOLVER_RUN_HEADER)?
        .to_str()
        .ok()
        .and_then(|value| Uuid::parse_str(value.trim()).ok())
        .map(SolverRunId)
}

/// A solver run's id, a UUIDv7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub(crate) struct SolverRunId(pub(crate) Uuid);

/// A run's budget and the per-agent run caps.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RunLimits {
    pub(crate) lifetime: Duration,
    pub(crate) model_calls: u16,
    pub(crate) model_calls_in_flight: u16,
    pub(crate) solves: u16,
    /// Image recognitions: the fallback solver reads a tile grid, a puzzle
    /// or a text image, and acts on the page itself.
    pub(crate) recognitions: u16,
    pub(crate) concurrent: u16,
    pub(crate) hourly: u16,
    pub(crate) daily: u16,
}

impl Default for RunLimits {
    fn default() -> Self {
        Self {
            lifetime: Duration::from_secs(6 * 60),
            model_calls: 16,
            model_calls_in_flight: 2,
            solves: 2,
            recognitions: 6,
            concurrent: 1,
            hourly: 20,
            daily: 100,
        }
    }
}

/// What the agent saw the page do after its run: the outcome of its best
/// attempt, as the agent's `captcha` capability names it. Sent when the agent
/// ends the run, stored on the run, so a solve CapSolver called solved but the
/// page never took shows up. A kind this harness doesn't know is an
/// [`Observed::Unknown`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, strum::IntoStaticStr)]
#[serde(tag = "outcome", rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub(crate) enum ObservedOutcome {
    /// The page took the token.
    Solved {
        evidence: ObservedEvidence,
    },
    /// The token is in the page, but the challenge is still shown.
    Injected,
    /// The owner took over the screen during the run.
    OwnerDriving,
    /// The token couldn't be placed, or the page showed the challenge again.
    StillChallenged,
    NoChallenge,
    /// A challenge the solver doesn't take.
    Unsupported,
    /// The tab went elsewhere while the harness was solving.
    PageChanged,
    Unsolvable,
    Timeout,
    BudgetExceeded,
    VendorError,
    /// The relay or the harness refused the solve.
    Refused,
    /// The solver ran but recorded no attempt.
    SolverFailed,
}

impl ObservedOutcome {
    /// How the page showed a `solved` outcome took.
    pub(crate) fn evidence(self) -> Option<ObservedEvidence> {
        match self {
            Self::Solved { evidence } => Some(evidence),
            _ => None,
        }
    }
}

/// What the agent said it saw: a kind this harness knows, or one it doesn't
/// (from a newer agent, or malformed). An unknown one still ends the run, so
/// the agent's next run isn't blocked until this one expires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Observed {
    Known(ObservedOutcome),
    Unknown(UnknownKind),
}

impl Observed {
    /// The agent's `observed` value as sent: a known outcome, or the kind it
    /// named (`{"outcome": kind}`, or a bare string), or `unparsed`.
    pub(crate) fn from_value(value: serde_json::Value) -> Self {
        if let Ok(known) = serde_json::from_value::<ObservedOutcome>(value.clone()) {
            return Self::Known(known);
        }
        let named = value
            .get("outcome")
            .and_then(serde_json::Value::as_str)
            .or_else(|| value.as_str());
        Self::Unknown(UnknownKind::new(named.unwrap_or_default()))
    }

    /// The stored and traced outcome name.
    pub(crate) fn outcome(&self) -> &'static str {
        match self {
            Self::Known(known) => known.into(),
            Self::Unknown(_) => "unknown",
        }
    }

    /// The stored and traced evidence: how a `solved` page showed it, or the
    /// unknown kind's name.
    pub(crate) fn evidence(&self) -> Option<&str> {
        match self {
            Self::Known(known) => known.evidence().map(<&'static str>::from),
            Self::Unknown(kind) => Some(kind.as_str()),
        }
    }
}

/// The name of an outcome kind this harness doesn't know, kept to ASCII
/// letters, digits and `_`, and at most [`UnknownKind::MAX_LEN`] of them;
/// `unparsed` when nothing is left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnknownKind(String);

impl UnknownKind {
    const MAX_LEN: usize = 64;
    const UNPARSED: &'static str = "unparsed";

    pub(crate) fn new(sent: &str) -> Self {
        let kept: String = sent
            .chars()
            .filter(|letter| letter.is_ascii_alphanumeric() || *letter == '_')
            .take(Self::MAX_LEN)
            .collect();
        if kept.is_empty() {
            Self(Self::UNPARSED.to_owned())
        } else {
            Self(kept)
        }
    }

    pub(crate) fn unparsed() -> Self {
        Self(Self::UNPARSED.to_owned())
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// How the page showed the token took: it moved to another page, or the
/// challenge is gone from this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, strum::IntoStaticStr)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub(crate) enum ObservedEvidence {
    Navigated,
    ChallengeGone,
}

/// The per-agent cap a refused run or solve hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum BudgetLimit {
    Concurrent,
    Hourly,
    Daily,
}

/// What starting a run answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RunStart {
    Started {
        run_id: SolverRunId,
        expires_at: DateTime<Utc>,
    },
    BudgetExceeded(BudgetLimit),
}

/// Why a call or solve may not spend the run it named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunRefusal {
    /// No run, an unknown one, or another agent's.
    Required,
    /// Past its lifetime.
    Expired,
    /// Ended early: by its tool, or when its last solve finished.
    Ended,
    /// Its model calls, solves or recognitions are used up.
    Exhausted,
    /// [`RunLimits::model_calls_in_flight`] calls are already running.
    Busy,
}

impl RunRefusal {
    /// The refusal's wire `code`.
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Required => "solver_run_required",
            Self::Expired => "solver_run_expired",
            Self::Ended => "solver_run_ended",
            Self::Exhausted => "solver_run_exhausted",
            Self::Busy => "solver_run_busy",
        }
    }

    /// 403 for a run the caller can't use, 429 for one it used up.
    pub(crate) fn status(self) -> axum::http::StatusCode {
        match self {
            Self::Required | Self::Expired | Self::Ended => axum::http::StatusCode::FORBIDDEN,
            Self::Exhausted | Self::Busy => axum::http::StatusCode::TOO_MANY_REQUESTS,
        }
    }

    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::Required => "start a solver run and send its runId as x-macro-solver-run",
            Self::Expired => "the solver run has expired; start another",
            Self::Ended => "the solver run has ended; start another",
            Self::Exhausted => "the solver run has used up its budget",
            Self::Busy => "too many model calls of this solver run are running",
        }
    }
}

/// The solver-run store failed; the caller may retry.
#[derive(Debug, thiserror::Error)]
#[error("the solver-run store failed: {0}")]
pub(crate) struct LedgerError(#[from] pub(crate) sqlx::Error);

/// Runs and their model calls. `async_trait` so the gateways hold it as
/// `Arc<dyn SolverRuns>`.
#[async_trait]
pub(crate) trait SolverRuns: Send + Sync {
    /// Start a run for `agent`, unless a per-agent cap refuses it.
    async fn start(&self, agent: &MacroUserIdStr<'static>) -> Result<RunStart, LedgerError>;

    /// Take one model call from `run`, which must be `agent`'s, live, and
    /// have a call and an in-flight slot left.
    async fn take_model_call(
        &self,
        run: SolverRunId,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<Result<(), RunRefusal>, LedgerError>;

    /// End `agent`'s `run`: it is spent, and no longer counts as live, and
    /// keeps what the agent `observed`, if it says. Ending one that is over
    /// already keeps the first outcome the agent sent; ending another
    /// agent's run, or an unknown one, changes nothing.
    async fn end(
        &self,
        run: SolverRunId,
        agent: &MacroUserIdStr<'static>,
        observed: Option<&Observed>,
    ) -> Result<(), LedgerError>;

    /// Give back the in-flight slot of a finished model call.
    async fn release_model_call(&self, run: SolverRunId) -> Result<(), LedgerError>;
}

/// The per-agent solve caps a new solve is counted against.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SolveCaps {
    pub(crate) concurrent: u8,
    pub(crate) hourly: u16,
    pub(crate) daily: u16,
    /// An unfinished solve older than this died with its process: it no
    /// longer counts as in flight, and its `solveId` replays `vendorError`.
    pub(crate) abandoned_after: Duration,
}

/// A solve to claim under its `solveId`.
#[derive(Debug, Clone)]
pub(crate) struct SolveClaim {
    pub(crate) solve_id: Uuid,
    pub(crate) run: SolverRunId,
    pub(crate) agent: MacroUserIdStr<'static>,
    pub(crate) caps: SolveCaps,
    /// The vendor blocked our key: a new solve is refused, a known one
    /// still replays.
    pub(crate) key_blocked: bool,
}

/// What claiming a solve answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Claimed {
    /// Recorded as in flight and taken from the run: send it to the vendor.
    New,
    /// This agent's `solveId` finished before: replay its answer.
    Finished(SolveOutcome),
    /// This agent's `solveId` is still being solved.
    InProgress,
    /// Another agent used this `solveId`.
    OtherAgent,
    BudgetExceeded(BudgetLimit),
    KeyBlocked,
    Refused(RunRefusal),
}

/// The solves ledger: idempotency and the per-agent solve caps. `async_trait`
/// so the gateway holds it as `Arc<dyn SolveLedger>`.
#[async_trait]
pub(crate) trait SolveLedger: Send + Sync {
    /// Look up `claim.solve_id`, or record it as a new solve taken from its
    /// run, all under one per-agent lock.
    async fn claim(&self, claim: &SolveClaim) -> Result<Claimed, LedgerError>;

    /// Record a solve's answer and CapSolver task. When it was its run's last
    /// solve and none of the run's solves is still running, the run ends.
    async fn finish(
        &self,
        solve_id: Uuid,
        outcome: &SolveOutcome,
        task_id: Option<&str>,
    ) -> Result<(), LedgerError>;
}

/// A recognition to claim under its `recognizeId`.
#[derive(Debug, Clone)]
pub(crate) struct RecognitionClaim {
    pub(crate) recognize_id: Uuid,
    pub(crate) run: SolverRunId,
    pub(crate) agent: MacroUserIdStr<'static>,
    pub(crate) kind: RecognitionKind,
    /// At most this many of the agent's recognitions run at once.
    pub(crate) concurrent: u8,
    /// An unfinished recognition older than this died with its process: it
    /// no longer counts as running, and its `recognizeId` replays
    /// `vendorError`.
    pub(crate) abandoned_after: Duration,
    /// The vendor blocked our key: a new recognition is refused, a known one
    /// still replays.
    pub(crate) key_blocked: bool,
}

/// What claiming a recognition answered.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RecognitionClaimed {
    /// Recorded as running and taken from the run: send it to the vendor.
    New,
    /// This agent's `recognizeId` finished before: replay its answer.
    Finished(RecognizeOutcome),
    /// This agent's `recognizeId` is still running.
    InProgress,
    /// Another agent, or another run, used this `recognizeId`.
    OtherAgent,
    BudgetExceeded(BudgetLimit),
    KeyBlocked,
    Refused(RunRefusal),
}

/// The recognitions ledger: idempotency, the per-run cap and the per-agent
/// concurrency cap. A recognition never ends its run: the agent still acts
/// on the page with its answer.
#[async_trait]
pub(crate) trait RecognitionLedger: Send + Sync {
    /// Look up `claim.recognize_id`, or record it as a new recognition taken
    /// from its run, all under one per-agent lock.
    async fn claim_recognition(
        &self,
        claim: &RecognitionClaim,
    ) -> Result<RecognitionClaimed, LedgerError>;

    /// Record a recognition's answer and CapSolver task.
    async fn finish_recognition(
        &self,
        recognize_id: Uuid,
        outcome: &RecognizeOutcome,
        task_id: Option<&str>,
    ) -> Result<(), LedgerError>;
}

/// Deliver one observation to the `ai_usage` tracking journal: `begin` then
/// `finalize`, three tries. Observations never deny or alter the call they
/// describe, so a failure is logged, not returned.
pub(crate) async fn track(
    tracking: Arc<dyn UsageTracking>,
    invocation: ai_usage_core::TrackedInvocation,
    evidence: FinalizeInvocation,
) {
    let id: InvocationId = invocation.invocation_id;
    for _ in 0..3 {
        let delivered = match tracking.begin(invocation.clone()).await {
            Ok(_) => {
                tracking
                    .finalize(evidence.clone(), ai_usage_core::CallDiagnostics::default())
                    .await
            }
            Err(error) => Err(error),
        };
        match delivered {
            Ok(_) => return,
            Err(error) => {
                tracing::error!(error = ?error, invocation_id = ?id, "usage observation delivery failed");
            }
        }
    }
}
