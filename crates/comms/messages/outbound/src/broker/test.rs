use super::*;
use chrono::Utc;
use messages_core::{
    models::{Message, MessageAttachment, MessageParent, SimpleMention},
    ports::{MessageChange, MessageEvent, MessageEventPublisher},
};
use std::sync::{Arc, Mutex};
use {macro_event_broker_core::EventBrokerError, macro_event_broker_core::MacroEventBroker};

#[derive(Clone, Default)]
struct RecordingBroker {
    published: Arc<Mutex<Vec<(String, String, serde_json::Value)>>>,
}

impl MacroEventBroker for RecordingBroker {
    fn send_event<E: MacroEvent + ?Sized>(
        &self,
        event: &E,
    ) -> Result<tokio::task::JoinHandle<Result<(), EventBrokerError>>, EventBrokerError> {
        self.published.lock().unwrap().push((
            event.topic().to_owned(),
            event.key().to_owned(),
            serde_json::to_value(event.event())?,
        ));
        Ok(tokio::spawn(async { Ok(()) }))
    }
}

const ROOT: Uuid = Uuid::from_u128(1);
const REPLY: Uuid = Uuid::from_u128(2);
const SENDER: &str = "macro|author@example.com";

fn attachment(id: u128) -> MessageAttachment {
    MessageAttachment {
        id: Uuid::from_u128(id),
        entity_type: "document".into(),
        entity_id: Uuid::from_u128(id + 100).to_string(),
        width: None,
        height: None,
        created_at: Utc::now(),
    }
}

fn reply(parent: MessageParent, attachments: Vec<MessageAttachment>) -> Message {
    Message {
        kind: messages_core::models::MessageKind::Message,
        id: REPLY,
        parent,
        thread_id: Some(ROOT),
        import_order: None,
        sender_id: SENDER.to_owned().try_into().unwrap(),
        guest_name: None,
        imported_author: None,
        bot_profile: None,
        mentions: vec![],
        triggered_via: None,
        triggered_by: None,
        content: "hello @someone".into(),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        edited_at: None,
        deleted_at: None,
        attachments,
        reactions: vec![],
    }
}

fn event(parent: MessageParent, change: MessageChange) -> MessageEvent {
    MessageEvent {
        seq: None,
        parent,
        actor: SENDER.into(),
        nonce: None,
        change,
    }
}

fn mention(kind: &str, id: &str) -> SimpleMention {
    SimpleMention {
        entity_type: kind.into(),
        entity_id: id.into(),
    }
}

async fn publish(
    parent: MessageParent,
    change: MessageChange,
) -> Vec<(String, String, serde_json::Value)> {
    let broker = RecordingBroker::default();
    BrokerMessagePublisher::new(broker.clone())
        .publish(event(parent, change))
        .await
        .unwrap();
    broker.published.lock().unwrap().clone()
}

