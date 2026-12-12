use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::time::Duration;
use uuid::Uuid;

/// Identity assigned by the runner, never by sandbox code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RunId(pub Uuid);

/// A TypeScript ES module exporting an async `main` function, and
/// optionally a second, untrusted module it calls.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecuteRequest {
    /// The SDK program: a complete TypeScript module, including imports and
    /// `export async function main`. It runs in the trusted realm with the
    /// SDK and the run's token.
    pub source: String,
    /// Total budget including queueing and API requests.
    pub timeout_ms: u64,
    /// The module: TypeScript whose exported functions the program calls as
    /// `module.<name>(...args)` (its `main` receives `module`). It runs in a
    /// Deno worker with no credentials, files or environment, may import
    /// `npm:` packages, and reaches only the public internet, never a Macro
    /// host. Only plain JSON-like data crosses between the two. `None` runs
    /// the program exactly as it ran before modules existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    /// For a permission-gated run, the SDK member keys the analyzer found
    /// and the policy allowed (`tasks.create`, `Task.rename`). The run then
    /// records every member the program calls and reports those outside
    /// this set in [`EventKind::Finished`]'s audit, without refusing them
    /// (audit mode), and its requests name the handle they were made
    /// through. `None` runs the program exactly as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_methods: Option<BTreeSet<String>>,
}

/// What a permission-gated run's backstop saw: the SDK members the program
/// called, by the key the analyzer names them with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MethodAudit {
    /// Every member the program called itself (not those the SDK called
    /// for it), request-free ones included.
    pub called: BTreeSet<String>,
    /// Called members that make a request and are outside the approved set:
    /// what the analyzer missed or the table got wrong.
    pub unapproved: BTreeSet<String>,
    /// Request-making members the backstop had nowhere to watch in this run
    /// (object-literal sub-objects of handles it never saw), so a call of
    /// one wouldn't be recorded.
    pub unwatched: BTreeSet<String>,
    /// More distinct keys arrived than an audit keeps; the rest are dropped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

/// Run-only credentials and destinations supplied by the authenticated host.
/// Never serialize this into journals, tool results, or tracing fields.
#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RunEnvironment {
    /// Short-lived user bearer token; no refresh credential is provided.
    pub token: String,
    /// W3C trace context from the trusted host, sent only on authenticated SDK traffic.
    pub trace_headers: std::collections::BTreeMap<String, String>,
    /// Authenticated session handle made available to the program.
    pub session_id: Option<Uuid>,
    /// Current execution handle made available to the program.
    pub execution_id: Option<Uuid>,
    /// Where the SDK sends requests and what its links point at.
    #[serde(flatten)]
    pub endpoints: SdkEndpoints,
    /// Set for a program that runs with nobody watching (a routine step)
    /// instead of an agent's or a person's call.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unattended: Option<Unattended>,
    /// How the program's requests leave its process. Host-only: the child
    /// sees only the hosts it may reach.
    #[serde(skip)]
    pub egress: Egress,
    /// The program is in Macro's SDK language (an agent permissions
    /// program): it is type-checked with the language's `CodeContext` and
    /// every SDK type name declared ambient. Host-only.
    #[serde(skip)]
    pub sdk_language: bool,
}

/// The handles an attended program's `main` receives besides the SDK, which
/// decide the `CodeContext` it is type-checked with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContextShape {
    /// `session`: the run belongs to an agent session.
    pub session: bool,
    /// `execution`: the run is one of the session's code executions.
    pub execution: bool,
    /// The program is in Macro's SDK language: `main` may name only
    /// `macro`, `session`, `execution` and `module`, and every SDK type the
    /// kind table lists is declared ambient, since the language imports
    /// nothing.
    pub sdk_language: bool,
}

impl RunEnvironment {
    /// What `main` receives: `execution` only with `session`, as the
    /// bootstrap passes them.
    pub fn shape(&self) -> ContextShape {
        ContextShape {
            session: self.session_id.is_some(),
            execution: self.session_id.is_some() && self.execution_id.is_some(),
            sdk_language: self.sdk_language,
        }
    }
}

/// How a program's requests reach the SDK hosts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Egress {
    /// Straight from the process to the hosts, which `--allow-net` names.
    #[default]
    Direct,
    /// Through a loopback forwarder the host runs for the run, the only
    /// address `--allow-net` names; it marks every request.
    Proxied,
}

/// The deployment's Macro SDK targets, so a program's requests and links stay
/// in the environment it runs in.
#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SdkEndpoints {
    /// Service base URLs, also used for Deno's network allowlist.
    pub hosts: std::collections::BTreeMap<String, String>,
    /// The web app origin that `webUrl()` links start with.
    pub web_app_url: String,
}

/// How an unattended program runs: its source is TypeScript, and `main`
/// receives `macro` and `arguments` but never the credential.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unattended {
    /// Spread into `main`'s argument beside `macro`.
    pub arguments: serde_json::Map<String, Value>,
    /// No write runs: each one returns an empty result to the program and is
    /// reported as skipped, so a run shows what it would have done. Writes
    /// are every catalog operation that isn't a known read, so an operation
    /// missing from the catalog is a write.
    pub dry_run: bool,
}

