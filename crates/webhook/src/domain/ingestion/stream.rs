//! Stream-candidate adapters over shared webhook event normalization.

use super::{
    LifecycleAudience, TriggerAudience, WebhookEventIngestionError, lifecycle_audience,
    normalized_agent_approval_event, normalized_agent_mail_event,
    normalized_agent_session_lifecycle_event, normalized_agent_trigger_event,
    normalized_call_notification_event, normalized_channel_event, normalized_document_event,
    normalized_message_event, normalized_password_event, normalized_user_event,
    normalized_webhook_event,
};
use crate::domain::{
    events::WebhookTopicEvent,
    stream::{StreamAudience, StreamCandidateEvent},
};
use agent_approval_events::AgentApprovalTopicEvent;
use agent_mail_events::AgentMailTopicEvent;
use agent_session::domain::events::AgentSessionLifecycleEvent;
use agent_trigger::domain::broker_events::AgentTriggerTopicEvent;
use call::domain::notification_events::CallNotificationEvent;
use channels::domain::broker_events::ChannelTopicEvent;
use documents::domain::events::DocumentTopicEvent;
use entity_access::domain::models::EntityType;
use macro_event_broker::Event;
use messages::outbound::broker::MessageTopicEvent;
use password_events::PasswordTopicEvent;
use user_events::UserTopicEvent;

pub(crate) fn document_stream_candidate(
    event: &Event<DocumentTopicEvent>,
) -> Result<Option<StreamCandidateEvent>, WebhookEventIngestionError> {
    Ok(
        normalized_document_event(event)?.map(|normalized| StreamCandidateEvent {
            audience: StreamAudience::Entity {
                entity_id: normalized.entity_id.clone(),
                entity_type: EntityType::Document,
            },
            event: normalized,
            trace_context: None,
        }),
    )
}

pub(crate) fn channel_stream_candidate(
    event: &Event<ChannelTopicEvent>,
) -> Result<StreamCandidateEvent, WebhookEventIngestionError> {
    let normalized = normalized_channel_event(event)?;
    Ok(StreamCandidateEvent {
        audience: StreamAudience::Entity {
            entity_id: normalized.entity_id.clone(),
            entity_type: EntityType::Channel,
        },
        event: normalized,
        trace_context: None,
    })
}

pub(crate) fn call_stream_candidate(
    event: &Event<CallNotificationEvent>,
) -> Result<StreamCandidateEvent, WebhookEventIngestionError> {
    let (normalized, recipient) = normalized_call_notification_event(event)?;
    let audience = match recipient {
        Some(user_id) => StreamAudience::User { user_id },
        None => StreamAudience::Entity {
            entity_id: normalized.entity_id.clone(),
            entity_type: EntityType::Call,
        },
    };
    Ok(StreamCandidateEvent {
        event: normalized,
        audience,
        trace_context: None,
    })
}

pub(crate) fn message_stream_candidate(
    event: &Event<MessageTopicEvent>,
) -> Result<StreamCandidateEvent, WebhookEventIngestionError> {
    let (normalized, entity_type) = normalized_message_event(event)?;
    Ok(StreamCandidateEvent {
        audience: StreamAudience::Entity {
            entity_id: normalized.entity_id.clone(),
            entity_type,
        },
        event: normalized,
        trace_context: None,
    })
}

/// A vault fact streams only to the account it is addressed to.
pub(crate) fn password_stream_candidate(
    event: &Event<PasswordTopicEvent>,
) -> Result<StreamCandidateEvent, WebhookEventIngestionError> {
    let (normalized, recipient) = normalized_password_event(event)?;
    Ok(StreamCandidateEvent {
        audience: StreamAudience::User {
            user_id: recipient.as_ref().to_string(),
        },
        event: normalized,
        trace_context: None,
    })
}

/// An approval request fact streams only to the asking agent.
pub(crate) fn agent_approval_stream_candidate(
    event: &Event<AgentApprovalTopicEvent>,
) -> Result<StreamCandidateEvent, WebhookEventIngestionError> {
    let (normalized, recipient) = normalized_agent_approval_event(event)?;
    Ok(StreamCandidateEvent {
        audience: StreamAudience::User {
            user_id: recipient.as_ref().to_string(),
        },
        event: normalized,
        trace_context: None,
    })
}

