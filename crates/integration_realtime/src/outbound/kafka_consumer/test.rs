use integration_events::ConnectOutcome;
use macro_event_broker::{MacroEventCollection as _, MessageParts, MessageWrapper};
use macro_user_id::user_id::MacroUserIdStr;

use super::{DeclaredMacroEvent, decode_connect_result};

struct TestMessage {
    payload: Vec<u8>,
}

impl MessageParts for TestMessage {
    fn key(&self) -> Option<&str> {
        Some("macro|user@example.com")
    }

    fn payload(&self) -> Option<&[u8]> {
        Some(&self.payload)
    }

    fn topic(&self) -> &str {
        "macro.integrations"
    }
}

fn message(payload: serde_json::Value) -> MessageWrapper<TestMessage, DeclaredMacroEvent> {
    MessageWrapper::new(TestMessage {
        payload: serde_json::to_vec(&payload).expect("serializable payload"),
    })
}

#[test]
fn assigns_only_the_integrations_topic() {
    assert_eq!(DeclaredMacroEvent::topics(), ["macro.integrations"]);
}

#[test]
fn decodes_a_finished_connect() {
    let decoded = decode_connect_result(&message(serde_json::json!({
        "event_id": "00000000-0000-0000-0000-000000000001",
        "schema_version": 1,
        "event_type": "integration.connect_finished",
        "metadata": {
            "userId": "macro|user@example.com",
            "connectorKey": "app/slack",
            "outcome": "rejected",
            "reason": "access_denied"
        }
    })))
    .expect("a finished connect decodes");

    assert_eq!(
        decoded.user_id,
        MacroUserIdStr::parse_from_str("macro|user@example.com").expect("valid user id")
    );
    assert_eq!(decoded.connector_key, "app/slack");
    assert_eq!(decoded.outcome, ConnectOutcome::Rejected);
    assert_eq!(decoded.reason.as_deref(), Some("access_denied"));
}

#[test]
fn skips_what_does_not_decode() {
    let unknown_event = message(serde_json::json!({
        "event_id": "00000000-0000-0000-0000-000000000001",
        "schema_version": 1,
        "event_type": "integration.something_else",
        "metadata": {}
    }));
    let unsupported_version = message(serde_json::json!({
        "event_id": "00000000-0000-0000-0000-000000000001",
        "schema_version": 2,
        "event_type": "integration.connect_finished",
        "metadata": {
            "userId": "macro|user@example.com",
            "connectorKey": "app/slack",
            "outcome": "connected"
        }
    }));
    let malformed = MessageWrapper::<_, DeclaredMacroEvent>::new(TestMessage {
        payload: b"not json".to_vec(),
    });

    assert!(decode_connect_result(&unknown_event).is_none());
    assert!(decode_connect_result(&unsupported_version).is_none());
    assert!(decode_connect_result(&malformed).is_none());
}