/// Frame bytes kept beside a full-size result for its `{"type":"result",...}` envelope.
pub const RESULT_FRAME_OVERHEAD: usize = 256;

/// Server-owned admission and execution limits.
#[derive(Debug, Clone)]
pub struct Limits {
    /// Maximum simultaneous Deno executions.
    pub max_running: usize,
    /// Additional admitted executions waiting for a process slot.
    pub max_queued: usize,
    /// Maximum requested execution lifetime.
    pub max_duration: Duration,
    /// Maximum UTF-8 source length.
    pub max_source_bytes: usize,
    /// Maximum individual child frame, including the final model-facing result.
    pub max_frame_bytes: usize,
    /// Combined stdout and stderr budget per execution.
    pub max_output_bytes: usize,
    /// Largest model-facing result JSON; a larger `data` is replaced by a bounded summary.
    pub max_result_bytes: usize,
    /// Maximum regular events, plus a separate equal budget for advisory progress.
    pub max_events: usize,
    /// Calls of any one SDK operation a program may make; the next one stops
    /// the run with an error naming it. A program reading the same thing in
    /// an unbounded loop would otherwise hammer one API until the deadline
    /// and end with nothing to tell the agent why.
    pub max_calls_per_operation: u32,
    /// CPU time a process may use across its threads before the kernel stops
    /// it; `None` leaves only the wall-clock deadline.
    pub max_cpu: Option<Duration>,
    /// Run processes at a lower scheduling priority than the host, so busy
    /// background programs yield the CPU to its requests.
    pub background: bool,
    /// Largest value, as JSON, that crosses between the program and its
    /// module in one call: the arguments, or what the function returned.
    pub max_module_value_bytes: usize,
    /// Calls of the module's functions a program may make; the next one
    /// fails, naming the limit.
    pub max_module_calls: u32,
    /// Requests a module may send to the internet in one run, redirect hops
    /// included; the next is refused, naming the limit.
    pub max_module_requests: u32,
    /// Bytes a module may read from one response's body.
    pub max_module_response_bytes: u64,
    /// Bytes a module may read from every response body in one run.
    pub max_module_total_response_bytes: u64,
    /// Longest one of a module's requests may take, its body included.
    pub module_request_timeout: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_running: 8,
            max_queued: 16,
            max_duration: Duration::from_secs(30),
            max_source_bytes: 64 * 1024,
            max_frame_bytes: 256 * 1024,
            max_output_bytes: 2 * 1024 * 1024,
            max_result_bytes: 64 * 1024,
            max_events: 1024,
            max_calls_per_operation: 200,
            max_cpu: None,
            background: false,
            max_module_value_bytes: 1024 * 1024,
            max_module_calls: 1000,
            max_module_requests: 200,
            max_module_response_bytes: 16 * 1024 * 1024,
            max_module_total_response_bytes: 64 * 1024 * 1024,
            module_request_timeout: Duration::from_secs(30),
        }
    }
}

impl Limits {
    /// Reject unusable or unreasonable deployment settings before serving traffic.
    pub fn validate(&self) -> Result<(), AdmissionError> {
        if !(1..=64).contains(&self.max_running)
            || self.max_queued > 1024
            || self.max_duration.is_zero()
            || self.max_duration > Duration::from_secs(300)
            || !(1..=1024 * 1024).contains(&self.max_source_bytes)
            || !(1024..=1024 * 1024).contains(&self.max_frame_bytes)
            || self.max_output_bytes < self.max_frame_bytes
            || self.max_output_bytes > 16 * 1024 * 1024
            || self.max_result_bytes < 512
            || self.max_result_bytes + RESULT_FRAME_OVERHEAD > self.max_frame_bytes
            || !(2..=65536).contains(&self.max_events)
            || !(1..=100_000).contains(&self.max_calls_per_operation)
            || !(1024..=16 * 1024 * 1024).contains(&self.max_module_value_bytes)
            || !(1..=100_000).contains(&self.max_module_calls)
            || !(1..=10_000).contains(&self.max_module_requests)
            || !(1024..=256 * 1024 * 1024).contains(&self.max_module_response_bytes)
            || self.max_module_total_response_bytes < self.max_module_response_bytes
            || self.max_module_total_response_bytes > 1024 * 1024 * 1024
            || self.module_request_timeout < Duration::from_secs(1)
            || self.module_request_timeout > Duration::from_secs(300)
            || self
                .max_cpu
                .is_some_and(|cpu| cpu < Duration::from_secs(1) || cpu > self.max_duration)
        {
            return Err(AdmissionError::InvalidLimits);
        }
        Ok(())
    }
}