/// An agent mailbox fact streams only to the agent it is addressed to; a
/// `mail.changed` hint streams to no one.
pub(crate) fn agent_mail_stream_candidate(
    event: &Event<AgentMailTopicEvent>,
) -> Result<Option<StreamCandidateEvent>, WebhookEventIngestionError> {
    let Some((normalized, recipient)) = normalized_agent_mail_event(event)? else {
        return Ok(None);
    };
    Ok(Some(StreamCandidateEvent {
        audience: StreamAudience::User {
            user_id: recipient.as_ref().to_string(),
        },
        event: normalized,
        trace_context: None,
    }))
}

/// `team_workspace_ids` are the user's team workspaces (resolved once per
/// event by the consumer); the user and their contacts are matched per
/// subscriber through [`StreamAudience::ContactsOf`].
pub(crate) fn user_stream_candidate(
    event: &Event<UserTopicEvent>,
    team_workspace_ids: Vec<String>,
) -> Result<StreamCandidateEvent, WebhookEventIngestionError> {
    let (normalized, user_id) = normalized_user_event(event)?;
    let mut audiences = vec![StreamAudience::ContactsOf {
        user_id: user_id.to_string(),
    }];
    audiences.extend(
        team_workspace_ids
            .into_iter()
            .map(|workspace_id| StreamAudience::Workspace { workspace_id }),
    );
    Ok(StreamCandidateEvent {
        audience: StreamAudience::Any(audiences),
        event: normalized,
        trace_context: None,
    })
}

pub(crate) fn webhook_stream_candidate(
    event: &Event<WebhookTopicEvent>,
) -> Result<StreamCandidateEvent, WebhookEventIngestionError> {
    let (normalized, workspace_id) = normalized_webhook_event(event)?;
    Ok(StreamCandidateEvent {
        audience: StreamAudience::Workspace { workspace_id },
        event: normalized,
        trace_context: None,
    })
}

pub(crate) fn agent_trigger_stream_candidate(
    event: &Event<AgentTriggerTopicEvent>,
) -> Result<StreamCandidateEvent, WebhookEventIngestionError> {
    let (normalized, audience) = normalized_agent_trigger_event(event)?;
    let audience = match audience {
        TriggerAudience::Entity {
            entity_id,
            entity_type,
        } => StreamAudience::Entity {
            entity_id,
            entity_type,
        },
        // Named people get it on their own streams, team-scoped ones too: a
        // runtime shared with a team streams team-scoped, and a requester's
        // composer request is still theirs alone.
        TriggerAudience::People(people) => StreamAudience::Any(
            people
                .into_iter()
                .map(|person| person.to_string())
                // A requested session also reaches its runtime's own stream,
                // which authenticates as the harness owner rather than as
                // whichever teammate asked. Only the live stream: persisted
                // webhooks keep the requester alone.
                .chain(requested_runtime_user(&event.event))
                .map(|user_id| StreamAudience::Person { user_id })
                .collect(),
        ),
    };
    Ok(StreamCandidateEvent {
        audience,
        event: normalized,
        trace_context: None,
    })
}

/// The user a requested session's runtime streams as, when the producer
/// named one.
fn requested_runtime_user(event: &AgentTriggerTopicEvent) -> Option<String> {
    match event {
        AgentTriggerTopicEvent::New(new) => new
            .requested()
            .and_then(|requested| requested.runtime_user.clone()),
        _ => None,
    }
}

pub(crate) fn agent_session_lifecycle_stream_candidate(
    event: &Event<AgentSessionLifecycleEvent>,
) -> Result<StreamCandidateEvent, WebhookEventIngestionError> {
    let normalized = normalized_agent_session_lifecycle_event(event)?;
    let audience = match lifecycle_audience(&event.event) {
        LifecycleAudience::Session => StreamAudience::Entity {
            entity_id: normalized.entity_id.clone(),
            entity_type: EntityType::AgentSession,
        },
        // The session's grants are gone with it. The owner keeps ownership, so
        // they must still receive the departure even after losing access to the
        // parent; the channel or document it came from also still knows its
        // audience. Deliver to the union of the two.
        LifecycleAudience::Departed {
            owner,
            origin_parent: Some(parent),
        } => StreamAudience::Any(vec![
            StreamAudience::Workspace {
                workspace_id: owner.to_string(),
            },
            StreamAudience::Entity {
                entity_id: parent.entity_id(),
                entity_type: parent.access_entity_type(),
            },
        ]),
        LifecycleAudience::Departed {
            owner,
            origin_parent: None,
        } => StreamAudience::Workspace {
            workspace_id: owner.to_string(),
        },
    };
    Ok(StreamCandidateEvent {
        audience,
        event: normalized,
        trace_context: None,
    })
}
