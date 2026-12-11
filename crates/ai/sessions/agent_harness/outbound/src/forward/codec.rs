//! Domain ↔ RPC command envelope and error codecs for replica forwarding.

use agent_harness_core::error::HarnessError;
use agent_harness_core::model::{CommandOutcome as DomainOutcome, HarnessCommand};
use agent_harness_core::ports::CommandTarget;
use agent_harness_rpc::{
    AgentHarnessRpcError, CommandEnvelope, CommandKind, CommandOutcome as RpcOutcome, ErrorCode,
    ErrorResponse, ForwardTarget,
};
use agent_session_core::error::AgentSessionError;
use agent_session_core::model::AgentSessionId;
use ai_billing_core::{AiAdmissionError, DenyReason};

/// Map a domain [`CommandTarget`] to the RPC [`ForwardTarget`].
#[must_use]
pub fn target_to_rpc(target: CommandTarget) -> ForwardTarget {
    match target {
        CommandTarget::Replica(replica) => ForwardTarget::Replica(replica),
        CommandTarget::Harness(harness) => ForwardTarget::Harness(harness),
    }
}

/// Map an RPC [`CommandOutcome`] back to the domain [`DomainOutcome`].
#[must_use]
pub const fn outcome_from_rpc(outcome: RpcOutcome) -> DomainOutcome {
    match outcome {
        RpcOutcome::Completed => DomainOutcome::Completed,
        RpcOutcome::Queued => DomainOutcome::Queued,
    }
}

/// Map a domain [`DomainOutcome`] to the RPC [`RpcOutcome`].
#[must_use]
pub const fn outcome_to_rpc(outcome: DomainOutcome) -> RpcOutcome {
    match outcome {
        DomainOutcome::Completed => RpcOutcome::Completed,
        DomainOutcome::Queued => RpcOutcome::Queued,
    }
}

/// Discriminator for a forwardable [`HarnessCommand`]; returns `None` for
/// internal-only commands (`Turn`, `SessionStopped`, `RuntimeCredential`).
#[must_use]
pub const fn command_kind(command: &HarnessCommand) -> Option<CommandKind> {
    match command {
        HarnessCommand::DrainNotifications => Some(CommandKind::DrainNotifications),
        HarnessCommand::DispatchWaiting => Some(CommandKind::DispatchWaiting),
        HarnessCommand::ConversationMessage(_) => Some(CommandKind::ConversationMessage),
        HarnessCommand::PresentTool { .. } => Some(CommandKind::PresentTool),
        HarnessCommand::Open(_) => Some(CommandKind::Open),
        HarnessCommand::Deliver(_) => Some(CommandKind::Deliver),
        HarnessCommand::EditQueued { .. } => Some(CommandKind::EditQueued),
        HarnessCommand::RemoveQueued { .. } => Some(CommandKind::RemoveQueued),
        HarnessCommand::SteerQueued { .. } => Some(CommandKind::SteerQueued),
        HarnessCommand::ToolApproval(_) => Some(CommandKind::ToolApproval),
        HarnessCommand::SetSandboxSize(_) => Some(CommandKind::SetSandboxSize),
        HarnessCommand::Delete => Some(CommandKind::Delete),
        HarnessCommand::Reattach => Some(CommandKind::Reattach),
        HarnessCommand::AttachAdopted => Some(CommandKind::AttachAdopted),
        HarnessCommand::Turn(_)
        | HarnessCommand::SessionStopped { .. }
        | HarnessCommand::RuntimeCredential { .. } => None,
    }
}

/// Encode a forwardable [`HarnessCommand`] into a typed RPC [`CommandEnvelope`].
///
/// Explicitly refuses internal-only commands (`Turn`, `SessionStopped`,
/// `RuntimeCredential`) so they never cross the wire.
pub fn encode_command(command: &HarnessCommand) -> Result<CommandEnvelope, HarnessError> {
    let Some(kind) = command_kind(command) else {
        return Err(HarnessError::Forward(
            rootcause::report!("internal-only harness command cannot be forwarded over RPC")
                .into_dynamic(),
        ));
    };
    let payload_json = if kind.is_unit() {
        Vec::new()
    } else {
        serde_json::to_vec(command).map_err(|error| {
            HarnessError::Forward(
                rootcause::report!("serialize forwarded command: {error}").into_dynamic(),
            )
        })?
    };
    Ok(CommandEnvelope { kind, payload_json })
}

