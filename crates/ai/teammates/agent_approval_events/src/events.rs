//! Who receives `macro.agent_approvals` events outside Macro, and in what
//! shape: the access of [`AgentApprovalTopicEvent`] and its public projection.

#[cfg(test)]
mod test;

use crate::{
    AgentApprovalAnsweredMetadata, AgentApprovalOutcome, AgentApprovalRequestedMetadata,
    AgentApprovalTopicEvent,
};
use macro_event_broker_core::access::EventAccess;
use serde::Serialize;
use uuid::Uuid;

impl EventAccess for AgentApprovalTopicEvent {
    type PublicPayload = AgentApprovalPublicEvent;

    fn access(
        &self,
    ) -> Result<
        macro_event_broker_core::access::Access<'_, Self::PublicPayload>,
        macro_event_broker_core::access::AccessError,
    > {
        use macro_event_broker_core::access::{
            Access, Audience, EntityRef, PublicEntityType, PublicEvent, Stage,
        };
        use std::borrow::Cow;

        match self {
            // The agent's own request, announced to that agent alone (its
            // personal webhooks and streams, never the people asked): the
            // whole frozen request, which names no recipient to strip.
            Self::Requested(metadata) => Ok(Access::Public(PublicEvent {
                name: "agent_approvals.request.created",
                entity: EntityRef::new(
                    PublicEntityType::AgentApprovalRequest,
                    metadata.request_id.to_string(),
                ),
                audience: Audience::Recipient {
                    user_id: metadata.agent_user_id.clone(),
                },
                stage: Stage::Stable,
                payload: Cow::Owned(AgentApprovalPublicEvent::Requested(metadata.clone())),
            })),
            // A hint that a person answered, for the asking agent alone: it
            // wakes the agent, which reads the request's state from the
            // approvals service. The recipient routes it and stays out of
            // the body.
            Self::Answered(metadata) => Ok(Access::Public(PublicEvent {
                name: "agent_approvals.request.answered",
                entity: EntityRef::new(
                    PublicEntityType::AgentApprovalRequest,
                    metadata.request_id.to_string(),
                ),
                audience: Audience::Recipient {
                    user_id: metadata.recipient_user_id.clone(),
                },
                stage: Stage::Stable,
                payload: Cow::Owned(AgentApprovalPublicEvent::Answered(metadata.into())),
            })),
        }
    }
}

/// The public projection of [`AgentApprovalTopicEvent`], delivered under the
/// same event names: the answer without its routing recipient.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "schema", schema(as = AgentApprovalTopicEvent))]
#[serde(tag = "event_type", content = "metadata")]
pub enum AgentApprovalPublicEvent {
    /// An agent asked the people in a channel to approve an action.
    #[serde(rename = "agent_approvals.request.created")]
    Requested(AgentApprovalRequestedMetadata),
    /// A person answered an agent's approval request: read its state.
    #[serde(rename = "agent_approvals.request.answered")]
    Answered(PublicAgentApprovalAnswered),
}

/// Public body of `agent_approvals.request.answered`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "schema", schema(as = AgentApprovalAnsweredMetadata))]
pub struct PublicAgentApprovalAnswered {
    /// The agent's team.
    pub team_id: Uuid,
    /// The answered request.
    pub request_id: Uuid,
    /// The answer.
    pub status: AgentApprovalOutcome,
}

impl From<&AgentApprovalAnsweredMetadata> for PublicAgentApprovalAnswered {
    fn from(metadata: &AgentApprovalAnsweredMetadata) -> Self {
        Self {
            team_id: metadata.team_id,
            request_id: metadata.request_id,
            status: metadata.status,
        }
    }
}
