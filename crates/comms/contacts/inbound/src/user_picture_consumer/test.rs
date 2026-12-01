use super::*;
use user_events::UserPictureChangedMetadata;
use {macro_event_broker_core::Event, macro_event_broker_core::MessageParts};

struct TestMessage<'a> {
    topic: &'a str,
    payload: &'a [u8],
}

impl MessageParts for TestMessage<'_> {
    fn key(&self) -> Option<&str> {
        Some("macro|owner@example.com")
    }

    fn payload(&self) -> Option<&[u8]> {
        Some(self.payload)
    }

    fn topic(&self) -> &str {
        self.topic
    }
}

fn picture_changed() -> UserTopicEvent {
    UserTopicEvent::PictureChanged(UserPictureChangedMetadata {
        user_id: MacroUserIdStr::try_from("macro|owner@example.com".to_string()).unwrap(),
        file_id: Some("file".to_string()),
        url: None,
    })
}

#[test]
fn subscribes_to_macro_users() {
    assert_eq!(DeclaredMacroEvent::topics(), ["macro.users"]);
}

#[test]
fn decodes_picture_changed_events() {
    let payload = serde_json::to_vec(&Event::new(picture_changed())).expect("serializable");
    let decoded = DeclaredMacroEvent::decode(&TestMessage {
        topic: "macro.users",
        payload: &payload,
    })
    .expect("decodable");

    match decoded {
        DeclaredMacroEvent::UserMacroEvent(event) => {
            let user = picture_changed_user(&event.event().event).expect("picture event");
            assert_eq!(user.as_ref() as &str, "macro|owner@example.com");
        }
    }
}

#[test]
fn rejects_undecodable_payloads() {
    assert!(
        DeclaredMacroEvent::decode(&TestMessage {
            topic: "macro.users",
            payload: b"not json",
        })
        .is_err()
    );
}

fn record(partition: i32, offset: i64) -> rdkafka::message::OwnedMessage {
    rdkafka::message::OwnedMessage::new(
        None,
        None,
        "macro.users".to_string(),
        rdkafka::Timestamp::NotAvailable,
        partition,
        offset,
        None,
    )
}

#[test]
fn a_batch_marks_each_partition_at_its_furthest_record() {
    // A rebalance inside the batch window delivered partition 0 again from 4.
    let batch = [
        record(0, 7),
        record(1, 2),
        record(0, 8),
        record(0, 4),
        record(0, 5),
    ];
    let mut marked = HashMap::new();

    let mut marks: Vec<_> = records_to_mark(&batch, &mut marked)
        .into_iter()
        .map(|message| (message.partition(), message.offset()))
        .collect();
    marks.sort_unstable();

    assert_eq!(marks, [(0, 8), (1, 2)]);
}

#[test]
fn a_redelivery_running_into_the_next_batch_marks_nothing_lower() {
    let mut marked = HashMap::new();
    let first = [record(0, 273), record(0, 4), record(0, 33)];
    assert_eq!(records_to_mark(&first, &mut marked).len(), 1);

    let second = [record(0, 34), record(0, 133)];
    assert!(records_to_mark(&second, &mut marked).is_empty());

    let third = [record(0, 273), record(0, 274)];
    let marks: Vec<_> = records_to_mark(&third, &mut marked)
        .into_iter()
        .map(|message| message.offset())
        .collect();
    assert_eq!(marks, [274]);
}
