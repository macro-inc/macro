use super::*;
use crate::domain::models::MessageParent;
use channel_sender::ChannelSender;
use chrono::Utc;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

fn posted(sender: ChannelSender<'static>, content: &str) -> MessagePostedMetadata {
    MessagePostedMetadata {
        parent: MessageParent::Channel(Uuid::from_u128(1)),
        message_id: Uuid::from_u128(2),
        thread_id: None,
        root_id: Uuid::from_u128(2),
        sender,
        triggered_by: None,
        content: content.to_owned(),
        mentions: vec![],
        attachments: vec![],
        created_at: Utc::now(),
    }
}

fn person() -> ChannelSender<'static> {
    ChannelSender::new_from_user(
        MacroUserIdStr::try_from_email("ada@example.com").expect("valid user id"),
    )
}

#[test]
fn a_person_typing_build_or_cursor_reaches_grok_build() {
    for content in ["@build fix it", "@cursor fix it"] {
        assert_eq!(
            mentioned_bot_ids(&posted(person(), content)),
            [bot_id::CURSOR_BOT_ID],
            "{content}"
        );
    }
}

#[test]
fn an_agent_reply_naming_build_reaches_no_one() {
    let mut reply = posted(
        ChannelSender::new_from_bot(bot_id::MACRO_NEW_BOT_ID),
        "Mention @build in the channel to start it.",
    );
    reply.triggered_by = Some("macro|ada@example.com".to_owned());
    assert!(mentioned_bot_ids(&reply).is_empty());
}
