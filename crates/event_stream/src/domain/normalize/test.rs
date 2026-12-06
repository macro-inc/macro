use super::*;
use event_access::{Audience, EntityType, Stage};
use messages::domain::events::{MessageReactionAddedMetadata, MessageTopicEvent};
use messages::domain::models::MessageParent;
use uuid::Uuid;

/// A reaction streams to whoever can see the message's parent, as an edit
/// does, with the emoji and message in its body (main's stream contract).
#[test]
fn a_reaction_streams_to_the_audience_of_the_message_parent() {
    let channel_id = Uuid::from_u128(4);
    let message_id = Uuid::from_u128(5);
    let event = Event::new(MessageTopicEvent::ReactionAdded(
        MessageReactionAddedMetadata {
            parent: MessageParent::Channel(channel_id),
            message_id,
            thread_id: None,
            root_id: message_id,
            actor: "macro|member@example.com"
                .to_string()
                .try_into()
                .expect("a user sender"),
            emoji: "1️⃣".to_string(),
            added_at: "2026-01-02T03:04:05Z".parse().expect("a timestamp"),
        },
    ));

    let normalized = normalize(&event)
        .expect("normalizes")
        .expect("the reaction is public");

    assert_eq!(
        normalized.audience,
        Audience::Entity {
            entity_type: EntityType::Channel,
            entity_id: channel_id.to_string(),
        }
    );
    assert_eq!(normalized.stage, Stage::Stable);
    assert_eq!(normalized.event.event_name, "message.reaction_added");
    assert_eq!(normalized.event.entity_type, "channel");
    assert_eq!(normalized.event.broker_envelope["metadata"]["emoji"], "1️⃣");
    assert_eq!(
        normalized.event.broker_envelope["metadata"]["message_id"],
        message_id.to_string()
    );
}
