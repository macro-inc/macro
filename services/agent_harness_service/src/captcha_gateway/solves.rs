//! Solving one CAPTCHA for an agent teammate: the challenge it may ask
//! about, the [`CaptchaSolver`] port, and [`Solves`], which takes each solve
//! from its solver run, records it under its `solveId` in the solves ledger
//! (idempotency and the per-agent caps, shared by every replica), polls the
//! vendor and bills a solved task.

use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use chrono::Utc;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use team_agents_core::browser_network::ProxyUpstream;
use tokio::time::Instant;
use tracing::{Instrument, Span};
use uuid::Uuid;
use {
    ai_usage_core::AiFeature, ai_usage_core::TrackedInvocation, ai_usage_core::UsageContext,
    ai_usage_core::UsageRecorder,
};
use {
    ai_usage_core::financial::FinalizeInvocation, ai_usage_core::financial::InvocationId,
    ai_usage_core::financial::ProviderModel, ai_usage_core::financial::ProviderOutcome,
    ai_usage_core::financial::ProviderRequestId, ai_usage_core::financial::RunId,
    ai_usage_core::financial::UnresolvedReason, ai_usage_core::financial::UsageEvidence,
};

use super::recognitions::{ReadAnswer, RecognitionTask};
use crate::anthropic_gateway::brain::BrainCaller;
use crate::solver_runs::{
    self, BudgetLimit, Claimed, LedgerError, RunRefusal, SolveCaps, SolveClaim, SolveLedger,
    SolverRunId,
};

/// How long CapSolver blocks a key after a burst of errors; no task is sent
/// in that time.
const KEY_BLOCKED_FOR: Duration = Duration::from_secs(5 * 60);
/// How much longer than `max_wait` an unfinished solve is still in flight;
/// past that its process died.
const ABANDONED_GRACE: Duration = Duration::from_secs(60);
/// The tracking journal's provider name for CapSolver tasks.
const CAPSOLVER_PROVIDER: &str = "capsolver";
/// Longest site key, action, cdata or `s` value accepted.
const MAX_FIELD_CHARS: usize = 4096;

/// A challenge on the agent's current page, as the caller read it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Challenge {
    /// reCAPTCHA v2, checkbox or invisible.
    RecaptchaV2 {
        page_url: String,
        site_key: String,
        #[serde(default)]
        invisible: bool,
        #[serde(default)]
        enterprise: bool,
        /// The anchor request's `s` value.
        data_s: Option<String>,
        /// The anchor request's `sa` value.
        action: Option<String>,
    },
    /// reCAPTCHA v3.
    RecaptchaV3 {
        page_url: String,
        site_key: String,
        action: Option<String>,
        #[serde(default)]
        enterprise: bool,
    },
    /// Cloudflare Turnstile (the widget, not the Challenge interstitial).
    Turnstile {
        page_url: String,
        site_key: String,
        action: Option<String>,
        cdata: Option<String>,
    },
}

/// The CapSolver task type a challenge is solved with: proxyless, except an
/// Enterprise reCAPTCHA solved through the agent's own exit. Its string form
/// is CapSolver's task type name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
pub(crate) enum TaskType {
    #[strum(serialize = "ReCaptchaV2TaskProxyLess")]
    ReCaptchaV2,
    #[strum(serialize = "ReCaptchaV2EnterpriseTaskProxyLess")]
    ReCaptchaV2Enterprise,
    #[strum(serialize = "ReCaptchaV2EnterpriseTask")]
    ReCaptchaV2EnterpriseThroughExit,
    #[strum(serialize = "ReCaptchaV3TaskProxyLess")]
    ReCaptchaV3,
    #[strum(serialize = "ReCaptchaV3EnterpriseTaskProxyLess")]
    ReCaptchaV3Enterprise,
    #[strum(serialize = "ReCaptchaV3EnterpriseTask")]
    ReCaptchaV3EnterpriseThroughExit,
    #[strum(serialize = "AntiTurnstileTaskProxyLess")]
    Turnstile,
}

