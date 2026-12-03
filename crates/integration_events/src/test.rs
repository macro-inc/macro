use super::*;
use macro_user_id::cowlike::CowLike;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|someone@example.com")
        .unwrap()
        .into_owned()
}

#[test]
fn connect_finished_is_keyed_by_its_user() {
    let event = IntegrationMacroEvent::connect_finished(ConnectFinishedMetadata {
        user_id: user(),
        connector_key: "app/slack".to_owned(),
        outcome: ConnectOutcome::Connected,
        reason: None,
    });

    assert_eq!(event.key(), "macro|someone@example.com");
    assert_eq!(
        serde_json::to_value(&event.event().event).unwrap(),
        serde_json::json!({
            "event_type": "integration.connect_finished",
            "metadata": {
                "userId": "macro|someone@example.com",
                "connectorKey": "app/slack",
                "outcome": "connected",
            },
        })
    );
}

#[test]
fn a_rejection_carries_its_reason_and_round_trips() {
    let finished = IntegrationTopicEvent::ConnectFinished(ConnectFinishedMetadata {
        user_id: user(),
        connector_key: "app/linear".to_owned(),
        outcome: ConnectOutcome::Rejected,
        reason: Some("access_denied".to_owned()),
    });

    let json = serde_json::to_value(&finished).unwrap();
    assert_eq!(json["metadata"]["outcome"], "rejected");
    assert_eq!(json["metadata"]["reason"], "access_denied");
    assert_eq!(
        serde_json::from_value::<IntegrationTopicEvent>(json).unwrap(),
        finished
    );
}