/// Decode a received RPC [`CommandEnvelope`] back into a [`HarnessCommand`].
///
/// Rejects malformed JSON, internal-only variants (`Turn`, `SessionStopped`,
/// `RuntimeCredential`), and mismatches between `envelope.kind` and the decoded
/// variant with [`ErrorCode::InvalidArgument`].
pub fn decode_command(envelope: &CommandEnvelope) -> Result<HarnessCommand, ErrorResponse> {
    if envelope.kind.is_unit() {
        if !envelope.payload_json.is_empty() {
            return Err(ErrorResponse::new(
                ErrorCode::InvalidArgument,
                "unit command must carry an empty payload",
            ));
        }
        return Ok(match envelope.kind {
            CommandKind::DrainNotifications => HarnessCommand::DrainNotifications,
            CommandKind::DispatchWaiting => HarnessCommand::DispatchWaiting,
            CommandKind::Delete => HarnessCommand::Delete,
            CommandKind::Reattach => HarnessCommand::Reattach,
            CommandKind::AttachAdopted => HarnessCommand::AttachAdopted,
            _ => unreachable!("is_unit covers only unit variants"),
        });
    }
    if envelope.payload_json.is_empty() {
        return Err(ErrorResponse::new(
            ErrorCode::InvalidArgument,
            "structured command requires a non-empty payload",
        ));
    }
    let command: HarnessCommand = serde_json::from_slice(&envelope.payload_json).map_err(|_| {
        ErrorResponse::new(
            ErrorCode::InvalidArgument,
            "malformed forwarded command payload",
        )
    })?;
    let Some(decoded_kind) = command_kind(&command) else {
        return Err(ErrorResponse::new(
            ErrorCode::InvalidArgument,
            "internal-only harness commands cannot be forwarded",
        ));
    };
    if decoded_kind != envelope.kind {
        return Err(ErrorResponse::new(
            ErrorCode::InvalidArgument,
            "forwarded command kind does not match payload variant",
        ));
    }
    Ok(command)
}

fn admission_to_rpc(error: AiAdmissionError) -> ErrorResponse {
    match error {
        AiAdmissionError::Denied(DenyReason::AllowanceExhausted) => ErrorResponse::new(
            ErrorCode::AdmissionAllowanceExhausted,
            DenyReason::AllowanceExhausted.message(),
        ),
        AiAdmissionError::Denied(DenyReason::FreeAllowanceExhausted) => ErrorResponse::new(
            ErrorCode::AdmissionFreeAllowanceExhausted,
            DenyReason::FreeAllowanceExhausted.message(),
        ),
        AiAdmissionError::Denied(DenyReason::OverageLimitReached) => ErrorResponse::new(
            ErrorCode::AdmissionOverageLimitReached,
            DenyReason::OverageLimitReached.message(),
        ),
        AiAdmissionError::Denied(DenyReason::OveragePaymentFailed) => ErrorResponse::new(
            ErrorCode::AdmissionOveragePaymentFailed,
            DenyReason::OveragePaymentFailed.message(),
        ),
        AiAdmissionError::Unavailable => ErrorResponse::new(
            ErrorCode::AdmissionUnavailable,
            "AI usage validation is temporarily unavailable",
        ),
    }
}

/// Map a domain [`HarnessError`] on the receiving replica into a sanitized RPC
/// [`ErrorResponse`] without leaking internal secrets or stack traces.
#[must_use]
pub fn error_to_rpc(error: &HarnessError) -> ErrorResponse {
    match error {
        HarnessError::NotOwner(_) => ErrorResponse::new(
            ErrorCode::NotOwner,
            "target replica does not own this session or harness",
        ),
        HarnessError::Disconnected(_) => {
            ErrorResponse::new(ErrorCode::Disconnected, "agent session is disconnected")
        }
        HarnessError::Handshake(reason) => {
            ErrorResponse::new(ErrorCode::Handshake, handshake_reason(reason))
        }
        HarnessError::Admission(admission) => admission_to_rpc(*admission),
        HarnessError::CursorNotConnected => ErrorResponse::new(
            ErrorCode::CursorNotConnected,
            "connect your Cursor account in Settings -> Agents -> Harness to use @cursor",
        ),
        HarnessError::RepositoryUnavailable => ErrorResponse::new(
            ErrorCode::RepositoryUnavailable,
            "repository is not available to this user",
        ),
        HarnessError::Session(session_error) => session_error_to_rpc(session_error),
        _ => ErrorResponse::new(ErrorCode::Failed, "harness command failed on peer replica"),
    }
}