impl TaskType {
    /// The `ai_pricing` row a solved task is billed at. A task through the
    /// agent's exit costs what its proxyless kind does.
    pub(crate) fn pricing_model(self) -> &'static str {
        match self {
            Self::ReCaptchaV2 => "capsolver-recaptcha-v2",
            Self::ReCaptchaV2Enterprise | Self::ReCaptchaV2EnterpriseThroughExit => {
                "capsolver-recaptcha-v2-enterprise"
            }
            Self::ReCaptchaV3 => "capsolver-recaptcha-v3",
            Self::ReCaptchaV3Enterprise | Self::ReCaptchaV3EnterpriseThroughExit => {
                "capsolver-recaptcha-v3-enterprise"
            }
            Self::Turnstile => "capsolver-turnstile",
        }
    }

    /// Enterprise reCAPTCHA, whose score depends on where it was solved.
    pub(crate) fn is_enterprise(self) -> bool {
        match self {
            Self::ReCaptchaV2Enterprise
            | Self::ReCaptchaV2EnterpriseThroughExit
            | Self::ReCaptchaV3Enterprise
            | Self::ReCaptchaV3EnterpriseThroughExit => true,
            Self::ReCaptchaV2 | Self::ReCaptchaV3 | Self::Turnstile => false,
        }
    }
}

/// Where a solve reaches the page from when it is not CapSolver's own
/// address: the agent's residential exit, and its browser's user agent.
/// The upstream's credentials stay redacted in `Debug`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgentExit {
    pub(crate) upstream: ProxyUpstream,
    pub(crate) user_agent: Option<String>,
}

/// The agent's browser network could not be read.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("the agent's browser network could not be read")]
pub(crate) struct ExitUnknown;

/// Where an agent's browser exits to the web.
#[async_trait::async_trait]
pub(crate) trait AgentExits: Send + Sync + 'static {
    /// The residential pool upstream the agent's browser exits through, or
    /// none when it reaches the web directly or there is no pool.
    async fn upstream_of(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<Option<ProxyUpstream>, ExitUnknown>;
}

/// A challenge checked for sending: its page reduced to scheme, host and
/// path, and its fields bounded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CaptchaTask {
    pub(crate) challenge: Challenge,
    pub(crate) task_type: TaskType,
    /// The page's host, the only part of it telemetry records.
    pub(crate) host: String,
    /// The agent's exit the task is solved through; none is proxyless.
    pub(crate) exit: Option<AgentExit>,
}

/// Why a challenge can't be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum InvalidChallenge {
    #[error("pageUrl must be an absolute http(s) URL")]
    PageUrl,
    #[error("siteKey must be set")]
    SiteKey,
    #[error("a challenge field is longer than {MAX_FIELD_CHARS} characters")]
    TooLong,
}

impl CaptchaTask {
    pub(crate) fn new(mut challenge: Challenge) -> Result<Self, InvalidChallenge> {
        let (task_type, page_url, site_key, extras) = match &mut challenge {
            Challenge::RecaptchaV2 {
                page_url,
                site_key,
                enterprise,
                data_s,
                action,
                ..
            } => {
                let task_type = if *enterprise {
                    TaskType::ReCaptchaV2Enterprise
                } else {
                    TaskType::ReCaptchaV2
                };
                (
                    task_type,
                    page_url,
                    site_key,
                    [data_s.as_deref(), action.as_deref()],
                )
            }
            Challenge::RecaptchaV3 {
                page_url,
                site_key,
                action,
                enterprise,
            } => {
                let task_type = if *enterprise {
                    TaskType::ReCaptchaV3Enterprise
                } else {
                    TaskType::ReCaptchaV3
                };
                (task_type, page_url, site_key, [action.as_deref(), None])
            }
            Challenge::Turnstile {
                page_url,
                site_key,
                action,
                cdata,
            } => (
                TaskType::Turnstile,
                page_url,
                site_key,
                [action.as_deref(), cdata.as_deref()],
            ),
        };

        if site_key.trim().is_empty() {
            return Err(InvalidChallenge::SiteKey);
        }
        let too_long = |value: &str| value.chars().count() > MAX_FIELD_CHARS;
        if too_long(site_key.as_str()) || extras.into_iter().flatten().any(too_long) {
            return Err(InvalidChallenge::TooLong);
        }
        let host = scrub_page_url(page_url)?;

        Ok(Self {
            challenge,
            task_type,
            host,
            exit: None,
        })
    }

