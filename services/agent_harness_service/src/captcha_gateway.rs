//! `POST /brain/captcha/runs` and `POST /brain/captcha/solve`: agent
//! teammates' CAPTCHA runs and solves, on Macro's CapSolver key.
//!
//! A CAPTCHA run starts a solver run (`/runs`), whose id every model call
//! and solve of the run sends as `x-macro-solver-run` (see
//! [`crate::solver_runs`]). The agent's `captcha` MCP reads a challenge off
//! its own current page and sends it to `/solve` with the agent's Macro API
//! key. The gateway authenticates the agent, admits it, and hands the
//! challenge to [`solves::Solves`], which takes it from the run, sends one
//! task per `solveId` to the vendor, polls it and bills a solved one. Every
//! answer the vendor decided is a 200 tagged by `outcome`; a refused run is
//! a 403 or 429 with a `code`.
//!
//! `POST /brain/captcha/recognize` serves the agent's fallback solver, which
//! acts on the page itself: [`recognitions::Recognitions`] has CapSolver read
//! one image of the run (a reCAPTCHA tile grid, a slider or rotate puzzle,
//! text) under its `recognizeId`, with the same auth, run and answers.
//!
//! An Enterprise reCAPTCHA scores its token against the address and browser
//! that solved it. When the deployment has a residential pool and the agent's
//! browser exits through it, the task goes through the agent's own exit
//! (the proxy it leases) with the browser's user agent; otherwise it is
//! proxyless and the span says so (`captcha.score_risk=proxyless`).

use std::sync::Arc;
use std::time::Duration;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tracing::{Instrument, field::Empty};
use uuid::Uuid;

use crate::anthropic_gateway::brain::{BrainAccess, BrainRefusal};
use crate::solver_runs::{
    self, BudgetLimit, Observed, RecognitionLedger, RunLimits, RunStart, SolveLedger, SolverRunId,
    SolverRuns, UnknownKind,
};
use brain_gateway_core::rejection::RefusalCode;
use recognitions::{Recognition, RecognitionTask, Recognitions, RecognizeRefused};
use solves::{CaptchaSolver, CaptchaTask, Challenge, KeyBlock, SolveRefused, Solves};

mod agent_exits;
mod capsolver;
mod recognitions;
mod solves;

#[cfg(any(test, feature = "brain-bench"))]
pub(crate) use agent_exits::NoPool;
pub(crate) use agent_exits::PoolExits;
pub(crate) use capsolver::Capsolver;
pub(crate) use recognitions::{RecognitionKind, RecognizeOutcome};
pub(crate) use solves::{KeptOutcome, SolveLimits, SolveOutcome, VendorErrorKind};

#[cfg(test)]
mod test;

/// Largest request body; a challenge is a URL and a few short strings.
const MAX_REQUEST_BYTES: usize = 64 * 1024;
/// Largest `/recognize` body: base64 images.
const MAX_RECOGNIZE_BYTES: usize = 2 * 1024 * 1024;
/// Longest user agent accepted; real ones are a few hundred characters.
const MAX_USER_AGENT_CHARS: usize = 1024;

/// The CAPTCHA route's state.
pub(crate) struct CaptchaGateway<Solver> {
    access: BrainAccess,
    runs: Arc<dyn SolverRuns>,
    run_limits: RunLimits,
    solves: Solves<Solver>,
    recognitions: Recognitions<Solver>,
}

/// Where a gateway keeps its runs and solves, and the limits they count.
pub(crate) struct Ledgers {
    pub(crate) runs: Arc<dyn SolverRuns>,
    pub(crate) solves: Arc<dyn SolveLedger>,
    pub(crate) recognitions: Arc<dyn RecognitionLedger>,
    pub(crate) run_limits: RunLimits,
    pub(crate) solve_limits: SolveLimits,
    /// Where solves and recognitions run; shutdown waits for it.
    pub(crate) tasks: tokio_util::task::TaskTracker,
}

