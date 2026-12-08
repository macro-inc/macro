//! The machine's vocabulary: phases, inputs, and effects.

use agent_client_protocol::schema::v1::{McpServer, PermissionOptionId, RequestId, SessionId};
use agent_runtime_protocol_core::action::{AgentAction, AgentActionId};
use agent_runtime_protocol_core::schema::v0::{ToRuntimeMessage, ToServerMessage};
use macro_user_id::user_id::MacroUserIdStr;

use crate::error::Result;
use crate::model::HistoryBoundary;

/// An action accepted before there was a live ACP session to send it through.
#[derive(Debug)]
pub(super) struct PendingAction<Token> {
    pub(super) from: Option<MacroUserIdStr<'static>>,
    pub(super) action: AgentAction,
    pub(super) action_id: AgentActionId,
    pub(super) token: Token,
}

/// How a connection answers the agent's `session/request_permission`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, strum::IntoStaticStr)]
#[strum(serialize_all = "camelCase")]
pub enum PermissionPolicy {
    /// Approve the broadest allow option the moment the request arrives.
    /// Right for runtimes in sandboxes this deployment owns, where nothing
    /// the agent can touch is anyone's real machine.
    AutoAccept,
    /// Hold the request open until a user answers it through the control
    /// endpoint. The turn blocks meanwhile, which is the point.
    #[default]
    Prompt,
}

/// A permission request the agent is waiting on, under
/// [`PermissionPolicy::Prompt`].
#[derive(Debug)]
pub(super) struct OutstandingPermission {
    /// The choices the agent offered; an answer naming anything else is
    /// refused rather than forwarded.
    pub(super) options: Vec<PermissionOptionId>,
}

pub(super) enum SessionPhase {
    /// The runtime has not reported its agent ready. Nothing may go out.
    Booting,
    /// Waiting for the agent to acknowledge `initialize`.
    Initializing {
        /// Request id used to recognize the initialize response.
        request_id: RequestId,
    },
    /// Waiting for the agent to create an ACP session.
    Opening {
        /// Request id used to recognize the `session/new` response.
        request_id: RequestId,
        /// How this connection is establishing its ACP session.
        kind: SessionOpening,
    },
    /// The ACP session exists, but its configured model must be acknowledged first.
    ConfiguringModel {
        request_id: RequestId,
        session_id: SessionId,
        model: String,
    },
    Live {
        session_id: SessionId,
        /// The one `elicitation/create` this connection is holding for the
        /// user to answer. Macro allows one at a time; a second is refused
        /// while this is `Some`.
        elicitation: Option<PendingElicitation>,
    },
    Dead,
}

/// An `elicitation/create` the agent is waiting on. Only the id is held:
/// message, schema and mode are in the log for the fold to render, and the
/// machine's one job is to know which id it may answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PendingElicitation {
    pub(super) request_id: RequestId,
}

#[derive(Clone)]
pub(super) enum SessionOpening {
    New,
    Resume(SessionId),
    Load(SessionId),
    /// A `session/resume` of the session already live on this connection,
    /// sent only to hand the agent a new MCP server list. Unlike a resume
    /// that opens the connection, a refusal leaves the session live on the
    /// servers it already had.
    Refresh(SessionId),
}

/// What the agent said it can do about a session it has seen before, and
/// whether it takes HTTP MCP servers, distilled from the `initialize` response.
///
/// Only these facts decide how a session opens, and one connection's
/// answer serves every session on it. The handshake also retains its frames
/// so each session can establish its own durable initialization context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionRestoreSupport {
    /// The agent offers `session/resume`.
    pub resume: bool,
    /// The agent offers `session/load`.
    pub load: bool,
    /// The agent offers HTTP MCP servers (`mcpCapabilities.http`). One that
    /// does not is still sent them, and opens without them only if it
    /// refuses them.
    pub http_mcp: bool,
}

impl SessionRestoreSupport {
    /// What an agent's `initialize` answer offers.
    pub fn of(response: &agent_client_protocol::schema::v1::InitializeResponse) -> Self {
        Self {
            resume: response
                .agent_capabilities
                .session_capabilities
                .resume
                .is_some(),
            load: response.agent_capabilities.load_session,
            http_mcp: response.agent_capabilities.mcp_capabilities.http,
        }
    }
}