    /// The task solved through `exit`. Only an Enterprise challenge changes:
    /// its token is scored against the address and browser that solved it,
    /// so it must come from where the agent submits it. Any other kind stays
    /// proxyless and never carries the pool's credentials.
    pub(crate) fn through(mut self, exit: AgentExit) -> Self {
        self.task_type = match self.task_type {
            TaskType::ReCaptchaV2Enterprise | TaskType::ReCaptchaV2EnterpriseThroughExit => {
                TaskType::ReCaptchaV2EnterpriseThroughExit
            }
            TaskType::ReCaptchaV3Enterprise | TaskType::ReCaptchaV3EnterpriseThroughExit => {
                TaskType::ReCaptchaV3EnterpriseThroughExit
            }
            TaskType::ReCaptchaV2 | TaskType::ReCaptchaV3 | TaskType::Turnstile => return self,
        };
        self.exit = Some(exit);
        self
    }

    /// The task as it is sent without the agent's exit: CapSolver's own
    /// address, the proxyless type.
    pub(crate) fn proxyless(mut self) -> Self {
        self.task_type = match self.task_type {
            TaskType::ReCaptchaV2EnterpriseThroughExit => TaskType::ReCaptchaV2Enterprise,
            TaskType::ReCaptchaV3EnterpriseThroughExit => TaskType::ReCaptchaV3Enterprise,
            other => other,
        };
        self.exit = None;
        self
    }
}

/// Reduce `page_url` to scheme, host and path, and answer its host: CapSolver
/// needs the page, not what the agent was doing on it, so query, fragment
/// and any credentials stay here.
pub(crate) fn scrub_page_url(page_url: &mut String) -> Result<String, InvalidChallenge> {
    let mut url = url::Url::parse(page_url.as_str()).map_err(|_| InvalidChallenge::PageUrl)?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(InvalidChallenge::PageUrl);
    }
    let host = url.host_str().ok_or(InvalidChallenge::PageUrl)?.to_owned();
    url.set_query(None);
    url.set_fragment(None);
    url.set_username("")
        .map_err(|_| InvalidChallenge::PageUrl)?;
    url.set_password(None)
        .map_err(|_| InvalidChallenge::PageUrl)?;
    *page_url = url.into();
    Ok(host)
}

/// A CAPTCHA token. Its `Debug` never shows it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct CaptchaToken(String);

impl CaptchaToken {
    pub(crate) fn new(token: String) -> Self {
        Self(token)
    }
}

impl std::fmt::Debug for CaptchaToken {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("CaptchaToken(..)")
    }
}

/// CapSolver's id for a created task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct TaskId(String);

impl TaskId {
    pub(crate) fn new(id: String) -> Self {
        Self(id)
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// A solved task's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Solution {
    pub(crate) token: CaptchaToken,
    pub(crate) user_agent: Option<String>,
}

/// What `createTask` answered: a token task's [`Solution`], or a
/// recognition's answer.
#[derive(Debug)]
pub(crate) enum Created<Answer = Solution> {
    /// Poll this task for its result.
    Pending(TaskId),
    /// Solved at once.
    Ready(TaskId, Answer),
}

/// What one `getTaskResult` answered.
#[derive(Debug)]
pub(crate) enum Polled<Answer = Solution> {
    Pending,
    Ready(Answer),
}

/// A vendor error, by what the caller can do about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum VendorErrorKind {
    RateLimited,
    OutOfBalance,
    Unavailable,
    KeyBlocked,
    InvalidTask,
    Unsupported,
}

