//! Who receives `macro.agent_mail` events outside Macro, and in what shape:
//! the access of [`AgentMailTopicEvent`] and its public projection.

#[cfg(test)]
mod test;

use crate::{AgentMailTopicEvent, InjectionRisk, MailReceivedMetadata};
use chrono::{DateTime, Utc};
use macro_event_broker_core::access::EventAccess;
use serde::Serialize;

impl EventAccess for AgentMailTopicEvent {
    type PublicPayload = AgentMailPublicEvent;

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
            // Mail in an agent's own mailbox wakes that agent alone: only its
            // personal webhooks and streams, never teammates. The recipient
            // routes it and stays out of the body.
            Self::Received(metadata) => Ok(Access::Public(PublicEvent {
                name: "mail.received",
                entity: EntityRef::new(
                    PublicEntityType::AgentMailMessage,
                    metadata.message_id.clone(),
                ),
                audience: Audience::Recipient {
                    user_id: metadata.recipient_user_id.clone(),
                },
                stage: Stage::Stable,
                payload: Cow::Owned(AgentMailPublicEvent::Received(metadata.into())),
            })),
            // An id-only hint for the web app's live view of the mailbox (its
            // team admins), never delivered to the agent's webhooks or stream.
            Self::Changed(_) => Ok(Access::Internal {
                reason: "hint for the web app's live mailbox view; never reaches the agent",
            }),
        }
    }
}

/// The public projection of [`AgentMailTopicEvent`], delivered under the same
/// event names: the metadata without its routing recipient.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "schema", schema(as = AgentMailTopicEvent))]
#[serde(tag = "event_type", content = "metadata")]
pub enum AgentMailPublicEvent {
    /// Mail arrived in an agent teammate's mailbox and passed the screen for
    /// automated and high-risk mail.
    #[serde(rename = "mail.received")]
    Received(PublicMailReceived),
}

/// Public body of `mail.received`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "schema", schema(as = MailReceivedMetadata))]
pub struct PublicMailReceived {
    /// The message, as the agent's mailbox names it (`readMyEmail`).
    pub message_id: String,
    /// When the mailbox received it.
    pub received_at: DateTime<Utc>,
    /// The provider's prompt-injection verdict.
    pub injection_risk: InjectionRisk,
    /// The domain the agent said it expects mail from, when only that let
    /// this automated mail wake it; absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_from_domain: Option<String>,
    /// The W3C `traceparent` of the delivery that noticed the mail, so the
    /// agent's handling joins that trace. Telemetry only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub traceparent: Option<String>,
}

impl From<&MailReceivedMetadata> for PublicMailReceived {
    fn from(metadata: &MailReceivedMetadata) -> Self {
        Self {
            message_id: metadata.message_id.clone(),
            received_at: metadata.received_at,
            injection_risk: metadata.injection_risk,
            expected_from_domain: metadata.expected_from_domain.clone(),
            traceparent: metadata.traceparent.clone(),
        }
    }
}
