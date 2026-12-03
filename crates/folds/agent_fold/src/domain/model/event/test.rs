use std::borrow::Cow;

use non_empty::NonEmpty;

use super::*;
use crate::domain::model::{Author, MessagePart, TurnId};

fn message(turn: u32, author: Author, text: &str) -> FoldedMessage {
    FoldedMessage {
        id: TurnId(turn),
        author,
        request_id: None,
        parts: NonEmpty::new(vec![MessagePart::Text {
            text: text.to_owned(),
        }])
        .expect("test message has parts"),
        stop: None,
        pending: false,
        posted_at: None,
    }
}

fn agent(turn: u32, text: &str) -> FoldedMessage {
    message(turn, Author::Agent, text)
}

fn user(turn: u32, text: &str) -> FoldedMessage {
    message(turn, Author::User { user_id: None }, text)
}

fn new(message: FoldedMessage) -> OwnedFoldEvent {
    FoldEvent::NewMessage(Cow::Owned(message))
}

fn update(message: FoldedMessage) -> OwnedFoldEvent {
    FoldEvent::MessageUpdate(Cow::Owned(message))
}

fn metadata(title: &str) -> OwnedFoldEvent {
    FoldEvent::MetadataUpdated(Cow::Owned(SessionMetadata {
        title: Some(title.to_owned()),
        ..SessionMetadata::default()
    }))
}

#[test]
fn a_streamed_reply_reports_its_latest_text_once() {
    let events = (1..=40)
        .map(|n| update(agent(3, &"word ".repeat(n))))
        .collect();

    assert_eq!(coalesce(events), [update(agent(3, &"word ".repeat(40)))]);
}

#[test]
fn a_message_new_in_the_run_stays_new_in_its_first_place() {
    let events = vec![
        update(agent(2, "end of the last reply")),
        new(user(3, "next prompt")),
        new(agent(3, "a")),
        update(agent(2, "end of the last reply, closed")),
        update(agent(3, "ab")),
        update(agent(3, "abc")),
    ];

    assert_eq!(
        coalesce(events),
        [
            update(agent(2, "end of the last reply, closed")),
            new(user(3, "next prompt")),
            new(agent(3, "abc")),
        ]
    );
}

#[test]
fn a_replacement_drops_what_it_restates_and_is_never_merged_across() {
    let events = vec![
        new(agent(1, "a")),
        metadata("first"),
        FoldEvent::MessagesReplaced(Cow::Owned(vec![agent(1, "ab")])),
        update(agent(1, "abc")),
        update(agent(1, "abcd")),
        metadata("second"),
    ];

    assert_eq!(
        coalesce(events),
        [
            FoldEvent::MessagesReplaced(Cow::Owned(vec![agent(1, "ab")])),
            update(agent(1, "abcd")),
            metadata("second"),
        ]
    );
}