/// Why a task did not come back solved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SolverError {
    /// The vendor could not solve it; nothing is charged.
    Unsolvable,
    /// The vendor gave up on it.
    TimedOut,
    /// The vendor answered with an error: final, never polled again, except
    /// a rate limit.
    Vendor(VendorErrorKind),
    /// The vendor couldn't be reached, or its answer couldn't be read: the
    /// one failure a poll waits out, as the task may still be solved. It
    /// ends as `Unavailable` when the wait runs out.
    Unreachable,
}

/// A CAPTCHA-solving vendor's task API.
pub(crate) trait CaptchaSolver: Send + Sync + 'static {
    /// Send the task; it is charged only if it comes back solved.
    fn create_task(
        &self,
        task: &CaptchaTask,
    ) -> impl Future<Output = Result<Created, SolverError>> + Send;

    /// The task's state now.
    fn task_result(
        &self,
        task_id: &TaskId,
    ) -> impl Future<Output = Result<Polled, SolverError>> + Send;

    /// Send a recognition; CapSolver usually answers it at once.
    /// [`SolverError::Unsolvable`] means it could not read the image.
    fn create_recognition(
        &self,
        task: &RecognitionTask,
    ) -> impl Future<Output = Result<Created<ReadAnswer>, SolverError>> + Send;

    /// A recognition's state now; `task` says how to read its answer.
    fn recognition_result(
        &self,
        task: &RecognitionTask,
        task_id: &TaskId,
    ) -> impl Future<Output = Result<Polled<ReadAnswer>, SolverError>> + Send;
}

/// What `/brain/captcha/solve` answers; a finished one is stored as JSON
/// and replayed for a repeated `solveId`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum SolveOutcome {
    Solved {
        token: CaptchaToken,
        user_agent: Option<String>,
        task_id: TaskId,
    },
    Unsolvable,
    Timeout,
    BudgetExceeded {
        limit: BudgetLimit,
    },
    VendorError {
        kind: VendorErrorKind,
    },
}

/// What the solves ledger keeps of a finished solve: its outcome without a
/// solved token (or the user agent that goes with it). The token exists only
/// in the one answer that carries it, so nothing needs to expire it later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum KeptOutcome {
    Solved { task_id: TaskId },
    Unsolvable,
    Timeout,
    BudgetExceeded { limit: BudgetLimit },
    VendorError { kind: VendorErrorKind },
}

impl From<&SolveOutcome> for KeptOutcome {
    fn from(outcome: &SolveOutcome) -> Self {
        match outcome {
            SolveOutcome::Solved { task_id, .. } => Self::Solved {
                task_id: task_id.clone(),
            },
            SolveOutcome::Unsolvable => Self::Unsolvable,
            SolveOutcome::Timeout => Self::Timeout,
            SolveOutcome::BudgetExceeded { limit } => Self::BudgetExceeded { limit: *limit },
            SolveOutcome::VendorError { kind } => Self::VendorError { kind: *kind },
        }
    }
}

impl KeptOutcome {
    /// What a repeated `solveId` answers. A solved one's token is gone, and
    /// it was short-lived anyway: it answers `timeout`, so the caller solves
    /// again (no second task was created or charged for the repeat).
    pub(crate) fn replayed(self) -> SolveOutcome {
        match self {
            Self::Solved { .. } | Self::Timeout => SolveOutcome::Timeout,
            Self::Unsolvable => SolveOutcome::Unsolvable,
            Self::BudgetExceeded { limit } => SolveOutcome::BudgetExceeded { limit },
            Self::VendorError { kind } => SolveOutcome::VendorError { kind },
        }
    }
}

impl SolveOutcome {
    /// The span's `captcha.outcome`.
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Solved { .. } => "solved",
            Self::Unsolvable => "unsolvable",
            Self::Timeout => "timeout",
            Self::BudgetExceeded { .. } => "budget_exceeded",
            Self::VendorError { .. } => "vendor_error",
        }
    }
}

