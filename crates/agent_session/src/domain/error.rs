use crate::domain::model::AgentSessionId;
use agent_runtime_protocol::domain::action::ActionError;
use agent_runtime_protocol::domain::ports::TransportError;
#[cfg(feature = "admission")]
pub use ai_billing::AiAdmissionError;
use model_owner::OwnerType;
use thiserror::Error;

pub type Result<T, E = AgentSessionError> = std::result::Result<T, E>;

/// The `code` of a refusal of a prompt the agent may not run on its registered
/// runtime: on the session API's 403 and on its `command_rejected` event.
pub const NO_RUNTIME_ACCESS_CODE: &str = "no_runtime_access";

/// Why no session opens on an agent teammate's computer, as callers show it.
pub const TEAM_AGENT_COMPUTER_MESSAGE: &str =
    "This computer belongs to an agent teammate. Message them instead.";

#[derive(Error, Debug)]
pub enum AgentSessionError {
    /// Message admission is busy; callers may retry without losing queued work.
    #[error("agent reply is busy; retry the request")]
    ReplyBusy(rootcause::Report),
    /// Invalid session activity paging input.
    #[error("{0}")]
    InvalidActivityQuery(&'static str),
    /// Speculative sessions cannot belong to a conversation or a message.
    #[error("a warm session cannot have conversation or message provenance")]
    InvalidSessionPurpose,
    /// No session has been created under this identity yet.
    #[error("agent session {0} was not found")]
    NotFound(AgentSessionId),
    /// New Macro-funded work was refused before execution.
    #[cfg(feature = "admission")]
    #[error(transparent)]
    Admission(#[from] AiAdmissionError),
    /// Invalid link or channel sharing input.
    #[error("{0}")]
    InvalidSharing(&'static str),
    /// Explicit owner-team sharing was rejected by the shared policy.
    #[error(transparent)]
    TeamSharing(models_permissions::share_permission::team_share::TeamSharePolicyError),
    /// Sharing facts changed while an owner update was in flight.
    #[error("sharing changed; reload and try again")]
    SharingChanged,
    /// A repository or branch cannot be used by this session.
    #[error("{0}")]
    InvalidRepositorySelection(&'static str),
    #[error("agent session {0} already has an active transport")]
    AlreadyConnected(AgentSessionId),
    #[error("agent session {0} is managed by another live replica")]
    ManagedElsewhere(AgentSessionId),
    /// This replica is shutting down, so it started nothing it could not
    /// finish. Retryable: another replica is serving, and the retry lands
    /// there.
    #[error("this replica is draining; retry agent session {0} on another")]
    Draining(AgentSessionId),
    #[error("agent session {0} write was fenced out: another replica claimed the session")]
    FencedOut(AgentSessionId),
    #[error("acp handshake failed: {0}")]
    Handshake(String),
    #[error("agent session {0} is no longer connected")]
    Disconnected(AgentSessionId),
    /// A session cannot be opened because the bot's externally run runtime
    /// is not in a state to serve it. Says what the operator has to fix.
    #[error("{0}")]
    RuntimeUnavailable(&'static str),
    /// The bot's harness is an agent teammate's computer: people message the
    /// agent, and no session is started there.
    #[error("{}", TEAM_AGENT_COMPUTER_MESSAGE)]
    TeamAgentComputer,
    #[error("this bot already has a session for this thread")]
    ThreadSessionExists,
    /// A create named an id a session already holds. Ids are minted by the
    /// client so a surface can open on the final id before the create
    /// answers; two creates under one id is a client bug, not a retry.
    #[error("agent session {0} already exists")]
    SessionIdTaken(AgentSessionId),
    #[error("the session owner is not a known user")]
    UnknownOwner,
    /// A path that runs as the session's owner - spending their credentials,
    /// attributing work to them, granting them access - met an owner that is
    /// not a user. Every session is user-owned today; this is the boundary
    /// that says so out loud instead of assuming it.
    #[error("this path needs a user-owned session, but the owner is a {0}")]
    OwnerNotUser(OwnerType),
    #[error("expected a GitHub PR URL: https://github.com/owner/repo/pull/number")]
    InvalidPullRequestUrl,
    #[error("invalid agent session name: {0}")]
    InvalidName(&'static str),
    #[error("agent session {0} is archived")]
    Archived(AgentSessionId),
    /// The session answers an agent conversation's channel, which archiving
    /// it would leave unanswered. Starting fresh in the conversation retires
    /// it instead.
    #[error(
        "agent session {0} answers an agent conversation; start fresh there instead of archiving it"
    )]
    AnswersConversation(AgentSessionId),
    #[error("a preview request may name at most {0} sessions")]
    TooManyPreviewIds(usize),
    #[error("a pull request lookup may name at most {0} pull requests")]
    TooManyPullRequests(usize),
    #[error("the caller may not control this agent session")]
    Forbidden,
    /// A prompt may not run on the agent's registered runtime: a resident's
    /// owner, or a coding agent's prompter, has no User access to it. The
    /// text says which, for the person prompting.
    #[error("{0}")]
    NoRuntimeAccess(String),
    #[error("no queued action with this id; it may already have been dispatched")]
    QueuedControlNotFound,
    #[error("only queued prompts can be edited")]
    QueuedControlNotEditable,
    #[error("a queued prompt cannot be edited to say nothing; remove it instead")]
    EmptyQueuedPrompt,
    #[error("agent session {0} has too many queued actions")]
    ControlQueueFull(AgentSessionId),
    #[error(
        "agent session {0} has no open permission request with this id; it may already have been answered or cancelled"
    )]
    PermissionRequestNotFound(AgentSessionId),
    #[error("agent session {0} was not offered that permission option")]
    PermissionOptionUnknown(AgentSessionId),
    #[error(
        "agent session {0} cannot be restored because the agent supports neither session/resume nor session/load"
    )]
    ResumeUnsupported(AgentSessionId),
    /// The answer names an elicitation the live connection is not holding:
    /// already answered, cancelled by a stop, lost with the connection, or
    /// never asked.
    #[error("agent session {0} has no pending elicitation matching that request id")]
    ElicitationNotPending(AgentSessionId),
    #[error("agent session {0} action delivery timed out")]
    DeliveryTimedOut(AgentSessionId),
    #[error("agent session {0} log persistence timed out")]
    LogTimedOut(AgentSessionId),
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error(transparent)]
    Action(#[from] ActionError),
    #[error(transparent)]
    Acp(#[from] agent_client_protocol::Error),
    #[error("{0}")]
    Unknown(#[from] anyhow::Error),
    /// A fold or comms step failed while keeping a session's channel in step
    /// with its log.
    #[error("{0}")]
    Fold(rootcause::Report),
}

impl From<rootcause::Report> for AgentSessionError {
    fn from(report: rootcause::Report) -> Self {
        #[cfg(feature = "admission")]
        if let Some(error) = report.downcast_current_context::<AiAdmissionError>() {
            return Self::Admission(*error);
        }
        Self::Fold(report)
    }
}

impl AgentSessionError {
    /// Whether this is an answer the caller is meant to get, not a fault: the
    /// owner's AI allowance does not cover the work. Callers log and trace it
    /// below error, so error spans and error logs stay about faults; an
    /// unreachable billing check is still a fault.
    pub fn is_expected_refusal(&self) -> bool {
        #[cfg(feature = "admission")]
        if matches!(self, Self::Admission(AiAdmissionError::Denied(_))) {
            return true;
        }
        false
    }
}
