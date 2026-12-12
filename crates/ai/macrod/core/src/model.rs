//! Validated domain value objects and bounded polling/framing budgets.

pub mod budgets;
pub mod harness;
pub mod ids;
pub mod path;
pub mod screen;

#[cfg(test)]
mod test;

pub use budgets::{DEFAULT_BATCH_LIMIT_BYTES, TranscriptBatchLimit, TurnPollingPolicy};
pub use harness::{
    AgentStatus, DEFAULT_MODEL_SLUG, HarnessKind, ModelSlug, NativeTuiKind, ReasoningEffort,
    SteeringInfo, SteeringMode, SteeringTarget, TranscriptTurn, finished_as,
};
pub use ids::{
    ADOPTED_REQUEST_PREFIX, ADOPTED_SESSION_PREFIX, AcpSessionId, AdoptedRequestId,
    AdoptedSessionId, DomainError, NativeSessionId, NonEmptyId, TerminalAddress,
};
pub use path::{MAX_UNIX_SUN_PATH_BYTES, SocketPath, WorkdirPath};
pub use screen::{
    DialogGeneration, DialogIdentity, LogicalKey, MAX_SCREEN_BYTES, ScreenSnapshot, StateChangeSeq,
};
