//! Who receives `macro.passwords` events outside Macro, and in what shape:
//! the access of [`PasswordTopicEvent`] and its public projection.

#[cfg(test)]
mod test;

use crate::vault::PasswordVaultTopicEvent;
use crate::{
    AccessRequestResolution, AccessRequestResolvedMetadata, CredentialChangedMetadata,
    CredentialRequestAnsweredMetadata, CredentialRequestOutcome, CredentialRequestedMetadata,
    PasswordTopicEvent,
};
use macro_event_broker_core::access::EventAccess;
use macro_event_broker_core::access::Unexposed;
use serde::Serialize;
use uuid::Uuid;

impl EventAccess for PasswordTopicEvent {
    type PublicPayload = PasswordPublicEvent;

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
            // A vault fact is addressed to one account: only its personal
            // webhooks and streams receive it, never teammates or entity
            // accessors. The recipient routes it and stays out of the body.
            Self::AccessRequestResolved(metadata) => Ok(Access::Public(PublicEvent {
                name: "passwords.access_request.resolved",
                entity: EntityRef::new(
                    PublicEntityType::PasswordItem,
                    metadata.item_id.to_string(),
                ),
                audience: Audience::Recipient {
                    user_id: metadata.recipient_user_id.clone(),
                },
                stage: Stage::Stable,
                payload: Cow::Owned(PasswordPublicEvent::AccessRequestResolved(metadata.into())),
            })),
            // A hint to drop a cached credential, for the one agent that
            // may use the item.
            Self::CredentialChanged(metadata) => Ok(Access::Public(PublicEvent {
                name: "passwords.credential.changed",
                entity: EntityRef::new(
                    PublicEntityType::PasswordItem,
                    metadata.item_id.to_string(),
                ),
                audience: Audience::Recipient {
                    user_id: metadata.recipient_user_id.clone(),
                },
                stage: Stage::Stable,
                payload: Cow::Owned(PasswordPublicEvent::CredentialChanged(metadata.into())),
            })),
            // An agent's request to the people in a channel, announced to the
            // asking agent alone, its body as webhooks delivered it before
            // declared access: the whole frozen request, which names no
            // recipient to strip.
            Self::CredentialRequested(metadata) => Ok(Access::Public(PublicEvent {
                name: "passwords.credential_request.created",
                entity: EntityRef::new(
                    PublicEntityType::PasswordCredentialRequest,
                    metadata.request_id.to_string(),
                ),
                audience: Audience::Recipient {
                    user_id: metadata.agent_user_id.clone(),
                },
                stage: Stage::Stable,
                payload: Cow::Owned(PasswordPublicEvent::CredentialRequested(metadata.clone())),
            })),
            // A hint that a person answered the agent's request, for that
            // agent alone; it reads the request's state from the vault.
            Self::CredentialRequestAnswered(metadata) => Ok(Access::Public(PublicEvent {
                name: "passwords.credential_request.answered",
                entity: EntityRef::new(
                    PublicEntityType::PasswordCredentialRequest,
                    metadata.request_id.to_string(),
                ),
                audience: Audience::Recipient {
                    user_id: metadata.recipient_user_id.clone(),
                },
                stage: Stage::Stable,
                payload: Cow::Owned(PasswordPublicEvent::CredentialRequestAnswered(
                    metadata.into(),
                )),
            })),
        }
    }
}

impl EventAccess for PasswordVaultTopicEvent {
    type PublicPayload = Unexposed;

    fn access(
        &self,
    ) -> Result<
        macro_event_broker_core::access::Access<'_, Self::PublicPayload>,
        macro_event_broker_core::access::AccessError,
    > {
        use macro_event_broker_core::access::Access;

        // Id-only hints keyed by vault for the web app's live vault view;
        // live readers re-read the ids as themselves. The payload names no
        // audience (a vault's readers depend on per-item sharing).
        match self {
            Self::ItemsChanged(_) | Self::FoldersChanged(_) | Self::AgentAccessChanged(_) => {
                Ok(Access::Internal {
                    reason: "id-only hints for the web app's live vault view; no audience in the payload",
                })
            }
        }
    }
}

/// The public projection of [`PasswordTopicEvent`], delivered under the same
/// event names: the metadata without its routing recipient. Published under
/// the topic's schema names, which the public API already uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "schema", schema(as = PasswordTopicEvent))]
#[serde(tag = "event_type", content = "metadata")]
pub enum PasswordPublicEvent {
    /// An authorized human resolved, or revoked, an agent's access request.
    #[serde(rename = "passwords.access_request.resolved")]
    AccessRequestResolved(PublicAccessRequestResolved),
    /// An item the agent may use as a credential changed, or the agent's
    /// access to it ended.
    #[serde(rename = "passwords.credential.changed")]
    CredentialChanged(PublicCredentialChanged),
    /// An agent asked the people in a channel for a credential.
    #[serde(rename = "passwords.credential_request.created")]
    CredentialRequested(CredentialRequestedMetadata),
    /// A person answered an agent's credential request: read its state.
    #[serde(rename = "passwords.credential_request.answered")]
    CredentialRequestAnswered(PublicCredentialRequestAnswered),
}

/// Public body of `passwords.access_request.resolved`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "schema", schema(as = AccessRequestResolvedMetadata))]
pub struct PublicAccessRequestResolved {
    /// Team owning the item.
    pub team_id: Uuid,
    /// Requested item.
    pub item_id: Uuid,
    /// Resolved request.
    pub request_id: Uuid,
    /// Resolution.
    pub status: AccessRequestResolution,
}

impl From<&AccessRequestResolvedMetadata> for PublicAccessRequestResolved {
    fn from(metadata: &AccessRequestResolvedMetadata) -> Self {
        Self {
            team_id: metadata.team_id,
            item_id: metadata.item_id,
            request_id: metadata.request_id,
            status: metadata.status,
        }
    }
}

/// Public body of `passwords.credential.changed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "schema", schema(as = CredentialChangedMetadata))]
pub struct PublicCredentialChanged {
    /// Team owning the item.
    pub team_id: Uuid,
    /// Changed item.
    pub item_id: Uuid,
}

impl From<&CredentialChangedMetadata> for PublicCredentialChanged {
    fn from(metadata: &CredentialChangedMetadata) -> Self {
        Self {
            team_id: metadata.team_id,
            item_id: metadata.item_id,
        }
    }
}

/// Public body of `passwords.credential_request.answered`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "schema", schema(as = CredentialRequestAnsweredMetadata))]
pub struct PublicCredentialRequestAnswered {
    /// Team whose vault answered.
    pub team_id: Uuid,
    /// The answered request.
    pub request_id: Uuid,
    /// The outcome.
    pub status: CredentialRequestOutcome,
    /// The item picked, when one was.
    pub item_id: Option<Uuid>,
}

impl From<&CredentialRequestAnsweredMetadata> for PublicCredentialRequestAnswered {
    fn from(metadata: &CredentialRequestAnsweredMetadata) -> Self {
        Self {
            team_id: metadata.team_id,
            request_id: metadata.request_id,
            status: metadata.status,
            item_id: metadata.item_id,
        }
    }
}