impl From<SolverError> for SolveOutcome {
    fn from(error: SolverError) -> Self {
        match error {
            SolverError::Unsolvable => Self::Unsolvable,
            SolverError::TimedOut => Self::Timeout,
            SolverError::Vendor(kind) => Self::VendorError { kind },
            SolverError::Unreachable => Self::VendorError {
                kind: VendorErrorKind::Unavailable,
            },
        }
    }
}

/// Why a solve was refused without an outcome.
#[derive(Debug, thiserror::Error)]
pub(crate) enum SolveRefused {
    #[error("this solveId belongs to another agent")]
    OtherAgent,
    #[error("this solveId is still being solved")]
    InProgress,
    #[error("{}", .0.message())]
    Run(RunRefusal),
    #[error(transparent)]
    Ledger(#[from] LedgerError),
}

/// CapSolver answers at most this many `getTaskResult` calls per task
/// (<https://docs.capsolver.com/en/guide/api-gettaskresult/>).
pub(crate) const MAX_POLLS_PER_TASK: u32 = 120;

/// Per-agent caps and the polling schedule. Every cap counts the solves
/// ledger, so it holds across replicas.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SolveLimits {
    pub(crate) concurrent: u8,
    pub(crate) hourly: u16,
    pub(crate) daily: u16,
    /// The wait between `getTaskResult` calls. CapSolver documents results
    /// in 1 to 30 s and no request rate; a rate limit while polling is
    /// waited out like any other wait. A poll is due only before `max_wait`
    /// (119 at the defaults), and [`MAX_POLLS_PER_TASK`] is a backstop for
    /// other limits.
    pub(crate) poll_interval: Duration,
    pub(crate) max_wait: Duration,
    /// How long a recognition may take in all; CapSolver usually answers
    /// one from `createTask`.
    pub(crate) recognize_wait: Duration,
    /// How many of an agent's recognitions run at once.
    pub(crate) recognize_concurrent: u8,
    /// Whether a solved task is charged to the agent's user. Off: CapSolver's
    /// terms forbid reselling its service without its written approval, so
    /// until then Macro absorbs the cost and every solve is only observed in
    /// the tracking journal (with CapSolver's task id).
    pub(crate) charge_users: bool,
}

impl Default for SolveLimits {
    fn default() -> Self {
        Self {
            concurrent: 1,
            hourly: 20,
            daily: 100,
            poll_interval: Duration::from_secs(1),
            max_wait: Duration::from_secs(120),
            recognize_wait: Duration::from_secs(30),
            recognize_concurrent: 1,
            charge_users: false,
        }
    }
}

impl SolveLimits {
    fn caps(self) -> SolveCaps {
        SolveCaps {
            concurrent: self.concurrent,
            hourly: self.hourly,
            daily: self.daily,
            abandoned_after: self.max_wait + ABANDONED_GRACE,
        }
    }

    /// When an unfinished recognition died with its process.
    pub(crate) fn recognition_abandoned_after(self) -> Duration {
        self.recognize_wait + ABANDONED_GRACE
    }
}

/// The vendor blocked our key; no task or recognition goes out before the
/// time it holds. Per process: it saves vendor calls, it guards no budget.
/// Clones share it.
#[derive(Clone, Default)]
pub(crate) struct KeyBlock(Arc<Mutex<Option<Instant>>>);

impl KeyBlock {
    pub(crate) fn is_blocked(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|until| Instant::now() < until)
    }

    /// Block the key when the vendor said it is blocked.
    pub(crate) fn note(&self, kind: Option<VendorErrorKind>) {
        if kind == Some(VendorErrorKind::KeyBlocked) {
            *self.0.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(Instant::now() + KEY_BLOCKED_FOR);
        }
    }
}

/// Solves challenges for agents, once per `solveId`.
pub(crate) struct Solves<Solver> {
    solver: Arc<Solver>,
    exits: Arc<dyn AgentExits>,
    ledger: Arc<dyn SolveLedger>,
    recorder: Arc<dyn UsageRecorder>,
    limits: SolveLimits,
    key_block: KeyBlock,
    /// Where the solves run, so shutdown waits for the ones under way.
    tasks: tokio_util::task::TaskTracker,
}

