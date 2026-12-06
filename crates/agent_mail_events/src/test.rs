use super::*;
use macro_user_id::cowlike::CowLike;

#[test]
fn received_mail_is_keyed_by_the_agent_and_keeps_its_outbox_id() {
    let recipient = MacroUserIdStr::parse_from_str("macro|ada@agents.macro.invalid")
        .unwrap()
        .into_owned();
    let event = AgentMailMacroEvent::received(
        Uuid::from_u128(7),
        MailReceivedMetadata {
            recipient_user_id: recipient,
            message_id: "msg-1".to_owned(),
            received_at: "2026-12-01T10:00:00Z".parse().unwrap(),
            injection_risk: InjectionRisk::Low,
            expected_from_domain: None,
            traceparent: None,
        },
    );

    assert_eq!(event.key(), "macro|ada@agents.macro.invalid");
    assert_eq!(event.event().event_id, Uuid::from_u128(7));
    let json = serde_json::to_value(&event.event().event).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "event_type": "mail.received",
            "metadata": {
                "recipientUserId": "macro|ada@agents.macro.invalid",
                "messageId": "msg-1",
                "receivedAt": "2026-12-01T10:00:00Z",
                "injectionRisk": "low",
            },
        })
    );
}

#[test]
fn changed_mail_is_keyed_by_the_agent_and_names_only_message_ids() {
    let recipient = MacroUserIdStr::parse_from_str("macro|ada@agents.macro.invalid")
        .unwrap()
        .into_owned();
    let event = AgentMailMacroEvent::changed(MailChangedMetadata {
        recipient_user_id: recipient,
        message_ids: vec!["queued-k1".to_owned(), "msg-2".to_owned()],
    });

    assert_eq!(event.key(), "macro|ada@agents.macro.invalid");
    let json = serde_json::to_value(&event.event().event).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "event_type": "mail.changed",
            "metadata": {
                "recipientUserId": "macro|ada@agents.macro.invalid",
                "messageIds": ["queued-k1", "msg-2"],
            },
        })
    );
    let decoded: AgentMailTopicEvent = serde_json::from_value(json).unwrap();
    assert_eq!(
        decoded.message_ids(),
        vec!["queued-k1".to_owned(), "msg-2".to_owned()]
    );
    assert_eq!(
        decoded.recipient_user_id().as_ref(),
        "macro|ada@agents.macro.invalid"
    );
}

/// Webhooks and the SDK publish the agent's view of the topic, under the
/// topic event's name: a `mail.changed` hint is not one of its events.
#[cfg(feature = "schema")]
#[test]
fn the_published_schema_has_no_change_hint() {
    use utoipa::{PartialSchema, ToSchema};

    let schema = serde_json::to_string(&crate::events::AgentMailPublicEvent::schema()).unwrap();

    assert_eq!(
        crate::events::AgentMailPublicEvent::name(),
        "AgentMailTopicEvent"
    );
    assert!(schema.contains("mail.received"));
    assert!(!schema.contains("mail.changed"));
}

#[test]
fn received_mail_only_an_expectation_let_through_names_its_domain() {
    let recipient = MacroUserIdStr::parse_from_str("macro|ada@agents.macro.invalid")
        .unwrap()
        .into_owned();
    let event = AgentMailMacroEvent::received(
        Uuid::from_u128(8),
        MailReceivedMetadata {
            recipient_user_id: recipient,
            message_id: "msg-2".to_owned(),
            received_at: "2026-12-01T10:00:00Z".parse().unwrap(),
            injection_risk: InjectionRisk::None,
            expected_from_domain: Some("example.com".to_owned()),
            traceparent: None,
        },
    );

    let json = serde_json::to_value(&event.event().event).unwrap();
    assert_eq!(json["metadata"]["expectedFromDomain"], "example.com");
}
