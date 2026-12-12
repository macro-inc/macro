//! One run: what is asked of an environment and what it streams back.

use crate::{LogLevel, MethodAudit, Outcome};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
use uuid::Uuid;

/// Everything one run needs: the program, its credentials and destinations,
/// and the limits it runs under.
#[derive(Debug, Clone)]
pub struct RunRequest {
    /// Identity assigned by the caller, for traces and logs.
    pub run_id: Uuid,
    /// What runs.
    pub program: Program,
    /// Run-only credentials and destinations.
    pub context: RunContext,
    /// What the run may use.
    pub limits: RunLimits,
}

/// The code of one run. Its text is user data: never trace or log it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// A TypeScript module exporting `async function main`.
    pub source: String,
    /// The untrusted module the program calls as `module.<name>(...)`, run
    /// with no credentials and only the public internet.
    pub module: Option<String>,
    /// For a permission-gated run (audit mode), the SDK member keys the
    /// policy allowed; calls outside them are reported in
    /// [`Finished::audit`], not refused.
    pub approved_methods: Option<BTreeSet<String>>,
}

/// Run-only credentials and destinations. `Debug` hides the token; never
/// serialize this into journals, tool results or tracing fields.
#[derive(Debug, Clone)]
pub struct RunContext {
    /// Short-lived bearer token the program's SDK calls carry.
    pub token: RunToken,
    /// Authenticated session handle made available to the program.
    pub session_id: Option<Uuid>,
    /// Current execution handle made available to the program.
    pub execution_id: Option<Uuid>,
    /// Where the SDK sends requests and what its links point at.
    pub endpoints: Endpoints,
    /// Set for a program that runs with nobody watching (a routine step).
    pub unattended: Option<Unattended>,
}

/// A run's bearer token. `Debug` never prints it; read it with
/// [`RunToken::expose`] only where it is handed to the program.
#[derive(Clone, PartialEq, Eq)]
pub struct RunToken(String);

impl RunToken {
    /// Wrap a token.
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }

    /// The token itself, for the program's context and redaction only.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for RunToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RunToken(..)")
    }
}

/// The deployment's Macro SDK targets, so a program's requests and links stay
/// in the environment it runs in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Endpoints {
    /// Service base URLs by SDK host name; also the run's network allowlist.
    pub hosts: BTreeMap<String, String>,
    /// The web app origin that `webUrl()` links start with.
    pub web_app_url: String,
}

/// How an unattended program runs: `main` receives `macro` and `arguments`
/// but never the credential.
#[derive(Debug, Clone, PartialEq)]
pub struct Unattended {
    /// Spread into `main`'s argument beside `macro`.
    pub arguments: serde_json::Map<String, Value>,
    /// No write runs: each returns an empty result and is reported skipped.
    pub dry_run: bool,
}

/// What one run may use. The environment enforces every field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunLimits {
    /// Time left for the run, startup included.
    pub deadline: Duration,
    /// Largest single frame the program may write.
    pub max_frame_bytes: usize,
    /// Combined stdout and stderr budget.
    pub max_output_bytes: usize,
    /// Largest result JSON; a larger attended result is summarized.
    pub max_result_bytes: usize,
    /// Calls of any one SDK operation; the next one fails the run.
    pub max_calls_per_operation: u32,
    /// CPU time the run may use; `None` leaves only the deadline.
    pub max_cpu: Option<Duration>,
    /// How the run's CPU share compares with others'.
    pub priority: Priority,
    /// What the program's module may use.
    pub module: ModuleLimits,
}

/// A run's scheduling priority.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    /// Someone is waiting for it.
    #[default]
    Attended,
    /// Nobody is waiting: it yields the CPU to attended runs.
    Background,
}

/// What a program's module may use in one run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleLimits {
    /// Largest value, as JSON, crossing between program and module in one call.
    pub max_value_bytes: usize,
    /// Calls of the module's functions.
    pub max_calls: u32,
    /// Requests to the internet, redirect hops included.
    pub max_requests: u32,
    /// Bytes read from one response body.
    pub max_response_bytes: u64,
    /// Bytes read from every response body.
    pub max_total_response_bytes: u64,
    /// Longest one request may take, its body included.
    pub request_timeout: Duration,
}

/// One message of a run's stream. Program output is untrusted data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Frame {
    /// Program console or process stderr, the token already removed.
    Log {
        /// Console severity.
        level: LogLevel,
        /// Untrusted text.
        message: String,
    },
    /// Program-authored progress; not an assertion of completed API calls.
    Progress {
        /// Bounded JSON progress data.
        value: Value,
    },
    /// The last frame, sent after every process of the run is reaped.
    Finished(Finished),
}

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finished {
    /// The terminal outcome.
    pub outcome: Outcome,
    /// A permission-gated run's audit ([`Program::approved_methods`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audit: Option<MethodAudit>,
    /// What the run's process used, when it started one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<ProcessUsage>,
    /// The result's size before it was summarized, when it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_summarized_from_bytes: Option<usize>,
}

/// How a run's process ended and what it used, for its process span.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessUsage {
    /// Exit code, when it exited by itself.
    pub exit_code: Option<i32>,
    /// The signal that ended it, when one did.
    pub signal: Option<i32>,
    /// Wall-clock time from spawn to reap.
    pub wall_ms: u64,
    /// User plus system CPU time.
    pub cpu_ms: Option<u64>,
    /// Peak memory.
    pub peak_memory_bytes: Option<u64>,
    /// The environment killed it (cancel, deadline, a limit).
    pub killed: bool,
    /// Taken from a pre-booted pool, when the environment has one.
    pub warm: Option<bool>,
}

/// A run that never started.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StartError {
    /// Every run slot is taken.
    #[error("code execution is busy")]
    Busy,
    /// The environment can't be reached or isn't ready.
    #[error("code execution is unavailable")]
    Unavailable,
    /// The environment refused the request as malformed.
    #[error("invalid run request: {0}")]
    InvalidRequest(&'static str),
}