fn event_types(published: &[(String, String, serde_json::Value)]) -> Vec<String> {
    published
        .iter()
        .map(|(_, _, payload)| payload["event_type"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn a_post_publishes_posted_attachment_and_one_mention_per_entity_for_both_parents() {
    for parent in [
        MessageParent::Channel(Uuid::from_u128(20)),
        MessageParent::parse("document", "legacy-doc").unwrap(),
    ] {
        let published = publish(
            parent.clone(),
            MessageChange::Posted {
                notification_policy: Default::default(),
                message: reply(parent.clone(), vec![attachment(5)]),
                mentions: vec![
                    mention("user", "macro|a@example.com"),
                    mention("document", "doc"),
                    mention("user", "macro|a@example.com"),
                ],
            },
        )
        .await;
        assert_eq!(
            event_types(&published),
            [
                "message.posted",
                "message.attachment_created",
                "message.mentioned",
                "message.mentioned",
            ]
        );
        assert!(
            published
                .iter()
                .all(|(topic, key, _)| { *topic == "macro.messages" && *key == ROOT.to_string() })
        );
        let posted = &published[0].2["metadata"];
        assert_eq!(posted["parent"], serde_json::to_value(&parent).unwrap());
        assert_eq!(posted["message_id"], REPLY.to_string());
        assert_eq!(posted["thread_id"], ROOT.to_string());
        assert_eq!(posted["root_id"], ROOT.to_string());
        assert_eq!(posted["sender"], SENDER);
        assert_eq!(posted["mentions"].as_array().unwrap().len(), 3);
        assert_eq!(
            posted["attachments"][0]["attachment_id"],
            Uuid::from_u128(5).to_string()
        );
        assert_eq!(
            published[2].2["metadata"]["mentioned"]["entity_id"],
            "macro|a@example.com"
        );
        assert_eq!(
            published[3].2["metadata"]["mentioned"]["entity_type"],
            "document"
        );
        let round_trip: MessageTopicEvent = serde_json::from_value(published[0].2.clone()).unwrap();
        assert!(matches!(round_trip, MessageTopicEvent::Posted(_)));
    }
}

#[tokio::test]
async fn each_mention_fact_carries_who_invoked_the_bot_post() {
    // Routines refuse a bot's mention of its own invoker, so the mention fact
    // must say who that is.
    let parent = MessageParent::Channel(Uuid::from_u128(20));
    for invoker in [None, Some("macro|invoker@example.com")] {
        let mut message = reply(parent.clone(), vec![]);
        message.triggered_by = invoker.map(str::to_owned);
        let published = publish(
            parent.clone(),
            MessageChange::Posted {
                notification_policy: Default::default(),
                message,
                mentions: vec![mention("user", "macro|a@example.com")],
            },
        )
        .await;
        let mentioned = &published.last().unwrap().2;
        assert_eq!(mentioned["event_type"], "message.mentioned");
        match invoker {
            Some(id) => assert_eq!(mentioned["metadata"]["triggered_by"], id),
            None => assert!(mentioned["metadata"].get("triggered_by").is_none()),
        }
        let round_trip: MessageTopicEvent = serde_json::from_value(mentioned.clone()).unwrap();
        let MessageTopicEvent::Mentioned(fact) = round_trip else {
            panic!("expected a mention fact");
        };
        assert_eq!(fact.triggered_by.as_deref(), invoker);
    }
}

#[tokio::test]
async fn a_post_says_whether_it_was_silent_and_who_invoked_its_attachments() {
    // Routines wait for an agent's finished reply rather than its silent
    // placeholder, and keep an agent's attachments from its invoker's routines.
    let parent = MessageParent::Channel(Uuid::from_u128(20));
    for policy in [
        messages_core::models::PostMessageNotificationPolicy::Default,
        messages_core::models::PostMessageNotificationPolicy::Silent,
    ] {
        let mut message = reply(parent.clone(), vec![attachment(3)]);
        message.triggered_by = Some("macro|invoker@example.com".to_owned());
        let published = publish(
            parent.clone(),
            MessageChange::Posted {
                notification_policy: policy,
                message,
                mentions: vec![],
            },
        )
        .await;
        let silent = policy == messages_core::models::PostMessageNotificationPolicy::Silent;
        let posted: MessageTopicEvent = serde_json::from_value(published[0].2.clone()).unwrap();
        let MessageTopicEvent::Posted(posted) = posted else {
            panic!("expected a posted fact");
        };
        assert_eq!(posted.silent, silent);
        assert_eq!(published[0].2["metadata"].get("silent").is_some(), silent);
        let created: MessageTopicEvent = serde_json::from_value(published[1].2.clone()).unwrap();
        let MessageTopicEvent::AttachmentCreated(created) = created else {
            panic!("expected an attachment fact");
        };
        assert_eq!(
            created.triggered_by.as_deref(),
            Some("macro|invoker@example.com")
        );
    }
}

#[tokio::test]
async fn an_edit_publishes_patched_and_attachment_deltas() {
    let parent = MessageParent::parse("document", "legacy-doc").unwrap();
    let mut edited = reply(parent.clone(), vec![attachment(5), attachment(6)]);
    edited.edited_at = Some(Utc::now());
    let published = publish(
        parent,
        MessageChange::Edited {
            notification_policy: Default::default(),
            message: edited,
            mentions: vec![mention("user", "macro|a@example.com")],
            previous_attachments: vec![attachment(6), attachment(7)],
        },
    )
    .await;
    assert_eq!(
        event_types(&published),
        [
            "message.patched",
            "message.attachment_created",
            "message.attachment_removed",
        ]
    );
    assert!(published[0].2["metadata"]["edited_at"].is_string());
    assert_eq!(published[0].2["metadata"]["actor"], SENDER);
    assert_eq!(
        published[1].2["metadata"]["attachments"][0]["attachment_id"],
        Uuid::from_u128(5).to_string()
    );
    assert_eq!(
        published[2].2["metadata"]["attachments"][0]["attachment_id"],
        Uuid::from_u128(7).to_string()
    );
}

#[tokio::test]
async fn deletions_publish_and_typing_and_thread_state_stay_off_the_topic() {
    let parent = MessageParent::Channel(Uuid::from_u128(20));
    let mut deleted = reply(parent.clone(), vec![]);
    deleted.deleted_at = Some(Utc::now());
    let published = publish(
        parent.clone(),
        MessageChange::MessageDeleted { message: deleted },
    )
    .await;
    assert_eq!(event_types(&published), ["message.deleted"]);
    assert_eq!(published[0].2["metadata"]["root_id"], ROOT.to_string());
    for change in [
        MessageChange::Typing {
            thread_id: Some(ROOT),
            active: true,
            agent: None,
        },
        MessageChange::ThreadUpdated {
            state: messages_core::models::ThreadState {
                root_id: ROOT,
                user_id: SENDER.into(),
                resolved: true,
                anchor: None,
                created_at: Utc::now(),
                updated_at: Utc::now(),
                deleted_at: None,
            },
        },
    ] {
        assert!(publish(parent.clone(), change).await.is_empty());
    }
}

#[tokio::test]
async fn reactions_publish_added_and_removed_facts_keyed_by_root_for_every_parent() {
    for parent in [
        MessageParent::Channel(Uuid::from_u128(20)),
        MessageParent::parse("document", "legacy-doc").unwrap(),
    ] {
        for (added, event_type, at) in [
            (true, "message.reaction_added", "added_at"),
            (false, "message.reaction_removed", "removed_at"),
        ] {
            let published = publish(
                parent.clone(),
                MessageChange::ReactionChanged {
                    message: reply(parent.clone(), vec![]),
                    emoji: "1️⃣".to_string(),
                    added,
                },
            )
            .await;
            assert_eq!(event_types(&published), [event_type]);
            let (topic, key, payload) = &published[0];
            assert_eq!(topic, "macro.messages");
            assert_eq!(*key, ROOT.to_string());
            let metadata = &payload["metadata"];
            assert_eq!(metadata["parent"], serde_json::to_value(&parent).unwrap());
            assert_eq!(metadata["message_id"], REPLY.to_string());
            assert_eq!(metadata["thread_id"], ROOT.to_string());
            assert_eq!(metadata["root_id"], ROOT.to_string());
            assert_eq!(metadata["actor"], SENDER);
            assert_eq!(metadata["emoji"], "1️⃣");
            assert!(metadata[at].is_string());
            let round_trip: MessageTopicEvent = serde_json::from_value(payload.clone()).unwrap();
            assert_eq!(
                matches!(round_trip, MessageTopicEvent::ReactionAdded(_)),
                added
            );
        }
    }
}

#[test]
fn only_finalized_bot_replies_reach_agent_triggers_with_or_without_a_mention() {
    use messages_core::models::PatchMessageNotificationPolicy::{Default, NotifyAsPostedMessage};
    // A bot's streaming updates are `Default` edits; so is a person's ordinary edit.
    for (bot, policy, has_mention, expected) in [
        (true, NotifyAsPostedMessage, true, true),
        (true, NotifyAsPostedMessage, false, true),
        (true, Default, true, false),
        (true, Default, false, false),
        (false, Default, false, false),
        (false, NotifyAsPostedMessage, true, false),
    ] {
        let parent = MessageParent::Channel(Uuid::from_u128(20));
        let mut message = reply(parent.clone(), vec![]);
        if bot {
            message.sender_id =
                channel_sender::ChannelSender::new_from_bot(bot_id::MACRO_NEW_BOT_ID);
            message.triggered_by = Some(SENDER.into());
        }
        let mentions = if has_mention {
            vec![mention(
                "bot",
                bot_id::CURSOR_BOT_ID.into_storage_id().as_ref(),
            )]
        } else {
            vec![]
        };
        let expected_post = MessagePostedMetadata::from_message(&message, mentions.clone());
        let mut event = event(
            parent,
            MessageChange::Edited {
                message,
                mentions,
                notification_policy: policy,
                previous_attachments: vec![],
            },
        );
        event.actor = expected_post.sender.as_ref().to_owned();
        let facts = topic_events(&event);
        assert_eq!(
            facts.len(),
            1,
            "completion is still a patch, not a second post"
        );
        let MessageTopicEvent::Patched(patched) = &facts[0].event().event else {
            panic!("expected a patch");
        };
        assert_eq!(patched.completed_reply, expected.then_some(expected_post));
    }
}
