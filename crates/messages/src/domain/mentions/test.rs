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
            mentioned_bot_ids(&posted(person(), content), TextHandles::Read),
            [bot_id::CURSOR_BOT_ID],
            "{content}"
        );
    }
}

#[test]
fn a_bot_post_made_for_a_person_reads_its_text() {
    let mut post = posted(
        ChannelSender::new_from_bot(bot_id::MACRO_NEW_BOT_ID),
        "@build fix the flaky tests",
    );
    post.triggered_by = Some("macro|ada@example.com".to_owned());
    assert_eq!(
        text_mentioned_bot_ids(&post, TextHandles::Read),
        [bot_id::CURSOR_BOT_ID]
    );
}

#[test]
fn a_finished_reply_an_unattributed_post_and_the_bot_itself_name_no_one() {
    let reply = posted(person(), "Mention @build to start it.");
    assert!(text_mentioned_bot_ids(&reply, TextHandles::Skip).is_empty());

    let unattributed = posted(
        ChannelSender::new_from_bot(bot_id::MACRO_NEW_BOT_ID),
        "@build fix it",
    );
    assert!(text_mentioned_bot_ids(&unattributed, TextHandles::Read).is_empty());

    let mut itself = posted(
        ChannelSender::new_from_bot(bot_id::CURSOR_BOT_ID),
        "@build is on it",
    );
    itself.triggered_by = Some("macro|ada@example.com".to_owned());
    assert!(text_mentioned_bot_ids(&itself, TextHandles::Read).is_empty());
}
