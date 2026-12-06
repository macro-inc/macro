//! What counts as activity in the channels domain.
//!
//! Channels own their exclusive action vocabulary and its projection into
//! the durable [`Action`] — the activity crate never learns channel
//! semantics.

#[cfg(test)]
mod test;

use ::activity::{
    AccessRequest, Action, Activity, ActivitySource, Actor, AgentApprovalDanger,
    AgentCredentialNeed, AgentRequest, AgentRequestKind, AgentRequestScreenshot, CommonAction,
    DomainActivity, EntityType, Ingest, ParticipantChange, event_time,
};
use agent_approval_events::AgentApprovalTopicEvent;
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::broker_events::ChannelTopicEvent;
use messages::domain::models::MessageParent;
use messages::outbound::broker::MessageTopicEvent;
use password_events::{CredentialNeed, PasswordTopicEvent};

/// Channel-exclusive actions. Common lifecycle actions go through
/// [`Activity::common`] and need no representation here.
#[derive(Debug, Clone, PartialEq)]
pub enum ChannelAction {
    /// A message was posted in the channel.
    Messaged,
    /// A channel's display name changed.
    Renamed(::activity::domain::models::NameChange),
    /// A channel's profile picture changed.
    PictureChanged,
    /// A principal was added to the channel.
    ParticipantAdded {
        /// The added principal.
        participant: Actor<'static>,
    },
    /// A principal was removed from the channel.
    ParticipantRemoved {
        /// The removed principal.
        participant: Actor<'static>,
    },
    /// Someone outside the channel asked to join it.
    AccessRequested {
        /// The attempt, whose current outcome the channel domain serves.
        request_id: Uuid,
        /// The requester's profile name when they asked, if they had one.
        requester_name: Option<String>,
    },
    /// An agent asked the people in the channel for something; the owning
    /// domain serves the request's current state.
    AgentRequested(AgentRequest),
}

/// A channel-exclusive activity: the channel it happened in, paired with an
/// action only channels support.
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelActivity {
    /// The channel acted on.
    pub channel_id: String,
    /// What happened to it.
    pub action: ChannelAction,
}

impl DomainActivity for ChannelActivity {
    const ENTITY_TYPE: EntityType = EntityType::Channel;

    fn entity_id(&self) -> &str {
        &self.channel_id
    }

    fn into_action(self) -> Action {
        match self.action {
            ChannelAction::Messaged => Action::Messaged,
            ChannelAction::Renamed(change) => Action::Renamed(change),
            ChannelAction::PictureChanged => Action::PictureChanged,
            ChannelAction::ParticipantAdded { participant } => {
                Action::ParticipantAdded(ParticipantChange { participant })
            }
            ChannelAction::ParticipantRemoved { participant } => {
                Action::ParticipantRemoved(ParticipantChange { participant })
            }
            ChannelAction::AccessRequested {
                request_id,
                requester_name,
            } => Action::AccessRequested(AccessRequest {
                request_id,
                requester_name,
            }),
            ChannelAction::AgentRequested(request) => Action::AgentRequested(request),
        }
    }
}

fn exclusive(
    event_id: Uuid,
    ordinal: u32,
    actor: Actor<'static>,
    on_behalf_of: Option<MacroUserIdStr<'static>>,
    channel_id: Uuid,
    action: ChannelAction,
    occurred_at: DateTime<Utc>,
) -> Activity {
    Activity::from_domain(
        event_id,
        ordinal,
        actor,
        on_behalf_of,
        ChannelActivity {
            channel_id: channel_id.to_string(),
            action,
        },
        occurred_at,
    )
}