impl<Solver: CaptchaSolver> Solves<Solver> {
    pub(crate) fn new(
        solver: Arc<Solver>,
        exits: Arc<dyn AgentExits>,
        ledger: Arc<dyn SolveLedger>,
        recorder: Arc<dyn UsageRecorder>,
        limits: SolveLimits,
        key_block: KeyBlock,
        tasks: tokio_util::task::TaskTracker,
    ) -> Self {
        Self {
            solver,
            exits,
            ledger,
            recorder,
            limits,
            key_block,
            tasks,
        }
    }

    /// `task` as it is sent for `agent`: an Enterprise challenge through the
    /// agent's residential exit when it has one, with `user_agent` (its
    /// browser's); anything else as it is. Only an Enterprise challenge
    /// reads the agent's browser network. It runs before the solve is
    /// claimed, so a failed read is a refusal the caller retries, never a
    /// recorded outcome.
    pub(crate) async fn place(
        &self,
        agent: &BrainCaller,
        task: CaptchaTask,
        user_agent: Option<String>,
    ) -> Result<CaptchaTask, ExitUnknown> {
        if !task.task_type.is_enterprise() {
            return Ok(task);
        }
        Ok(match self.exits.upstream_of(&agent.user_id).await? {
            Some(upstream) => task.through(AgentExit {
                upstream,
                user_agent: user_agent.filter(|user_agent| !user_agent.trim().is_empty()),
            }),
            None => task,
        })
    }

    /// Solve `task` for `agent` on `run`, or answer what the first request
    /// with this `solve_id` got. The vendor work runs on its own task, so a
    /// caller that hangs up neither cancels a solve nor skips its usage.
    /// Refusals (a cap, a blocked key) are not recorded: a retry may
    /// pass.
    pub(crate) async fn solve(
        &self,
        agent: &BrainCaller,
        run: SolverRunId,
        solve_id: Uuid,
        task: CaptchaTask,
        span: &Span,
    ) -> Result<SolveOutcome, SolveRefused> {
        let solver = self.solver.clone();
        let key_blocked = self.key_block.is_blocked();
        let claim = SolveClaim {
            solve_id,
            run,
            agent: agent.user_id.clone(),
            caps: self.limits.caps(),
            key_blocked,
        };

        // Claimed, solved, recorded and billed on its own task, so a caller
        // that hangs up never leaves a claimed solve behind.
        let (sender, receiver) = tokio::sync::oneshot::channel();
        let ledger = Arc::clone(&self.ledger);
        let recorder = Arc::clone(&self.recorder);
        let limits = self.limits;
        let solve_span = span.clone();
        let key_block = self.key_block.clone();
        let caller = agent.clone();
        self.tasks.spawn(
            async move {
                let answer = match ledger.claim(&claim).await {
                    Err(error) => Err(SolveRefused::Ledger(error)),
                    Ok(Claimed::New) => {
                        let (Ran { outcome, task_id, .. }, task) =
                            run_placed(solver.as_ref(), task, limits, &solve_span).await;
                        key_block.note(match outcome {
                            SolveOutcome::VendorError { kind } => Some(kind),
                            _ => None,
                        });
                        let _ = ledger
                            .finish(solve_id, &outcome, task_id.as_ref().map(TaskId::as_str))
                            .await
                            .inspect_err(|error| {
                                tracing::error!(error = ?error, "the solve's outcome was not recorded");
                            });
                        if let SolveOutcome::Solved { task_id, .. } = &outcome {
                            bill(
                                recorder,
                                limits.charge_users,
                                &caller,
                                run,
                                Billed {
                                    pricing_model: task.task_type.pricing_model(),
                                    task_type: task.task_type.into(),
                                    task_id,
                                },
                            )
                            .await;
                        }
                        Ok(outcome)
                    }
                    Ok(Claimed::Finished(outcome)) => Ok(outcome),
                    Ok(Claimed::InProgress) => Err(SolveRefused::InProgress),
                    Ok(Claimed::OtherAgent) => Err(SolveRefused::OtherAgent),
                    Ok(Claimed::BudgetExceeded(limit)) => {
                        Ok(SolveOutcome::BudgetExceeded { limit })
                    }
                    Ok(Claimed::KeyBlocked) => Ok(SolveOutcome::VendorError {
                        kind: VendorErrorKind::KeyBlocked,
                    }),
                    Ok(Claimed::Refused(refusal)) => Err(SolveRefused::Run(refusal)),
                };
                let _ = sender.send(answer);
            }
            .instrument(span.clone()),
        );
        // The solve's task always sends an answer; a dropped sender means it
        // died, which the caller sees as the vendor being unavailable.
        receiver.await.unwrap_or(Ok(SolveOutcome::VendorError {
            kind: VendorErrorKind::Unavailable,
        }))
    }
}

