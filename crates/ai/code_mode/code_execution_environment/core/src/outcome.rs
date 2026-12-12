//! Outcomes and the protocol vocabulary shared by every environment and its
//! callers, moved here from `code_execution_core`, which re-exports them.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

/// The checker couldn't decide whether a program checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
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
    /// The place checks run in could not be reached; callers treat it as `Internal`.
    #[error("type checking is unavailable; try again later")]
    Unavailable,
}
