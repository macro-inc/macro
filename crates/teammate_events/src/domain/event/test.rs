use super::*;
use serde_json::json;

/// The wire form the guest reads, one kind at a time: renaming a kind or a
/// field breaks every computer reading the log.
#[test]
fn every_kind_has_its_golden_wire_form() {
    let cases = [
        (
            TeammateEvent::MessagePosted(MessagePosted {
                channel_id: Uuid::from_u128(1),
                message_id: Uuid::from_u128(2),
            }),
            json!({"kind": "message.posted", "payload": {
                "channelId": "00000000-0000-0000-0000-000000000001",
                "messageId": "00000000-0000-0000-0000-000000000002",
            }}),
        ),
        (
            TeammateEvent::MailReceived(MailReceived {
                provider_mailbox_id: "mbx_1".to_owned(),
                message_id: "msg_1".to_owned(),
            }),
            json!({"kind": "mail.received", "payload": {
                "providerMailboxId": "mbx_1",
                "messageId": "msg_1",
            }}),
        ),
        (
            TeammateEvent::ComputerControlTaken(ComputerControl {
                drive_id: "drive_1".to_owned(),
            }),
            json!({"kind": "computer.control_taken", "payload": {"driveId": "drive_1"}}),
        ),
        (
            TeammateEvent::ComputerControlReturned(ComputerControl {
                drive_id: "drive_1".to_owned(),
            }),
            json!({"kind": "computer.control_returned", "payload": {"driveId": "drive_1"}}),
        ),
        (
            TeammateEvent::UsageRestored(UsageRestored {
                pause_id: Uuid::from_u128(3),
            }),
            json!({"kind": "usage.restored", "payload": {
                "pauseId": "00000000-0000-0000-0000-000000000003",
            }}),
        ),
        (
            TeammateEvent::EventsOverflowed(EventsOverflowed { from_seq: 2_001 }),
            json!({"kind": "events.overflowed", "payload": {"fromSeq": 2_001}}),
        ),
    ];
    for (event, wire) in cases {
        assert_eq!(serde_json::to_value(&event).unwrap(), wire);
        assert_eq!(wire["kind"], event.kind());
        assert_eq!(
            serde_json::from_value::<TeammateEvent>(wire).unwrap(),
            event
        );
    }
}

#[test]
fn a_drive_coalesces_across_its_phases_and_only_events_that_wake_wake() {
    let taken = TeammateEvent::ComputerControlTaken(ComputerControl {
        drive_id: "drive_1".to_owned(),
    })
    .policy();
    let returned = TeammateEvent::ComputerControlReturned(ComputerControl {
        drive_id: "drive_1".to_owned(),
    })
    .policy();
    assert_eq!(taken.coalesce, returned.coalesce);
    assert!(!taken.wakes);
    let other_drive = TeammateEvent::ComputerControlTaken(ComputerControl {
        drive_id: "drive_2".to_owned(),
    })
    .policy();
    assert_ne!(taken.coalesce, other_drive.coalesce);

    let message = TeammateEvent::MessagePosted(MessagePosted {
        channel_id: Uuid::from_u128(1),
        message_id: Uuid::from_u128(2),
    })
    .policy();
    assert!(message.wakes);
    assert_eq!(message.coalesce, Coalesce::Never);
}
