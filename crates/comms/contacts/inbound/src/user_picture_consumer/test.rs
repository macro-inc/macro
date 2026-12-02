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

/// Marks what `records_to_mark` picks from `batch`, storing every mark.
fn mark_all(batch: &[rdkafka::message::OwnedMessage], marked: &mut Marked) -> Vec<(i32, i64)> {
    let mut marks: Vec<_> = records_to_mark(batch, marked)
        .into_iter()
        .map(|message| {
            record_mark(message, true, marked);
            (message.partition(), message.offset())
        })
        .collect();
    marks.sort_unstable();
    marks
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

    assert_eq!(mark_all(&batch, &mut Marked::new()), [(0, 8), (1, 2)]);
}

#[test]
fn a_redelivery_running_into_the_next_batch_marks_nothing_lower() {
    let mut marked = Marked::new();
    assert_eq!(
        mark_all(&[record(0, 273), record(0, 4), record(0, 33)], &mut marked),
        [(0, 273)]
    );
    assert!(mark_all(&[record(0, 34), record(0, 133)], &mut marked).is_empty());
    assert_eq!(
        mark_all(&[record(0, 273), record(0, 274)], &mut marked),
        [(0, 274)]
    );
}

#[test]
fn a_refused_mark_forgets_the_partition() {
    let mut marked = Marked::new();
    assert_eq!(mark_all(&[record(0, 9)], &mut marked), [(0, 9)]);

    // The partition moved away and the client refused the next mark.
    let later = [record(0, 12)];
    for message in records_to_mark(&later, &marked) {
        record_mark(message, false, &mut marked);
    }

    // Back on this member, it is read again from its committed offset.
    assert_eq!(mark_all(&[record(0, 7)], &mut marked), [(0, 7)]);
}

#[test]
fn a_lost_partition_forgets_its_mark_and_the_records_read_before() {
    let mut marked = Marked::new();
    assert_eq!(
        mark_all(&[record(0, 9), record(1, 5)], &mut marked),
        [(0, 9), (1, 5)]
    );

    // Partition 0 was lost after two records of the next batch and came back
    // at another member's commit.
    let batch = [record(0, 10), record(1, 6), record(0, 3)];
    let mut unmarkable = HashSet::new();
    forget_revoked(
        &[("macro.users".to_owned(), 0)],
        &batch[..2],
        &mut marked,
        &mut unmarkable,
    );

    assert_eq!(unmarkable, HashSet::from([0]));
    let markable: Vec<_> = batch
        .iter()
        .enumerate()
        .filter(|(index, _)| !unmarkable.contains(index))
        .map(|(_, message)| message.clone())
        .collect();
    assert_eq!(
        mark_all(&markable, &mut marked),
        [(0, 3), (1, 6)],
        "partition 0 is marked from the record read after it came back"
    );
}
