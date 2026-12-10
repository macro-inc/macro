use super::*;

#[test]
fn borrowed_wire_payload_matches_message_with_connection() {
    let message = Message::new(
        "agent_session_log".to_owned(),
        r#"{"agentSessionId":"123"}"#.to_owned(),
    );
    let borrowed = serde_json::to_string(&BorrowedMessageWithConnection {
        message: &message,
        connection_id: "conn-1",
    })
    .unwrap();
    let owned = serde_json::to_string(&MessageWithConnection {
        message: message.clone(),
        connection_id: "conn-1".to_owned(),
    })
    .unwrap();
    assert_eq!(borrowed, owned);

    let decoded: MessageWithConnection = serde_json::from_str(&borrowed).unwrap();
    assert_eq!(decoded.connection_id, "conn-1");
    assert_eq!(decoded.message.message_type, "agent_session_log");
    assert_eq!(decoded.message.data, message.data);
}
