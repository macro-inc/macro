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