/// One activity per (un)added participant; ordinals keep replay ids stable.
fn participant_activities(
    event_id: Uuid,
    actor: Actor<'static>,
    users: &[MacroUserIdStr<'static>],
    channel_id: Uuid,
    occurred_at: DateTime<Utc>,
    make_action: impl Fn(Actor<'static>) -> ChannelAction,
) -> Ingest {
    Ingest::Insert(
        users
            .iter()
            .enumerate()
            .map(|(ordinal, user)| {
                exclusive(
                    event_id,
                    u32::try_from(ordinal).unwrap_or(u32::MAX),
                    actor.clone(),
                    None,
                    channel_id,
                    make_action(Actor::new_from_user(user.clone())),
                    occurred_at,
                )
            })
            .collect(),
    )
}

/// Maps one `macro.passwords` fact to channel activity: an agent's credential
/// request becomes a request row in the channel it asked in, by the agent.
/// Every other vault fact is addressed to one account and is not activity.
pub fn ingest_password_event(event_id: Uuid, event: &PasswordTopicEvent) -> Ingest {
    match event {
        PasswordTopicEvent::CredentialRequested(m) => {
            let need = match m.need {
                CredentialNeed::Login => AgentCredentialNeed::Login,
                CredentialNeed::Card => AgentCredentialNeed::Card,
                CredentialNeed::Code => AgentCredentialNeed::Code,
                CredentialNeed::ApiKey => AgentCredentialNeed::ApiKey,
            };
            Ingest::Insert(vec![exclusive(
                event_id,
                0,
                Actor::new_from_user(m.agent_user_id.clone()),
                None,
                m.channel_id,
                ChannelAction::AgentRequested(AgentRequest {
                    request_id: m.request_id,
                    agent_user_id: m.agent_user_id.clone(),
                    kind: AgentRequestKind::Credential {
                        need,
                        host: m.host.clone(),
                    },
                    purpose: m.purpose.clone(),
                    expires_at: m.expires_at,
                    addressed_to: m.addressed_to.clone(),
                }),
                event_time(event_id),
            )])
        }
        PasswordTopicEvent::AccessRequestResolved(_)
        | PasswordTopicEvent::CredentialChanged(_)
        | PasswordTopicEvent::CredentialRequestAnswered(_) => Ingest::Ignore,
    }
}

/// Maps one `macro.agent_approvals` fact to channel activity: an agent's
/// approval request becomes a request row in the channel it asked in, by the
/// agent. An answer is addressed to the agent alone and is not activity; the
/// card reads the request's state from the approvals service.
pub fn ingest_agent_approval_event(event_id: Uuid, event: &AgentApprovalTopicEvent) -> Ingest {
    match event {
        AgentApprovalTopicEvent::Requested(m) => {
            let danger = match m.danger {
                agent_approval_events::AgentApprovalDanger::Payment => AgentApprovalDanger::Payment,
                agent_approval_events::AgentApprovalDanger::SendMoney => {
                    AgentApprovalDanger::SendMoney
                }
                agent_approval_events::AgentApprovalDanger::DeleteData => {
                    AgentApprovalDanger::DeleteData
                }
                agent_approval_events::AgentApprovalDanger::IrreversibleSubmit => {
                    AgentApprovalDanger::IrreversibleSubmit
                }
                agent_approval_events::AgentApprovalDanger::ShareSecret => {
                    AgentApprovalDanger::ShareSecret
                }
                agent_approval_events::AgentApprovalDanger::PostPublicly => {
                    AgentApprovalDanger::PostPublicly
                }
                agent_approval_events::AgentApprovalDanger::AcceptTerms => {
                    AgentApprovalDanger::AcceptTerms
                }
                agent_approval_events::AgentApprovalDanger::ContactOutsider => {
                    AgentApprovalDanger::ContactOutsider
                }
            };
            let screenshot = m
                .screenshot
                .as_ref()
                .map(|screenshot| AgentRequestScreenshot {
                    file_id: screenshot.file_id.clone(),
                    width: screenshot.width,
                    height: screenshot.height,
                });
            Ingest::Insert(vec![exclusive(
                event_id,
                0,
                Actor::new_from_user(m.agent_user_id.clone()),
                None,
                m.channel_id,
                ChannelAction::AgentRequested(AgentRequest {
                    request_id: m.request_id,
                    agent_user_id: m.agent_user_id.clone(),
                    kind: AgentRequestKind::Approval { danger, screenshot },
                    purpose: m.purpose.clone(),
                    expires_at: m.expires_at,
                    addressed_to: m.addressed_to.clone(),
                }),
                event_time(event_id),
            )])
        }
        AgentApprovalTopicEvent::Answered(_) => Ingest::Ignore,
    }
}

/// Maps one `macro.messages` fact to channel activity.
///
/// Message facts carry their parent; only channel parents are channel
/// activity. Document discussions record no activity, as their comments never
/// did. Exhaustive on purpose: a new fact fails compilation here until someone
/// classifies it or explicitly drops it.
pub fn ingest_message_event(event_id: Uuid, event: &MessageTopicEvent) -> Ingest {
    let now = || event_time(event_id);
    let common = |actor: Actor<'static>, channel_id: Uuid, at: DateTime<Utc>| {
        Ingest::Insert(vec![Activity::common(
            event_id,
            0,
            actor,
            None,
            EntityType::Channel,
            channel_id.to_string(),
            CommonAction::Edited,
            at,
        )])
    };
    let channel = |parent: &MessageParent| match parent {
        MessageParent::Channel(channel_id) => Some(*channel_id),
        _ => None,
    };
    match event {
        MessageTopicEvent::Posted(m) => {
            let Some(channel_id) = channel(&m.parent) else {
                return Ingest::Ignore;
            };
            // For agent (bot) messages, `triggered_by` is the user whose
            // authority the message was sent under — the activity's subject.
            // A person's message with `triggered_by` came from their account
            // manager, and remains that person's activity.
            let bot_trigger = m.sender.as_bot().and(m.triggered_by.as_deref());
            let on_behalf_of = bot_trigger.and_then(|id: &str| {
                MacroUserIdStr::try_from(id.to_string())
                    .inspect_err(|e| {
                        // Fall back to the sender as subject, but loudly: the
                        // triggering user's activity is being misattributed.
                        tracing::warn!(error=?e, triggered_by=id, "unparseable triggered_by");
                    })
                    .ok()
            });
            Ingest::Insert(vec![exclusive(
                event_id,
                0,
                m.sender.clone(),
                on_behalf_of,
                channel_id,
                ChannelAction::Messaged,
                m.created_at,
            )])
        }
        MessageTopicEvent::Patched(m) => match channel(&m.parent) {
            Some(channel_id) => common(m.actor.clone(), channel_id, m.updated_at),
            None => Ingest::Ignore,
        },
        // Deleting a message mutates the channel's content.
        MessageTopicEvent::Deleted(m) => match channel(&m.parent) {
            Some(channel_id) => common(
                m.actor.clone(),
                channel_id,
                m.deleted_at.unwrap_or_else(now),
            ),
            None => Ingest::Ignore,
        },
        MessageTopicEvent::AttachmentCreated(m) => match channel(&m.parent) {
            Some(channel_id) => common(m.actor.clone(), channel_id, now()),
            None => Ingest::Ignore,
        },
        MessageTopicEvent::AttachmentRemoved(m) => match channel(&m.parent) {
            Some(channel_id) => common(m.actor.clone(), channel_id, now()),
            None => Ingest::Ignore,
        },
        // Derivative of the posted fact (the full mention list travels there).
        MessageTopicEvent::Mentioned(_) => Ingest::Ignore,
        // A reaction leaves the channel's content unchanged.
        MessageTopicEvent::ReactionAdded(_) | MessageTopicEvent::ReactionRemoved(_) => {
            Ingest::Ignore
        }
    }
}

impl ActivitySource for ChannelTopicEvent {
    /// Maps one `macro.channels` event to its ingest outcome.
    ///
    /// Exhaustive on purpose: a new event variant fails compilation here
    /// until someone classifies it or explicitly drops it.
    fn ingest(&self, event_id: Uuid) -> Ingest {
        let now = || event_time(event_id);
        let common =
            |actor: Actor<'static>, action: CommonAction, channel_id: Uuid, at: DateTime<Utc>| {
                Ingest::Insert(vec![Activity::common(
                    event_id,
                    0,
                    actor,
                    None,
                    EntityType::Channel,
                    channel_id.to_string(),
                    action,
                    at,
                )])
            };

        match self {
            ChannelTopicEvent::Created(m) => Ingest::Insert(vec![Activity::common(
                event_id,
                0,
                m.actor.clone(),
                m.on_behalf_of.clone(),
                EntityType::Channel,
                m.channel_id.to_string(),
                CommonAction::Created,
                now(),
            )]),
            ChannelTopicEvent::Updated(m) if m.previous_name == m.channel_name => Ingest::Ignore,
            ChannelTopicEvent::Updated(m) => Ingest::Insert(vec![exclusive(
                event_id,
                0,
                Actor::new_from_user(m.actor.clone()),
                None,
                m.channel_id,
                ChannelAction::Renamed(::activity::domain::models::NameChange {
                    from: m.previous_name.clone(),
                    to: m.channel_name.clone(),
                }),
                now(),
            )]),
            ChannelTopicEvent::PictureChanged(m) => Ingest::Insert(vec![exclusive(
                event_id,
                0,
                Actor::new_from_user(m.actor.clone()),
                None,
                m.channel_id,
                ChannelAction::PictureChanged,
                now(),
            )]),
            ChannelTopicEvent::Deleted(m) => {
                common(m.actor.clone(), CommonAction::Deleted, m.channel_id, now())
            }
            ChannelTopicEvent::ParticipantAdded(m) => participant_activities(
                event_id,
                m.added_by.clone(),
                &m.added_user_ids,
                m.channel_id,
                now(),
                |participant| ChannelAction::ParticipantAdded { participant },
            ),
            ChannelTopicEvent::ParticipantRemoved(m) => participant_activities(
                event_id,
                Actor::new_from_user(m.removed_by.clone()),
                &m.removed_user_ids,
                m.channel_id,
                now(),
                |participant| ChannelAction::ParticipantRemoved { participant },
            ),
            ChannelTopicEvent::AccessRequested(m) => Ingest::Insert(vec![exclusive(
                event_id,
                0,
                Actor::new_from_user(m.requester_id.clone()),
                None,
                m.channel_id,
                ChannelAction::AccessRequested {
                    request_id: m.request_id,
                    requester_name: m.requester_name.clone(),
                },
                now(),
            )]),
        }
    }
}
