use agent_session_id::{AgentSessionId, ReplicaId};
use harness_id::HarnessId;
use macro_rpc::convert::{ConversionError, enumeration, invalid};
use macro_rpc::{required, required_into};
use macro_uuid::Uuid;

use crate::generated as proto;
use crate::{
    CommandEnvelope, CommandKind, CommandOutcome, ForwardCommandRequest, ForwardTarget,
    MAX_MESSAGE_BYTES,
};

fn parse_uuid(raw: &str, field: &'static str) -> Result<Uuid, ConversionError> {
    let parsed: Uuid = raw.parse().map_err(|_| invalid(field, "invalid UUID"))?;
    if parsed.is_nil() || parsed.is_max() {
        return Err(invalid(field, "sentinel UUID is not allowed"));
    }
    Ok(parsed)
}

impl From<CommandKind> for proto::CommandKind {
    fn from(kind: CommandKind) -> Self {
        match kind {
            CommandKind::DrainNotifications => Self::DrainNotifications,
            CommandKind::DispatchWaiting => Self::DispatchWaiting,
            CommandKind::ConversationMessage => Self::ConversationMessage,
            CommandKind::PresentTool => Self::PresentTool,
            CommandKind::Open => Self::Open,
            CommandKind::Deliver => Self::Deliver,
            CommandKind::EditQueued => Self::EditQueued,
            CommandKind::RemoveQueued => Self::RemoveQueued,
            CommandKind::SteerQueued => Self::SteerQueued,
            CommandKind::ToolApproval => Self::ToolApproval,
            CommandKind::SetSandboxSize => Self::SetSandboxSize,
            CommandKind::Delete => Self::Delete,
            CommandKind::Reattach => Self::Reattach,
            CommandKind::AttachAdopted => Self::AttachAdopted,
        }
    }
}

impl TryFrom<i32> for CommandKind {
    type Error = ConversionError;

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        enumeration(
            value,
            "kind",
            |proto_kind: proto::CommandKind| match proto_kind {
                proto::CommandKind::Unspecified => None,
                proto::CommandKind::DrainNotifications => Some(Self::DrainNotifications),
                proto::CommandKind::DispatchWaiting => Some(Self::DispatchWaiting),
                proto::CommandKind::ConversationMessage => Some(Self::ConversationMessage),
                proto::CommandKind::PresentTool => Some(Self::PresentTool),
                proto::CommandKind::Open => Some(Self::Open),
                proto::CommandKind::Deliver => Some(Self::Deliver),
                proto::CommandKind::EditQueued => Some(Self::EditQueued),
                proto::CommandKind::RemoveQueued => Some(Self::RemoveQueued),
                proto::CommandKind::SteerQueued => Some(Self::SteerQueued),
                proto::CommandKind::ToolApproval => Some(Self::ToolApproval),
                proto::CommandKind::SetSandboxSize => Some(Self::SetSandboxSize),
                proto::CommandKind::Delete => Some(Self::Delete),
                proto::CommandKind::Reattach => Some(Self::Reattach),
                proto::CommandKind::AttachAdopted => Some(Self::AttachAdopted),
            },
        )
    }
}

impl From<CommandEnvelope> for proto::CommandEnvelope {
    fn from(envelope: CommandEnvelope) -> Self {
        Self {
            kind: proto::CommandKind::from(envelope.kind).into(),
            payload_json: envelope.payload_json,
        }
    }
}

impl TryFrom<proto::CommandEnvelope> for CommandEnvelope {
    type Error = ConversionError;

    fn try_from(message: proto::CommandEnvelope) -> Result<Self, Self::Error> {
        let kind = CommandKind::try_from(message.kind)?;
        if message.payload_json.len() > MAX_MESSAGE_BYTES {
            return Err(invalid("payload_json", "exceeds maximum message size"));
        }
        if kind.is_unit() && !message.payload_json.is_empty() {
            return Err(invalid(
                "payload_json",
                "unit command must carry an empty payload",
            ));
        }
        if !kind.is_unit() && message.payload_json.is_empty() {
            return Err(invalid(
                "payload_json",
                "structured command requires a non-empty payload",
            ));
        }
        Ok(Self {
            kind,
            payload_json: message.payload_json,
        })
    }
}

impl From<ForwardTarget> for proto::forward_command_request::Target {
    fn from(target: ForwardTarget) -> Self {
        match target {
            ForwardTarget::Replica(replica) => Self::ReplicaId(replica.as_uuid().to_string()),
            ForwardTarget::Harness(harness) => Self::HarnessId(harness.as_uuid().to_string()),
        }
    }
}

impl TryFrom<proto::forward_command_request::Target> for ForwardTarget {
    type Error = ConversionError;

    fn try_from(target: proto::forward_command_request::Target) -> Result<Self, Self::Error> {
        match target {
            proto::forward_command_request::Target::ReplicaId(raw) => Ok(Self::Replica(
                ReplicaId::from_uuid(parse_uuid(&raw, "replica_id")?),
            )),
            proto::forward_command_request::Target::HarnessId(raw) => Ok(Self::Harness(
                HarnessId::new_from_uuid(parse_uuid(&raw, "harness_id")?),
            )),
        }
    }
}

impl From<ForwardCommandRequest> for proto::ForwardCommandRequest {
    fn from(request: ForwardCommandRequest) -> Self {
        Self {
            request_id: Some(request.request_id.to_string()),
            session_id: Some(request.session_id.as_uuid().to_string()),
            target: Some(request.target.into()),
            command: Some(request.command.into()),
        }
    }
}

impl TryFrom<proto::ForwardCommandRequest> for ForwardCommandRequest {
    type Error = ConversionError;

    fn try_from(message: proto::ForwardCommandRequest) -> Result<Self, Self::Error> {
        let request_id = parse_uuid(&required!(message.request_id)?, "request_id")?;
        let session_id = AgentSessionId::new_from_uuid(parse_uuid(
            &required!(message.session_id)?,
            "session_id",
        )?);
        let target = required_into!(message.target)?;
        let command = required_into!(message.command)?;
        Ok(Self {
            request_id,
            session_id,
            target,
            command,
        })
    }
}

impl From<CommandOutcome> for proto::ForwardCommandResponse {
    fn from(outcome: CommandOutcome) -> Self {
        let outcome = match outcome {
            CommandOutcome::Completed => proto::CommandOutcome::Completed,
            CommandOutcome::Queued => proto::CommandOutcome::Queued,
        };
        Self {
            outcome: outcome.into(),
        }
    }
}

impl TryFrom<proto::ForwardCommandResponse> for CommandOutcome {
    type Error = ConversionError;

    fn try_from(message: proto::ForwardCommandResponse) -> Result<Self, Self::Error> {
        enumeration(
            message.outcome,
            "outcome",
            |proto_outcome: proto::CommandOutcome| match proto_outcome {
                proto::CommandOutcome::Unspecified => None,
                proto::CommandOutcome::Completed => Some(Self::Completed),
                proto::CommandOutcome::Queued => Some(Self::Queued),
            },
        )
    }
}