/// Admission fails before a process is started.
#[derive(Debug, thiserror::Error)]
pub enum AdmissionError {
    /// Invalid startup configuration.
    #[error("invalid execution limits")]
    InvalidLimits,
    /// Empty or oversized source.
    #[error("source must be nonempty and within the configured size limit")]
    InvalidSource,
    /// A caller cannot raise the server's deadline.
    #[error("timeout must be positive and within the configured limit")]
    InvalidTimeout,
    /// A module came with a program that runs unattended, which can't have one.
    #[error("an unattended program can't have a module")]
    UnattendedModule,
    /// Running and queued slots are both occupied.
    #[error("execution capacity exhausted")]
    Busy,
    /// The runner is draining.
    #[error("runner is shutting down")]
    ShuttingDown,
}

/// Stable categories suitable for backend retry and presentation decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureCode {
    /// The program didn't type-check against the SDK, so it never ran.
    Compile,
    /// Program threw or exited without a result.
    Runtime,
    /// Invalid, duplicate, or unsolicited bridge messages.
    Protocol,
    /// Byte, event, consumer, CPU or memory capacity was exceeded.
    Limit,
    /// Runner infrastructure failed.
    Internal,
}

/// A bounded failure description. Source and data must not be traced by callers.
#[derive(Debug, Clone, Serialize, Deserialize, thiserror::Error)]
#[error("{code:?}: {message}")]
pub struct ExecutionFailure {
    /// Machine-readable failure category.
    pub code: FailureCode,
    /// Human-readable diagnostic, potentially containing user data.
    pub message: String,
    /// Which limit a `Limit` failure hit, when the runner knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exceeded: Option<ExceededLimit>,
}

impl ExecutionFailure {
    /// Construct a failure without attaching source or credentials.
    pub fn new(code: FailureCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            exceeded: None,
        }
    }

    /// A `Limit` failure that says which limit the program hit.
    pub fn exceeded(limit: ExceededLimit, message: impl Into<String>) -> Self {
        Self {
            exceeded: Some(limit),
            ..Self::new(FailureCode::Limit, message)
        }
    }
}

/// A limit a program reached, for callers that tell its owner or count it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExceededLimit {
    /// V8 stopped the program at its heap limit.
    Memory {
        /// The most heap the program may hold at once, in MiB.
        heap_mib: u32,
    },
}

/// Exactly one terminal outcome is emitted after process cleanup.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Outcome {
    /// JSON returned by the program, not a trusted assertion about external state.
    Succeeded {
        /// Returned JSON; `undefined` becomes `null`.
        value: Value,
    },
    /// Execution or transport failed.
    Failed {
        /// Failure details.
        error: ExecutionFailure,
    },
    /// Cancellation was requested, including by disconnect.
    Cancelled,
    /// Queueing or execution exhausted its wall-clock budget.
    TimedOut,
}

impl From<ExecutionFailure> for Outcome {
    fn from(error: ExecutionFailure) -> Self {
        Self::Failed { error }
    }
}

/// Supported console levels.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    /// Debug output.
    Debug,
    /// Informational output.
    Info,
    /// Warning output, including raw stderr.
    Warn,
    /// Error output.
    Error,
}

/// Events from the supervisor; program output is untrusted data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventKind {
    /// The execution has been admitted.
    Queued,
    /// A process slot has been acquired.
    Started,
    /// Program console or process stderr.
    Log {
        /// Console severity.
        level: LogLevel,
        /// Untrusted text.
        message: String,
    },
    /// Program-authored progress; not an assertion of external API completion.
    Progress {
        /// Bounded JSON progress data.
        value: Value,
    },
    /// Terminal event, after reaping the process and releasing its scratch directory.
    Finished {
        /// Terminal outcome.
        outcome: Outcome,
        /// A permission-gated run's audit (`ExecuteRequest::approved_methods`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        audit: Option<MethodAudit>,
    },
}

/// Ordered envelope stamped by the supervisor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionEvent {
    /// Supervisor-assigned identity.
    pub run_id: RunId,
    /// Monotonic sequence starting at zero, local to the execution.
    pub sequence: u64,
    /// Event payload.
    #[serde(flatten)]
    pub kind: EventKind,
}

/// One type-checker problem, as the checker reported it. Locations are
/// `<file>:<line>:<column>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    /// The file it is in, when it is in one of the checked files.
    pub file: Option<String>,
    /// The problem with its code, the offending line and its location.
    pub message: String,
}

/// A TypeScript module checked together with others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// Its file name: lowercase letters, digits and `_`, ending in `.ts`.
    pub name: String,
    /// Its source.
    pub source: String,
}

/// The modules a checked program may import besides its own files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramImports {
    /// Only `@macro-inc/sdk`, as an unattended program runs with.
    Sdk,
    /// `@macro-inc/sdk` and `handlebars`, as an attended program runs with.
    SdkAndHandlebars,
}

/// The checker couldn't decide whether a program checks.
#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    /// Empty or oversized source.
    #[error("source must be nonempty and within the configured size limit")]
    InvalidSource,
    /// Every checker slot and queue place is taken.
    #[error("type checking is busy; try again later")]
    Busy,
    /// The checker process failed or ran out of time.
    #[error("type checking failed to run")]
    Internal,
}
