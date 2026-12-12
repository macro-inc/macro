use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::time::Duration;
use uuid::Uuid;

// Moved to the environment contract; re-exported so callers keep their imports.
pub use code_execution_environment_core::{
    CheckError, Diagnostic, ExceededLimit, ExecutionFailure, FailureCode, LogLevel, MethodAudit,
    Outcome, SourceFile,
};
use code_execution_environment_core::{ModuleLimits, Priority, RunLimits};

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

/// Run-only credentials and destinations supplied by the authenticated host.
/// Never put this into journals, tool results, or tracing fields.
#[derive(Clone, Default)]
pub struct RunEnvironment {
    /// Short-lived user bearer token; no refresh credential is provided.
    pub token: String,
    /// Authenticated session handle made available to the program.
    pub session_id: Option<Uuid>,
    /// Current execution handle made available to the program.
    pub execution_id: Option<Uuid>,
    /// Where the SDK sends requests and what its links point at.
    pub endpoints: SdkEndpoints,
    /// Set for a program that runs with nobody watching (a routine step)
    /// instead of an agent's or a person's call.
    pub unattended: Option<Unattended>,
    /// The program is in Macro's SDK language (an agent permissions
    /// program): it is type-checked with the language's `CodeContext` and
    /// every SDK type name declared ambient. Host-only.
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

/// The deployment's Macro SDK targets, so a program's requests and links stay
/// in the environment it runs in.
pub type SdkEndpoints = code_execution_environment_core::Endpoints;

/// How an unattended program runs: its source is TypeScript, and `main`
/// receives `macro` and `arguments` but never the credential. A dry run
/// sends no writes: each one returns an empty result to the program and is
/// reported as skipped. Writes are every catalog operation that isn't a
/// known read, so an operation missing from the catalog is a write.
pub use code_execution_environment_core::Unattended;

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
    /// What one run that has `deadline` left may use.
    pub fn run_limits(&self, deadline: Duration) -> RunLimits {
        RunLimits {
            deadline,
            max_frame_bytes: self.max_frame_bytes,
            max_output_bytes: self.max_output_bytes,
            max_result_bytes: self.max_result_bytes,
            max_calls_per_operation: self.max_calls_per_operation,
            max_cpu: self.max_cpu,
            priority: if self.background {
                Priority::Background
            } else {
                Priority::Attended
            },
            module: ModuleLimits {
                max_value_bytes: self.max_module_value_bytes,
                max_calls: self.max_module_calls,
                max_requests: self.max_module_requests,
                max_response_bytes: self.max_module_response_bytes,
                max_total_response_bytes: self.max_module_total_response_bytes,
                request_timeout: self.module_request_timeout,
            },
        }
    }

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
    /// The executor is draining.
    #[error("runner is shutting down")]
    ShuttingDown,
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

/// The modules an unattended program (a routine step) may import besides
/// its own files.
pub const SDK_IMPORTS: [&str; 1] = ["@macro-inc/sdk"];
/// The modules an attended program may import besides its own files.
pub const SDK_AND_HANDLEBARS_IMPORTS: [&str; 2] = ["@macro-inc/sdk", "handlebars"];

/// `imports` as a check request names them.
pub fn check_imports(imports: &[&str]) -> BTreeSet<String> {
    imports.iter().map(|&import| import.to_owned()).collect()
}
