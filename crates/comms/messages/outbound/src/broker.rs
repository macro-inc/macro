//! Broker envelopes and publication for committed message facts.

use macro_event_broker_core::MacroEvent;
use messages_core::events::{
    MessageAttachmentCreatedMetadata, MessageAttachmentRemovedMetadata, MessageDeletedMetadata,
    MessageMentionedMetadata, MessagePatchedMetadata, MessagePostedMetadata,
    MessageReactionAddedMetadata, MessageReactionRemovedMetadata,
};
#[cfg(test)]
use uuid::Uuid;

#[cfg(test)]
mod test;

pub use messages_core::events::{MessageMacroEvent, MessageTopicEvent};

/// Publishes committed message facts to the common event stream.
#[derive(Clone)]
pub struct BrokerMessagePublisher<Broker> {
    broker: Broker,
}

impl<Broker> BrokerMessagePublisher<Broker> {
    /// Construct a broker sink for committed message facts.
    pub fn new(broker: Broker) -> Self {
        Self { broker }
    }
}

impl<Broker: macro_event_broker_core::MacroEventBroker> messages_core::ports::MessageEventPublisher
    for BrokerMessagePublisher<Broker>
{
    async fn publish(
        &self,
        event: messages_core::ports::MessageEvent,
    ) -> Result<(), rootcause::Report> {
        // Facts are published independently of notification delivery: a
        // notification failure cannot keep a committed change from consumers.
        let mut first_error = None;
        for fact in topic_events(&event) {
            if let Err(error) = self.broker.send_event(&fact) {
                tracing::error!(error=?error, key = fact.key(), "failed to publish message fact");
                first_error.get_or_insert_with(|| rootcause::report!(error).into());
            }
        }
        first_error.map_or(Ok(()), Err)
    }
}

/// The topic facts a committed change produces, in publication order.
pub fn topic_events(event: &messages_core::ports::MessageEvent) -> Vec<MessageMacroEvent> {
    use messages_core::{events::MessageEventAttachment, ports::MessageChange};
    let Ok(actor) = channel_sender::ChannelSender::try_from(event.actor.clone()) else {
        return Vec::new();
    };
    match &event.change {
        MessageChange::Posted {
            message,
            mentions,
            notification_policy,
        } => {
            let posted = MessagePostedMetadata {
                silent: *notification_policy
                    == messages_core::models::PostMessageNotificationPolicy::Silent,
                ..MessagePostedMetadata::from_message(message, mentions.clone())
            };
            let mut facts = vec![MessageMacroEvent::posted(posted.clone())];
            if !posted.attachments.is_empty() {
                facts.push(MessageMacroEvent::attachment_created(
                    MessageAttachmentCreatedMetadata {
                        parent: message.parent.clone(),
                        message_id: message.id,
                        thread_id: message.thread_id,
                        root_id: message.root_id(),
                        actor: message.sender_id.clone(),
                        triggered_by: message.triggered_by.clone(),
                        attachments: posted.attachments.clone(),
                    },
                ));
            }
            let mut seen = std::collections::HashSet::new();
            for mention in mentions {
                if !seen.insert((mention.entity_type.as_str(), mention.entity_id.as_str())) {
                    continue;
                }
                facts.push(MessageMacroEvent::mentioned(MessageMentionedMetadata {
                    parent: message.parent.clone(),
                    message_id: message.id,
                    thread_id: message.thread_id,
                    root_id: message.root_id(),
                    sender: message.sender_id.clone(),
                    triggered_by: message.triggered_by.clone(),
                    content: message.content.clone(),
                    mentioned: mention.clone(),
                    created_at: message.created_at,
                }));
            }
            facts
        }
        MessageChange::Edited {
            message,
            previous_attachments,
            ..
        } => {
            let mut facts = vec![MessageMacroEvent::patched(MessagePatchedMetadata {
                completed_reply: event.agent_trigger(),
                parent: message.parent.clone(),
                message_id: message.id,
                thread_id: message.thread_id,
                root_id: message.root_id(),
                actor: actor.clone(),
                content: message.content.clone(),
                edited_at: message.edited_at,
                updated_at: message.updated_at,
            })];
            let added: Vec<_> = message
                .attachments
                .iter()
                .filter(|attachment| !previous_attachments.iter().any(|p| p.id == attachment.id))
                .map(MessageEventAttachment::from)
                .collect();
            let removed: Vec<_> = previous_attachments
                .iter()
                .filter(|previous| !message.attachments.iter().any(|a| a.id == previous.id))
                .map(MessageEventAttachment::from)
                .collect();
            if !added.is_empty() {
                facts.push(MessageMacroEvent::attachment_created(
                    MessageAttachmentCreatedMetadata {
                        parent: message.parent.clone(),
                        message_id: message.id,
                        thread_id: message.thread_id,
                        root_id: message.root_id(),
                        triggered_by: (actor == message.sender_id)
                            .then(|| message.triggered_by.clone())
                            .flatten(),
                        actor: actor.clone(),
                        attachments: added,
                    },
                ));
            }
            if !removed.is_empty() {
                facts.push(MessageMacroEvent::attachment_removed(
                    MessageAttachmentRemovedMetadata {
                        parent: message.parent.clone(),
                        message_id: message.id,
                        thread_id: message.thread_id,
                        root_id: message.root_id(),
                        actor,
                        attachments: removed,
                    },
                ));
            }
            facts
        }
        MessageChange::MessageDeleted { message } => {
            vec![MessageMacroEvent::deleted(MessageDeletedMetadata {
                parent: message.parent.clone(),
                message_id: message.id,
                thread_id: message.thread_id,
                root_id: message.root_id(),
                actor,
                deleted_at: message.deleted_at,
            })]
        }
        // The service publishes a reaction change only when the reaction's
        // membership changed, so an idempotent retry reaches no consumer.
        MessageChange::ReactionChanged {
            message,
            emoji,
            added,
        } => {
            let at = chrono::Utc::now();
            let fact = if *added {
                MessageMacroEvent::reaction_added(MessageReactionAddedMetadata {
                    parent: message.parent.clone(),
                    message_id: message.id,
                    thread_id: message.thread_id,
                    root_id: message.root_id(),
                    actor,
                    emoji: emoji.clone(),
                    added_at: at,
                })
            } else {
                MessageMacroEvent::reaction_removed(MessageReactionRemovedMetadata {
                    parent: message.parent.clone(),
                    message_id: message.id,
                    thread_id: message.thread_id,
                    root_id: message.root_id(),
                    actor,
                    emoji: emoji.clone(),
                    removed_at: at,
                })
            };
            vec![fact]
        }
        MessageChange::CallRootPosted { .. }
        | MessageChange::ThreadUpdated { .. }
        | MessageChange::Typing { .. } => Vec::new(),
    }
}