/// Known static messages carried by [`AgentSessionError::RuntimeUnavailable`].
const RUNTIME_UNAVAILABLE_CONTEXT_BUSY: &str = "conversation context stayed busy; retry admission";
const RUNTIME_UNAVAILABLE_NO_OPEN: &str =
    "this agent's machine did not open the session; make sure macrod is running and up to date";
const RUNTIME_UNAVAILABLE_DEFAULT: &str =
    "the agent runtime is temporarily unavailable; please retry";

fn runtime_unavailable_reason(message: &str) -> &'static str {
    match message {
        RUNTIME_UNAVAILABLE_CONTEXT_BUSY => RUNTIME_UNAVAILABLE_CONTEXT_BUSY,
        RUNTIME_UNAVAILABLE_NO_OPEN => RUNTIME_UNAVAILABLE_NO_OPEN,
        _ => RUNTIME_UNAVAILABLE_DEFAULT,
    }
}

/// Known static messages carried by [`HarnessError::Handshake`] and
/// [`AgentSessionError::Handshake`] across replicas.
const HANDSHAKE_ADOPT_FAILED: &str = "the runtime did not load the adopted session";
const HANDSHAKE_ADOPT_TIMED_OUT: &str =
    "timed out waiting for the runtime to load the adopted session";
const HANDSHAKE_DEFAULT: &str = "the runtime handshake failed";

fn handshake_reason(message: &str) -> &'static str {
    match message {
        HANDSHAKE_ADOPT_FAILED => HANDSHAKE_ADOPT_FAILED,
        HANDSHAKE_ADOPT_TIMED_OUT => HANDSHAKE_ADOPT_TIMED_OUT,
        _ => HANDSHAKE_DEFAULT,
    }
}

fn session_error_to_rpc(error: &AgentSessionError) -> ErrorResponse {
    match error {
        AgentSessionError::Draining(_) => {
            ErrorResponse::new(ErrorCode::Draining, "target replica is draining")
        }
        AgentSessionError::NotFound(_) => {
            ErrorResponse::new(ErrorCode::NotFound, "agent session was not found")
        }
        AgentSessionError::Disconnected(_) => {
            ErrorResponse::new(ErrorCode::Disconnected, "agent session is disconnected")
        }
        AgentSessionError::ManagedElsewhere(_) => ErrorResponse::new(
            ErrorCode::ManagedElsewhere,
            "agent session is managed by another live replica",
        ),
        AgentSessionError::FencedOut(_) => {
            ErrorResponse::new(ErrorCode::FencedOut, "agent session write was fenced out")
        }
        AgentSessionError::Forbidden => ErrorResponse::new(
            ErrorCode::Forbidden,
            "caller may not control this agent session",
        ),
        AgentSessionError::Archived(_) => {
            ErrorResponse::new(ErrorCode::Archived, "agent session is archived")
        }
        AgentSessionError::Admission(admission) => admission_to_rpc(*admission),
        AgentSessionError::QueuedControlNotFound => ErrorResponse::new(
            ErrorCode::QueuedControlNotFound,
            "no queued action with this id",
        ),
        AgentSessionError::QueuedControlNotEditable => ErrorResponse::new(
            ErrorCode::QueuedControlNotEditable,
            "only queued prompts can be edited",
        ),
        AgentSessionError::EmptyQueuedPrompt => ErrorResponse::new(
            ErrorCode::EmptyQueuedPrompt,
            "queued prompt cannot be empty",
        ),
        AgentSessionError::ControlQueueFull(_) => ErrorResponse::new(
            ErrorCode::ControlQueueFull,
            "agent session has too many queued actions",
        ),
        AgentSessionError::PermissionRequestNotFound(_) => ErrorResponse::new(
            ErrorCode::PermissionRequestNotFound,
            "no pending permission request with this id",
        ),
        AgentSessionError::PermissionOptionUnknown(_) => ErrorResponse::new(
            ErrorCode::PermissionOptionUnknown,
            "requested permission option was not offered",
        ),
        AgentSessionError::ElicitationNotPending(_) => ErrorResponse::new(
            ErrorCode::ElicitationNotPending,
            "no pending elicitation matching that request id",
        ),
        AgentSessionError::NoRuntimeAccess(reason) => {
            ErrorResponse::owned(ErrorCode::NoRuntimeAccess, reason.clone())
        }
        AgentSessionError::RuntimeUnavailable(reason) => {
            ErrorResponse::new(ErrorCode::RuntimeUnavailable, reason)
        }
        AgentSessionError::Handshake(reason) => {
            ErrorResponse::new(ErrorCode::Handshake, handshake_reason(reason))
        }
        _ => ErrorResponse::new(ErrorCode::Failed, "session command failed on peer replica"),
    }
}

