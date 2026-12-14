use super::{
    CodeModeError, ExecutionId, ExecutionIdentity, ExecutionRecord, ModelImage, StaticFileId,
};
use agent_session_core::model::AgentSessionId;
use async_trait::async_trait;
use code_execution_core::RunEnvironment;
use macro_user_id::user_id::MacroUserIdStr;
use tokio_util::sync::CancellationToken;

/// Current session turn, read from shared state on every replica.
#[async_trait]
pub trait ExecutionTurns: Send + Sync + 'static {
    /// Starting, running, or blocked turn; absent once stopped, ended, archived, or deleted.
    async fn active(
        &self,
        session: AgentSessionId,
    ) -> Result<Option<macro_uuid::Uuid>, CodeModeError>;
}

/// Authorize a run, then mint a short-lived user credential before starting
/// Deno. Two steps, so a permissions program can wait for its owner between
/// them with no credential minted.
#[async_trait]
pub trait ExecutionCredentials: Send + Sync + 'static {
    /// The account the run acts as, once the owner gate lets it: identity
    /// comes from the session, never from generated code, and owner approval
    /// is applied here.
    async fn approve(
        &self,
        identity: &ExecutionIdentity,
        source: &str,
        cancel: CancellationToken,
    ) -> Result<MacroUserIdStr<'static>, CodeModeError>;
    /// Mint the credential for `actor`, the account [`Self::approve`]
    /// returned. `gated` marks a run the permission gate let through, so the
    /// credential carries the signed `permission_gated` claim services hold
    /// to the gate's rules. Implementations never persist it.
    async fn issue(
        &self,
        identity: &ExecutionIdentity,
        actor: MacroUserIdStr<'static>,
        gated: bool,
        cancel: CancellationToken,
    ) -> Result<IssuedRun, CodeModeError>;
}

/// A run credential and the account it acts as.
pub struct IssuedRun {
    /// What the program runs with.
    pub environment: RunEnvironment,
    /// The account the credential was minted for.
    pub acting_user: MacroUserIdStr<'static>,
}

/// Durable code execution records, always scoped by the owning session.
#[async_trait]
pub trait ExecutionStore: Send + Sync + 'static {
    /// Insert before execution; fail without running tools if persistence is unavailable.
    async fn create(
        &self,
        session: AgentSessionId,
        record: &ExecutionRecord,
    ) -> Result<(), CodeModeError>;
    /// Replace this session's running record. Terminal records are immutable so
    /// delayed writes from cancelled dispatches cannot overwrite the final state.
    async fn save(
        &self,
        session: AgentSessionId,
        record: &ExecutionRecord,
    ) -> Result<(), CodeModeError>;
    /// Fetch only within the authorized session.
    async fn get(
        &self,
        session: AgentSessionId,
        execution: ExecutionId,
    ) -> Result<ExecutionRecord, CodeModeError>;
}

/// Pixels of the static files a program returned in `images`.
#[async_trait]
pub trait ModelImages: Send + Sync + 'static {
    /// Read one static file `owner` owns as a bounded PNG; a file someone
    /// else owns, or anything but a PNG, is an error.
    async fn load_png(
        &self,
        file: &StaticFileId,
        owner: &MacroUserIdStr<'_>,
    ) -> anyhow::Result<ModelImage>;
}

/// A per-owner backend rollout flag: whether a session owner has agent
/// permissions ([`AGENT_PERMISSIONS_FLAG`](super::AGENT_PERMISSIONS_FLAG)).
// Object-safe: code mode holds it as `Arc<dyn OwnerRollout>`.
#[async_trait]
pub trait OwnerRollout: Send + Sync + 'static {
    /// On for `owner`. A flag that cannot be read counts as off.
    async fn enabled(&self, owner: &MacroUserIdStr<'static>) -> bool;
}

/// Off for everyone: hosts without the agent permissions rollout.
pub struct RolloutOff;

#[async_trait]
impl OwnerRollout for RolloutOff {
    async fn enabled(&self, _owner: &MacroUserIdStr<'static>) -> bool {
        false
    }
}

/// Sessions that keep TypeScript though their owner's flag is on, which
/// [`permissions_apply`](super::permissions_apply) can't tell from the
/// session row: a suggestions generation's hidden sessions, whose brief is
/// written in TypeScript. Asked only once the owner's flag reads on, so
/// flag-off owners never pay for it.
// Object-safe: code mode holds it as `Arc<dyn TypeScriptSessions>`.
#[async_trait]
pub trait TypeScriptSessions: Send + Sync + 'static {
    /// Whether `session` keeps TypeScript. One that cannot be read is gated.
    async fn keeps_typescript(&self, session: AgentSessionId) -> bool;
}

/// No session is exempt: hosts that run no suggestion generations.
pub struct NoTypeScriptSessions;

#[async_trait]
impl TypeScriptSessions for NoTypeScriptSessions {
    async fn keeps_typescript(&self, _session: AgentSessionId) -> bool {
        false
    }
}

/// The code-mode kind of a session's current turn.
// Object-safe: the in-process agent and the internal MCP hold it as
// `Arc<dyn CodeModeKinds>`.
#[async_trait]
pub trait CodeModeKinds: Send + Sync + 'static {
    /// The kind `session`'s current turn runs, read from `owner`'s flag the
    /// first time it is asked for that turn and the same for the rest of it.
    /// Asked with no turn running, it reads the flag afresh.
    async fn code_mode_kind(
        &self,
        session: AgentSessionId,
        owner: &MacroUserIdStr<'static>,
    ) -> super::CodeModeKind;

    /// The kind of `turn`, a turn the caller says is current but that
    /// nothing has verified yet: the kind it was given if it has one, without
    /// reading the session, else [`code_mode_kind`](Self::code_mode_kind).
    /// Never settles `turn`.
    async fn claimed_turn_code_mode_kind(
        &self,
        session: AgentSessionId,
        turn: macro_uuid::Uuid,
        owner: &MacroUserIdStr<'static>,
    ) -> super::CodeModeKind {
        let _ = turn;
        self.code_mode_kind(session, owner).await
    }
}

/// Always [`CodeModeKind::TypeScript`](super::CodeModeKind::TypeScript).
pub struct TypeScriptOnly;

#[async_trait]
impl CodeModeKinds for TypeScriptOnly {
    async fn code_mode_kind(
        &self,
        _session: AgentSessionId,
        _owner: &MacroUserIdStr<'static>,
    ) -> super::CodeModeKind {
        super::CodeModeKind::TypeScript
    }
}