impl<Solver: CaptchaSolver> CaptchaGateway<Solver> {
    pub(crate) fn new(
        access: BrainAccess,
        solver: Solver,
        exits: Arc<dyn solves::AgentExits>,
        recorder: Arc<dyn ai_usage_core::UsageRecorder>,
        ledgers: Ledgers,
    ) -> Self {
        let solver = Arc::new(solver);
        let key_block = KeyBlock::default();
        Self {
            access,
            runs: ledgers.runs,
            run_limits: ledgers.run_limits,
            solves: Solves::new(
                Arc::clone(&solver),
                exits,
                ledgers.solves,
                Arc::clone(&recorder),
                ledgers.solve_limits,
                key_block.clone(),
                ledgers.tasks.clone(),
            ),
            recognitions: Recognitions::new(
                solver,
                ledgers.recognitions,
                recorder,
                ledgers.solve_limits,
                key_block,
                ledgers.tasks,
            ),
        }
    }
}

/// The CAPTCHA routes, merged into the egress gateway router.
pub(crate) fn router<Solver: CaptchaSolver>(gateway: CaptchaGateway<Solver>) -> Router {
    Router::new()
        .route("/brain/captcha/runs", post(start_run::<Solver>))
        .route("/brain/captcha/runs/{run_id}/end", post(end_run::<Solver>))
        .route("/brain/captcha/solve", post(solve::<Solver>))
        .route("/brain/captcha/recognize", post(recognize::<Solver>))
        .with_state(Arc::new(gateway))
        .layer(
            macro_tower_layers::MacroRequestIdAndTracingLayer::new(Duration::from_millis(200))
                .into_inner(),
        )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SolveRequest {
    /// The caller's idempotency key.
    solve_id: Uuid,
    challenge: Challenge,
    /// The agent's browser's `navigator.userAgent`; sent with a solve
    /// through the agent's exit.
    user_agent: Option<String>,
}

async fn solve<Solver: CaptchaSolver>(
    State(gateway): State<Arc<CaptchaGateway<Solver>>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let span = tracing::info_span!(
        "captcha_gateway.solve",
        captcha.kind = Empty,
        captcha.host = Empty,
        captcha.outcome = Empty,
        captcha.task_id = Empty,
        captcha.polls = Empty,
        captcha.run_id = Empty,
        captcha.proxy = Empty,
        captcha.score_risk = Empty,
        agent.user.id = Empty,
        agent.team.id = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    let refused = |status: StatusCode, outcome: &'static str, message: &str| {
        refusal(&span, status, outcome, None, message)
    };

    let brain = match gateway
        .access
        .authorize(&headers)
        .instrument(span.clone())
        .await
    {
        Ok(brain) => brain,
        Err(refused) => return brain_refused(&span, refused),
    };
    span.record(
        "agent.user.id",
        agent_credentials::telemetry_id(brain.user_id.as_ref()),
    );
    span.record("agent.team.id", tracing::field::display(brain.team_id));

    if body.len() > MAX_REQUEST_BYTES {
        return refused(
            StatusCode::PAYLOAD_TOO_LARGE,
            "invalid_request",
            "the request is too large",
        );
    }
    let Ok(request) = serde_json::from_slice::<SolveRequest>(&body) else {
        return refused(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "send {solveId, challenge: {kind, pageUrl, siteKey, ...}}",
        );
    };
    if request
        .user_agent
        .as_ref()
        .is_some_and(|user_agent| user_agent.chars().count() > MAX_USER_AGENT_CHARS)
    {
        return refused(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "userAgent is too long",
        );
    }
    let task = match CaptchaTask::new(request.challenge) {
        Ok(task) => task,
        Err(error) => {
            span.record("captcha.outcome", "invalid_request");
            span.record("http.response.status_code", 400);
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": error.to_string() })),
            )
                .into_response();
        }
    };
    span.record("captcha.kind", <&'static str>::from(task.task_type));
    span.record("captcha.host", task.host.as_str());

    let Some(run) = solver_runs::run_header(&headers) else {
        let refused = solver_runs::RunRefusal::Required;
        return refusal(
            &span,
            refused.status(),
            "run_refused",
            Some(refused.code()),
            refused.message(),
        );
    };
    span.record("captcha.run_id", tracing::field::display(run.0));

    let task = match gateway
        .solves
        .place(&brain, task, request.user_agent)
        .instrument(span.clone())
        .await
    {
        Ok(task) => task,
        Err(error) => {
            tracing::error!(parent: &span, error = %error, "the solve could not be placed");
            return refusal(
                &span,
                StatusCode::SERVICE_UNAVAILABLE,
                "unavailable",
                Some("unavailable"),
                "the agent's browser network could not be read; try again",
            );
        }
    };
    // The task type may now be the one through the agent's exit.
    span.record("captcha.kind", <&'static str>::from(task.task_type));
    // Never the upstream itself: its username and password are the pool's.
    span.record(
        "captcha.proxy",
        if task.exit.is_some() {
            "agent_exit"
        } else {
            "none"
        },
    );
    if task.exit.is_none() && task.task_type.is_enterprise() {
        span.record("captcha.score_risk", "proxyless");
    }

    match gateway
        .solves
        .solve(&brain, run, request.solve_id, task, &span)
        .instrument(span.clone())
        .await
    {
        Ok(outcome) => {
            span.record("captcha.outcome", outcome.as_str());
            span.record("http.response.status_code", 200);
            Json(outcome).into_response()
        }
        Err(refused) => {
            let message = refused.to_string();
            let (status, outcome, code) = match refused {
                SolveRefused::OtherAgent => (StatusCode::CONFLICT, "conflict", "solve_id_taken"),
                SolveRefused::InProgress => {
                    (StatusCode::CONFLICT, "in_progress", "solve_in_progress")
                }
                SolveRefused::Run(refusal) => (refusal.status(), "run_refused", refusal.code()),
                SolveRefused::Ledger(error) => {
                    tracing::error!(error = ?error, "the solves ledger failed");
                    return refusal(
                        &span,
                        StatusCode::SERVICE_UNAVAILABLE,
                        "unavailable",
                        Some("unavailable"),
                        "the solve could not be recorded; try again",
                    );
                }
            };
            refusal(&span, status, outcome, Some(code), &message)
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecognizeRequest {
    /// The caller's idempotency key.
    recognize_id: Uuid,
    page_url: String,
    #[serde(flatten)]
    recognition: Recognition,
}

/// `POST /brain/captcha/recognize`. The body is read raw, up to
/// [`MAX_RECOGNIZE_BYTES`], past axum's own limit and only after the caller
/// is authenticated.
async fn recognize<Solver: CaptchaSolver>(
    State(gateway): State<Arc<CaptchaGateway<Solver>>>,
    headers: HeaderMap,
    body: axum::body::Body,
) -> Response {
    let span = tracing::info_span!(
        "captcha_gateway.recognize",
        captcha.kind = Empty,
        captcha.host = Empty,
        captcha.image_bytes = Empty,
        captcha.outcome = Empty,
        captcha.task_id = Empty,
        captcha.polls = Empty,
        captcha.run_id = Empty,
        agent.user.id = Empty,
        agent.team.id = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    let brain = match gateway
        .access
        .authorize(&headers)
        .instrument(span.clone())
        .await
    {
        Ok(brain) => brain,
        Err(refused) => return brain_refused(&span, refused),
    };
    span.record(
        "agent.user.id",
        agent_credentials::telemetry_id(brain.user_id.as_ref()),
    );
    span.record("agent.team.id", tracing::field::display(brain.team_id));

    let body = match axum::body::to_bytes(body, MAX_RECOGNIZE_BYTES).await {
        Ok(body) => body,
        Err(error) => {
            let too_large = std::error::Error::source(&error)
                .is_some_and(|source| source.is::<http_body_util::LengthLimitError>());
            let (status, message) = if too_large {
                (StatusCode::PAYLOAD_TOO_LARGE, "the request is too large")
            } else {
                (StatusCode::BAD_REQUEST, "the request could not be read")
            };
            return refusal(&span, status, "invalid_request", None, message);
        }
    };
    let Ok(request) = serde_json::from_slice::<RecognizeRequest>(&body) else {
        return refusal(
            &span,
            StatusCode::BAD_REQUEST,
            "invalid_request",
            None,
            "send {recognizeId, pageUrl, kind: recaptchaTiles | vision | imageToText, image, ...}",
        );
    };
    let task = match RecognitionTask::new(request.page_url, request.recognition) {
        Ok(task) => task,
        Err(error) => {
            return refusal(
                &span,
                StatusCode::BAD_REQUEST,
                "invalid_request",
                None,
                &error.to_string(),
            );
        }
    };
    span.record("captcha.kind", <&'static str>::from(task.kind));
    span.record("captcha.host", task.host.as_str());
    span.record("captcha.image_bytes", task.image_bytes);

    let Some(run) = solver_runs::run_header(&headers) else {
        let refused = solver_runs::RunRefusal::Required;
        return refusal(
            &span,
            refused.status(),
            "run_refused",
            Some(refused.code()),
            refused.message(),
        );
    };
    span.record("captcha.run_id", tracing::field::display(run.0));

    match gateway
        .recognitions
        .recognize(&brain, run, request.recognize_id, task, &span)
        .instrument(span.clone())
        .await
    {
        Ok(outcome) => {
            span.record("captcha.outcome", outcome.as_str());
            span.record("http.response.status_code", 200);
            Json(outcome).into_response()
        }
        Err(refused) => {
            let message = refused.to_string();
            let (status, outcome, code) = match refused {
                RecognizeRefused::OtherAgent => {
                    (StatusCode::CONFLICT, "conflict", "recognize_id_taken")
                }
                RecognizeRefused::InProgress => {
                    (StatusCode::CONFLICT, "in_progress", "recognize_in_progress")
                }
                RecognizeRefused::Run(refusal) => (refusal.status(), "run_refused", refusal.code()),
                RecognizeRefused::Ledger(error) => {
                    tracing::error!(error = ?error, "the recognitions ledger failed");
                    return refusal(
                        &span,
                        StatusCode::SERVICE_UNAVAILABLE,
                        "unavailable",
                        Some("unavailable"),
                        "the recognition could not be recorded; try again",
                    );
                }
            };
            refusal(&span, status, outcome, Some(code), &message)
        }
    }
}

/// The brain check's refusal; a held agent (a person drives its computer)
/// is told when to retry.
fn brain_refused(span: &tracing::Span, refused: BrainRefusal) -> Response {
    let (outcome, code, message): (_, _, std::borrow::Cow<'static, str>) = match refused {
        BrainRefusal::Held { .. } => (
            "agent_held",
            None,
            "a person is driving the agent's computer; retry after they hand it back".into(),
        ),
        BrainRefusal::OutOfAiCredits(reason) => (
            RefusalCode::OutOfAiCredits.as_str(),
            Some(RefusalCode::OutOfAiCredits.as_str()),
            BrainRefusal::out_of_credits_message(reason).into(),
        ),
        BrainRefusal::Unauthenticated | BrainRefusal::Forbidden | BrainRefusal::Unavailable => (
            "unauthorized",
            None,
            "the agent may not solve CAPTCHAs".into(),
        ),
    };
    refused.with_headers(refusal(span, refused.status(), outcome, code, &message))
}

/// A refusal as `{"error": message, "code"?: code}`, recorded on `span`.
fn refusal(
    span: &tracing::Span,
    status: StatusCode,
    outcome: &'static str,
    code: Option<&'static str>,
    message: &str,
) -> Response {
    span.record("captcha.outcome", outcome);
    span.record("http.response.status_code", i64::from(status.as_u16()));
    if status.is_server_error() {
        span.record("otel.status_code", "ERROR");
    }
    let body = match code {
        Some(code) => serde_json::json!({ "error": message, "code": code }),
        None => serde_json::json!({ "error": message }),
    };
    (status, Json(body)).into_response()
}

/// What `/brain/captcha/runs` answers.
#[derive(Debug, Serialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum RunAnswer {
    Started {
        run_id: SolverRunId,
        expires_at: DateTime<Utc>,
        model_calls: u16,
        solves: u16,
        recognitions: u16,
    },
    BudgetExceeded {
        limit: BudgetLimit,
    },
}

impl RunAnswer {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Started { .. } => "started",
            Self::BudgetExceeded { .. } => "budget_exceeded",
        }
    }
}

/// The body of `/brain/captcha/runs/{run_id}/end`. An agent from before
/// `observed` sends `{}` or nothing.
#[derive(Debug, Default, Deserialize)]
struct EndRunRequest {
    /// What the agent saw the page do after the run, read leniently: a kind
    /// this harness doesn't know is kept as unknown ([`Observed::from_value`]).
    observed: Option<serde_json::Value>,
}

/// `POST /brain/captcha/runs/{run_id}/end`: the solver tool is done with its
/// run, so the agent may start the next one at once, and says what it saw
/// the page do (`{"observed": {"outcome", "evidence"?}}`), kept on the run;
/// an outcome it can't read is kept as `unknown` and still ends the run.
/// Idempotent: an ended run keeps the first outcome sent; an unknown run, or
/// another agent's, answers the same and changes nothing.
async fn end_run<Solver: CaptchaSolver>(
    State(gateway): State<Arc<CaptchaGateway<Solver>>>,
    Path(run_id): Path<Uuid>,
    headers: HeaderMap,
    body: axum::body::Body,
) -> Response {
    let span = tracing::info_span!(
        "captcha_gateway.end_run",
        captcha.run_id = %run_id,
        captcha.outcome = Empty,
        captcha.observed_outcome = Empty,
        captcha.observed_evidence = Empty,
        agent.user.id = Empty,
        agent.team.id = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    let brain = match gateway
        .access
        .authorize(&headers)
        .instrument(span.clone())
        .await
    {
        Ok(brain) => brain,
        Err(refused) => return brain_refused(&span, refused),
    };
    span.record(
        "agent.user.id",
        agent_credentials::telemetry_id(brain.user_id.as_ref()),
    );
    span.record("agent.team.id", tracing::field::display(brain.team_id));

    // The run ends whatever the body says: an agent that sends an outcome
    // this harness can't read must not keep its run (and so its next one)
    // waiting for expiry. What it sent is kept as an unknown kind. The body
    // is read raw, past axum's own limit, so even an oversized one ends it.
    let observed = match axum::body::to_bytes(body, MAX_REQUEST_BYTES).await {
        Ok(body) if body.is_empty() => None,
        Ok(body) => match serde_json::from_slice::<EndRunRequest>(&body) {
            Ok(request) => request.observed.map(Observed::from_value),
            Err(_) => Some(Observed::Unknown(UnknownKind::unparsed())),
        },
        Err(_) => Some(Observed::Unknown(UnknownKind::unparsed())),
    };
    if let Some(observed) = &observed {
        span.record("captcha.observed_outcome", observed.outcome());
        if let Some(evidence) = observed.evidence() {
            span.record("captcha.observed_evidence", evidence);
        }
    }

    if let Err(error) = gateway
        .runs
        .end(SolverRunId(run_id), &brain.user_id, observed.as_ref())
        .instrument(span.clone())
        .await
    {
        tracing::error!(parent: &span, error = ?error, "the solver run could not be ended");
        return refusal(
            &span,
            StatusCode::SERVICE_UNAVAILABLE,
            "unavailable",
            Some("unavailable"),
            "the solver run could not be ended; it ends when it expires",
        );
    }
    span.record("captcha.outcome", "ended");
    span.record("http.response.status_code", 200);
    Json(serde_json::json!({ "outcome": "ended" })).into_response()
}

async fn start_run<Solver: CaptchaSolver>(
    State(gateway): State<Arc<CaptchaGateway<Solver>>>,
    headers: HeaderMap,
) -> Response {
    let span = tracing::info_span!(
        "captcha_gateway.start_run",
        captcha.run_id = Empty,
        captcha.outcome = Empty,
        agent.user.id = Empty,
        agent.team.id = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    let brain = match gateway
        .access
        .authorize(&headers)
        .instrument(span.clone())
        .await
    {
        Ok(brain) => brain,
        Err(refused) => return brain_refused(&span, refused),
    };
    span.record(
        "agent.user.id",
        agent_credentials::telemetry_id(brain.user_id.as_ref()),
    );
    span.record("agent.team.id", tracing::field::display(brain.team_id));

    let answer = match gateway
        .runs
        .start(&brain.user_id)
        .instrument(span.clone())
        .await
    {
        Ok(RunStart::Started { run_id, expires_at }) => {
            span.record("captcha.run_id", tracing::field::display(run_id.0));
            RunAnswer::Started {
                run_id,
                expires_at,
                model_calls: gateway.run_limits.model_calls,
                solves: gateway.run_limits.solves,
                recognitions: gateway.run_limits.recognitions,
            }
        }
        Ok(RunStart::BudgetExceeded(limit)) => RunAnswer::BudgetExceeded { limit },
        Err(error) => {
            tracing::error!(parent: &span, error = ?error, "the solver run could not be started");
            return refusal(
                &span,
                StatusCode::SERVICE_UNAVAILABLE,
                "unavailable",
                Some("unavailable"),
                "the solver run could not be started; try again",
            );
        }
    };
    span.record("captcha.outcome", answer.as_str());
    span.record("http.response.status_code", 200);
    Json(answer).into_response()
}