/// A task CapSolver answered, and so charges for.
pub(crate) struct Billed<'a> {
    /// Its `ai_pricing` row.
    pub(crate) pricing_model: &'static str,
    /// CapSolver's task type name.
    pub(crate) task_type: &'static str,
    pub(crate) task_id: &'a TaskId,
}

/// Observe a task CapSolver answered (it charges only those) in the tracking
/// journal under its run with CapSolver's task id, and, when `charge_users`
/// is on, charge it on the legacy recorder, which settles it: billed to the
/// agent's creator, kept per agent, as every brain route bills. The journal
/// attributes the call to the agent that made it, never a payer. The journal has
/// no credit dimension, so its usage is `UnsupportedDimensions`: any charge
/// is the recorder's alone.
pub(crate) async fn bill(
    recorder: Arc<dyn UsageRecorder>,
    charge_users: bool,
    caller: &BrainCaller,
    run: SolverRunId,
    billed: Billed<'_>,
) {
    let Billed {
        pricing_model,
        task_type,
        task_id,
    } = billed;
    if charge_users {
        recorder.record(
            UsageContext::new(AiFeature::AgentSession, caller.payer.clone())
                .with_agent_user(caller.user_id.clone())
                .into_provider_credits_event(pricing_model.to_owned(), 1),
        );
    }
    let Some(tracking) = recorder.tracking() else {
        return;
    };
    let (Ok(run_id), Ok(model)) = (
        RunId::try_from(run.0),
        ProviderModel::new(CAPSOLVER_PROVIDER, task_type),
    ) else {
        tracing::error!("the task cannot be identified for tracking");
        return;
    };
    let invocation = TrackedInvocation {
        run_id,
        invocation_id: InvocationId::new(),
        user: caller.user_id.clone(),
        feature: AiFeature::AgentSession,
        entity: None,
        model,
        occurred_at: Utc::now(),
    };
    let evidence = FinalizeInvocation {
        invocation_id: invocation.invocation_id,
        occurred_at: Utc::now(),
        provider_request_id: ProviderRequestId::new(task_id.as_str()).ok(),
        outcome: ProviderOutcome::Succeeded,
        usage: UsageEvidence::Missing(UnresolvedReason::UnsupportedDimensions),
    };
    solver_runs::track(tracking, invocation, evidence).await;
}