/// Where the sessions on one connection learn that its ACP handshake is done.
///
/// Exactly one session runs `initialize` per connection; the rest wait for
/// its answer here rather than initializing again. Retained rather than
/// broadcast, because a session can bind long after the handshake finished
/// and still needs to be told - it reads the current value on subscribe.
///
/// The states are a claim as much as a status: exactly one session may run
/// the handshake, so moving `Pending` to `InFlight` is how a session takes
/// that job and how every other session knows not to.
#[derive(Debug, Clone)]
pub enum HandshakeStatus {
    /// Nobody has started initializing this connection.
    Pending,
    /// A session is initializing it; the rest wait rather than initialize too.
    InFlight,
    /// Durable handshake frames copied into each later session on this transport.
    ReadyWithContext {
        /// Negotiated restore support.
        restore: SessionRestoreSupport,
        /// Original initialize request and response, retained for this connection.
        context: std::sync::Arc<InitializationContext>,
    },
}

/// Observable phase of a session connection.
#[derive(Debug, Clone, PartialEq, Eq, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub enum RuntimeStatus {
    /// Waiting for the runtime to report its agent ready.
    Booting,
    /// The ACP handshake is in flight.
    Handshaking,
    /// Actions flow immediately through this ACP session.
    Live {
        /// Session identifier chosen by the ACP agent.
        session_id: SessionId,
    },
    /// The connection is over; a fresh attach needs a fresh machine.
    Dead,
}

impl RuntimeStatus {
    /// ACP session identifier when the runtime is live.
    #[must_use]
    pub fn session_id(&self) -> Option<&SessionId> {
        match self {
            Self::Live { session_id } => Some(session_id),
            Self::Booting | Self::Handshaking | Self::Dead => None,
        }
    }
}

/// Why a connection is over, as observed by the shell.
///
/// Exhaustive on purpose: every way a connection can end has to name itself,
/// so a dead session's last log line says what actually happened rather than
/// a catch-all. The underlying error details are traced where they occur;
/// this is the *shape* of the death, cheap to match on in tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseReason {
    /// Every handle was dropped; no caller can reach this session again.
    Abandoned,
    /// The transport reported the end of its stream.
    TransportClosed,
    /// The transport failed outright.
    TransportFailed,
    /// The shell could not put an action on the transport.
    SendFailed,
    /// The runtime did not finish its ACP handshake before the deadline.
    HandshakeTimedOut,
    /// The shell could not persist a log entry, and an unlogged session may
    /// not keep running: the log stream is the session's history.
    LogFailed,
    /// The service released an idle connection to free its memory. Nothing
    /// was open and nothing is written: a later attach picks the session up
    /// where its log left it.
    Released,
}

impl std::fmt::Display for CloseReason {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Abandoned => "every handle to the session was dropped",
            Self::TransportClosed => "the transport closed",
            Self::TransportFailed => "the transport failed",
            Self::SendFailed => "an action could not be sent",
            Self::HandshakeTimedOut => "the ACP handshake timed out",
            Self::LogFailed => "a log entry could not be persisted",
            Self::Released => "the idle connection was released",
        })
    }
}

/// One thing that happened to this connection.
#[derive(Debug)]
pub enum Input<Token> {
    /// A caller wants this action delivered.
    Command {
        /// The user whose request this is, when it came from one.
        from: Option<MacroUserIdStr<'static>>,
        /// What to deliver.
        action: AgentAction,
        /// The id the action carries onto the wire, minted at accept.
        action_id: AgentActionId,
        /// Rides along until the action reaches the transport, then comes
        /// back out in [`Effect::Complete`].
        token: Token,
    },
    /// The transport produced a message.
    Inbound(ToServerMessage),
    /// Somebody else on this connection completed the ACP handshake, so this
    /// session may open without initializing anything. Ignored unless the
    /// machine is still booting - the machine that ran the handshake sees its
    /// own result come back this way too.
    Ready {
        /// What that handshake learned about restoring sessions.
        restore: SessionRestoreSupport,
    },
    /// A shared transport supplies the actual initialization frames to persist locally.
    SharedReady {
        /// Negotiated capabilities.
        restore: SessionRestoreSupport,
        /// Handshake from this transport.
        context: std::sync::Arc<InitializationContext>,
    },
    /// The MCP servers the agent should have from now on. A live session is
    /// re-resumed with them between turns; one still opening takes them on
    /// the request it has yet to send, or re-resumes once live.
    ReplaceMcpServers(Vec<McpServer>),
    /// How permission requests the agent sends from now on are answered.
    /// Requests already held open for a user stay open.
    SetPermissionPolicy(PermissionPolicy),
    /// The connection is over. Idempotent: a dead machine ignores it.
    Closed(CloseReason),
}