/// Map an [`AgentHarnessRpcError`] returned by a peer replica back into a
/// domain [`HarnessError`].
#[must_use]
pub fn rpc_error_to_harness(session: AgentSessionId, error: AgentHarnessRpcError) -> HarnessError {
    match error {
        AgentHarnessRpcError::Service { code, message } => match code {
            ErrorCode::NotOwner => HarnessError::NotOwner(session),
            ErrorCode::Draining => HarnessError::Session(AgentSessionError::Draining(session)),
            ErrorCode::Disconnected => HarnessError::Disconnected(session),
            ErrorCode::NotFound => HarnessError::Session(AgentSessionError::NotFound(session)),
            ErrorCode::ManagedElsewhere => {
                HarnessError::Session(AgentSessionError::ManagedElsewhere(session))
            }
            ErrorCode::FencedOut => HarnessError::Session(AgentSessionError::FencedOut(session)),
            ErrorCode::Forbidden => HarnessError::Session(AgentSessionError::Forbidden),
            ErrorCode::Archived => HarnessError::Session(AgentSessionError::Archived(session)),
            ErrorCode::AdmissionAllowanceExhausted => {
                HarnessError::Admission(AiAdmissionError::Denied(DenyReason::AllowanceExhausted))
            }
            ErrorCode::AdmissionFreeAllowanceExhausted => HarnessError::Admission(
                AiAdmissionError::Denied(DenyReason::FreeAllowanceExhausted),
            ),
            ErrorCode::AdmissionOverageLimitReached => {
                HarnessError::Admission(AiAdmissionError::Denied(DenyReason::OverageLimitReached))
            }
            ErrorCode::AdmissionOveragePaymentFailed => {
                HarnessError::Admission(AiAdmissionError::Denied(DenyReason::OveragePaymentFailed))
            }
            ErrorCode::AdmissionUnavailable => {
                HarnessError::Admission(AiAdmissionError::Unavailable)
            }
            ErrorCode::QueuedControlNotFound => {
                HarnessError::Session(AgentSessionError::QueuedControlNotFound)
            }
            ErrorCode::QueuedControlNotEditable => {
                HarnessError::Session(AgentSessionError::QueuedControlNotEditable)
            }
            ErrorCode::EmptyQueuedPrompt => {
                HarnessError::Session(AgentSessionError::EmptyQueuedPrompt)
            }
            ErrorCode::ControlQueueFull => {
                HarnessError::Session(AgentSessionError::ControlQueueFull(session))
            }
            ErrorCode::PermissionRequestNotFound => {
                HarnessError::Session(AgentSessionError::PermissionRequestNotFound(session))
            }
            ErrorCode::PermissionOptionUnknown => {
                HarnessError::Session(AgentSessionError::PermissionOptionUnknown(session))
            }
            ErrorCode::ElicitationNotPending => {
                HarnessError::Session(AgentSessionError::ElicitationNotPending(session))
            }
            ErrorCode::NoRuntimeAccess => {
                HarnessError::Session(AgentSessionError::NoRuntimeAccess(message))
            }
            ErrorCode::RuntimeUnavailable => HarnessError::Session(
                AgentSessionError::RuntimeUnavailable(runtime_unavailable_reason(&message)),
            ),
            ErrorCode::Handshake => HarnessError::Handshake(handshake_reason(&message).to_owned()),
            ErrorCode::CursorNotConnected => HarnessError::CursorNotConnected,
            ErrorCode::RepositoryUnavailable => HarnessError::RepositoryUnavailable,
            ErrorCode::InvalidArgument | ErrorCode::Failed => HarnessError::Forward(
                rootcause::report!("peer rejected forwarded command ({code}): {message}")
                    .into_dynamic(),
            ),
        },
        other => HarnessError::Forward(
            rootcause::report!("forwarded command RPC failed: {other}").into_dynamic(),
        ),
    }
}