/// Create the task, then poll it every `poll_interval` until it is decided,
/// `max_wait` has passed since the start, or CapSolver would answer no more.
/// A rate limit or an outage while polling is waited out, not given up on:
/// the task may still be solved, and charged. Answers the vendor's task id
/// when one was created.
async fn run_task<Solver: CaptchaSolver>(
    solver: &Solver,
    task: &CaptchaTask,
    limits: SolveLimits,
    deadline: Instant,
) -> Ran {
    let ran = |outcome, task_id, polls| Ran {
        outcome,
        task_id,
        polls,
    };
    let task_id = match tokio::time::timeout_at(deadline, solver.create_task(task)).await {
        Err(_) => return ran(SolveOutcome::Timeout, None, 0),
        Ok(Err(error)) => return ran(error.into(), None, 0),
        Ok(Ok(Created::Ready(task_id, solution))) => {
            return ran(solved(task_id.clone(), solution), Some(task_id), 0);
        }
        Ok(Ok(Created::Pending(task_id))) => task_id,
    };

    let mut polls: u32 = 0;
    loop {
        let next = Instant::now() + limits.poll_interval;
        if next >= deadline || polls >= MAX_POLLS_PER_TASK {
            return ran(SolveOutcome::Timeout, Some(task_id), polls);
        }
        tokio::time::sleep_until(next).await;

        polls += 1;
        let polled = tokio::time::timeout_at(deadline, solver.task_result(&task_id)).await;
        match polled {
            Err(_) => return ran(SolveOutcome::Timeout, Some(task_id), polls),
            Ok(Ok(Polled::Pending)) => {}
            Ok(Ok(Polled::Ready(solution))) => {
                return ran(solved(task_id.clone(), solution), Some(task_id), polls);
            }
            // A rate limit or CapSolver out of reach is waited out; any other
            // error CapSolver answers is its last word on the task.
            Ok(Err(
                SolverError::Unreachable | SolverError::Vendor(VendorErrorKind::RateLimited),
            )) => {}
            Ok(Err(error)) => return ran(error.into(), Some(task_id), polls),
        }
    }
}

/// What one task came to: its outcome, CapSolver's id for it, and how many
/// times it was polled.
struct Ran {
    outcome: SolveOutcome,
    task_id: Option<TaskId>,
    polls: u32,
}

/// Whether a task through the agent's exit failed in a way the exit may
/// explain (CapSolver refused or couldn't use the proxy), so it is worth
/// sending once more from CapSolver's own address: a token that may score
/// low beats a certain failure. A spent budget, a blocked key or a rate
/// limit isn't the exit's doing, and a timeout leaves no time to try again.
fn exit_may_explain(outcome: &SolveOutcome) -> bool {
    match outcome {
        SolveOutcome::Unsolvable => true,
        SolveOutcome::VendorError { kind } => matches!(
            kind,
            VendorErrorKind::Unavailable
                | VendorErrorKind::InvalidTask
                | VendorErrorKind::Unsupported
        ),
        SolveOutcome::Solved { .. }
        | SolveOutcome::Timeout
        | SolveOutcome::BudgetExceeded { .. } => false,
    }
}

/// Run `task`, and, when it went through the agent's exit and failed in a
/// way the exit may explain, once more without it. Records on `span`, once
/// each, the task type sent last (`captcha.kind`), how it went out
/// (`captcha.proxy`: `agent_exit`, `none`, or `proxyless_after_exit`),
/// CapSolver's id for the last task and the polls of both. Both share one
/// wait. Answers the last task sent, which is the one billed when it is
/// solved.
async fn run_placed<Solver: CaptchaSolver>(
    solver: &Solver,
    task: CaptchaTask,
    limits: SolveLimits,
    span: &Span,
) -> (Ran, CaptchaTask) {
    let deadline = Instant::now() + limits.max_wait;
    let first = run_task(solver, &task, limits, deadline).await;
    let (ran, sent, proxy) = if task.exit.is_some() && exit_may_explain(&first.outcome) {
        let proxyless = task.proxyless();
        let second = run_task(solver, &proxyless, limits, deadline).await;
        let polls = first.polls + second.polls;
        (Ran { polls, ..second }, proxyless, "proxyless_after_exit")
    } else {
        let proxy = if task.exit.is_some() {
            "agent_exit"
        } else {
            "none"
        };
        (first, task, proxy)
    };
    span.record("captcha.kind", <&'static str>::from(sent.task_type));
    span.record("captcha.proxy", proxy);
    if sent.exit.is_none() && sent.task_type.is_enterprise() {
        span.record("captcha.score_risk", "proxyless");
    }
    span.record("captcha.polls", ran.polls);
    if let Some(task_id) = &ran.task_id {
        span.record("captcha.task_id", task_id.as_str());
    }
    (ran, sent)
}

fn solved(task_id: TaskId, solution: Solution) -> SolveOutcome {
    SolveOutcome::Solved {
        token: solution.token,
        user_agent: solution.user_agent,
        task_id,
    }
}