/// An operation the session state machine asks its driver to perform.
#[derive(Debug)]
pub enum Effect<Token> {
    /// Log then send on the transport.
    Send {
        /// The user whose request this is, for the log entry.
        from: Option<MacroUserIdStr<'static>>,
        /// The envelope to deliver.
        message: ToRuntimeMessage,
    },
    /// Persist an inbound message to the session's log stream.
    Log {
        /// Successful load history selection, committed with this frame.
        boundary: Option<HistoryBoundary>,
        /// The envelope to persist.
        message: ToServerMessage,
    },
    /// Record a shared handshake in this session before opening it.
    EstablishInitialization {
        /// The connection's actual handshake frames.
        context: std::sync::Arc<InitializationContext>,
    },
    /// Persist the ACP session id before allowing prompts onto the wire.
    PersistAcpSession {
        /// Agent-assigned session identifier.
        session_id: SessionId,
    },
    /// This machine ran the connection's `initialize` and learned what the
    /// agent can do. Emitted so the connection can answer for every session
    /// that opens after this one, including those that bind hours later.
    Initialized {
        /// What the handshake learned about restoring sessions.
        restore: SessionRestoreSupport,
    },
    /// Resolve a caller's delivery future.
    Complete {
        /// The token the caller handed in with [`Input::Command`].
        token: Token,
        /// Whether the action reached the transport.
        result: Result<()>,
    },
    /// The runtime reported that the person or agent deliberately ended the
    /// runtime session behind the live ACP session. Never emitted for a
    /// disconnect: only the runtime's explicit `_session/closed` says this.
    RuntimeClosed,
    /// The runtime reported, with `_session/credential_stale`, whether the
    /// agent behind the open ACP session still holds a replaced credential.
    RuntimeCredential {
        /// `true` while it does.
        stale: bool,
    },
    /// Tear the connection down. Always the final effect of its batch; the
    /// machine is [`RuntimeStatus::Dead`] once it appears.
    Stop {
        /// Why, for the shell's diagnostics.
        reason: StopReason,
    },
}

/// Why the machine ended its connection.
///
/// A superset of [`CloseReason`]: the shell reports closes, but the machine
/// also dies of its own causes during the handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    /// The shell reported the connection over.
    Closed(CloseReason),
    /// The handshake could not even be serialized; the detail is the
    /// serializer's.
    HandshakeNotBuildable(String),
    /// A load cannot become live without a durable initialization boundary.
    InitializationNotPersisted,
    /// The agent refused `initialize`.
    InitializationRefused,
    /// The agent answered `initialize` with an invalid response.
    InitializationUnintelligible(String),
    /// The agent cannot restore a previously opened ACP session.
    ResumeUnsupported,
    /// The agent refused `session/new`.
    SessionRefused,
    /// The agent answered `session/new` with something unintelligible; the
    /// detail is the parser's.
    SessionUnintelligible(String),
    /// The runtime refused or did not confirm the configured starting model.
    ModelNotSelected(String),
}

impl StopReason {
    /// Whether the runtime can still be reached when the machine stops for
    /// this reason - true for every death except the transport's own.
    pub(super) fn transport_is_up(&self) -> bool {
        !matches!(
            self,
            Self::Closed(
                CloseReason::TransportClosed
                    | CloseReason::TransportFailed
                    | CloseReason::SendFailed
            )
        )
    }
}

impl std::fmt::Display for StopReason {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Closed(reason) => reason.fmt(formatter),
            Self::HandshakeNotBuildable(detail) => {
                write!(formatter, "could not build the acp handshake: {detail}")
            }
            Self::InitializationNotPersisted => {
                formatter.write_str("load has no durable initialization context")
            }
            Self::InitializationRefused => formatter.write_str("the agent refused initialize"),
            Self::InitializationUnintelligible(detail) => {
                write!(
                    formatter,
                    "the agent returned an invalid initialize response: {detail}"
                )
            }
            Self::ResumeUnsupported => {
                formatter.write_str("the agent supports neither session/resume nor session/load")
            }
            Self::SessionRefused => formatter.write_str("the agent refused session/new"),
            Self::SessionUnintelligible(detail) => {
                write!(
                    formatter,
                    "the agent answered session/new unintelligibly: {detail}"
                )
            }
            Self::ModelNotSelected(model) => {
                write!(
                    formatter,
                    "the agent did not select the configured model {model}"
                )
            }
        }
    }
}

/// Connection-level handshake that each session records before opening.
#[derive(Debug, Clone)]
pub struct InitializationContext {
    /// Initialize request sent on this transport.
    pub request: ToRuntimeMessage,
    /// Its successful response.
    pub response: ToServerMessage,
}
