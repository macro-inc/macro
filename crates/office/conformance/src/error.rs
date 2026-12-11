//! Error types for the Office conformance harness.

use opc_core::{OpcError, OpcInvariantViolation, PartPath};

use crate::invariants::PartDiff;

/// Failure returned by a conformance check in [`crate`].
#[derive(Debug, thiserror::Error)]
pub enum ConformanceError {
    /// Engine method (`import`, `export`, `apply_edit`, or `project`) returned an error.
    #[error("engine error during {stage}: {message}")]
    Engine {
        /// Conformance step where the engine failed.
        stage: &'static str,
        /// Engine error description.
        message: String,
    },
    /// Low-level OPC container error.
    #[error(transparent)]
    Opc(#[from] OpcError),
    /// Loro CRDT snapshot/update encode or import error.
    #[error("loro CRDT error during {stage}: {message}")]
    Loro {
        /// Conformance step where Loro failed.
        stage: &'static str,
        /// Loro error description.
        message: String,
    },
    /// Package failed one or more ECMA-376 structural invariants.
    #[error("OPC invariant violations during {stage} ({} found)", violations.len())]
    InvariantViolations {
        /// Stage whose package violated invariants.
        stage: &'static str,
        /// All detected invariant violations.
        violations: Vec<OpcInvariantViolation>,
    },
    /// Unexpected parts were added, removed, or modified compared to the baseline package.
    #[error("unexpected part differences during {stage} ({} diffs)", diffs.len())]
    UnexpectedPartDiffs {
        /// Stage where unexpected differences appeared.
        stage: &'static str,
        /// All unexpected part differences.
        diffs: Vec<PartDiff>,
    },
    /// A surgical edit expected changes to at least one part, but the exported archive was unchanged.
    #[error("surgical edit produced no changes in expected dirty parts ({expected_dirty_parts:?})")]
    SurgicalEditNoOp {
        /// Parts expected to be modified by the surgical edit.
        expected_dirty_parts: Vec<PartPath>,
    },
    /// Two peers or merge schedules failed to converge to identical state, projection, or export.
    #[error("CRDT convergence mismatch in schedule `{schedule}`: {detail}")]
    ConvergenceMismatch {
        /// Schedule identifier that diverged.
        schedule: String,
        /// Human-readable mismatch explanation.
        detail: String,
    },
}
