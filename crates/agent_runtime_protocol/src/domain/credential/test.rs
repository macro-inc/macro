use super::*;
use agent_client_protocol::JsonRpcMessage as _;

#[test]
fn presented_credential_never_debug_prints_the_token() {
    let token = PresentedCredential::new("secret-token");
    assert_eq!(format!("{token:?}"), "PresentedCredential([REDACTED])");
    let response = SessionCredentialResponse { token: Some(token) };
    assert!(!format!("{response:?}").contains("secret-token"));
}

#[test]
fn response_wire_shape() {
    let response: SessionCredentialResponse =
        serde_json::from_value(serde_json::json!({"token": "abc"})).unwrap();
    assert_eq!(
        response.token.as_ref().map(PresentedCredential::expose),
        Some("abc")
    );
    let empty: SessionCredentialResponse = serde_json::from_value(serde_json::json!({})).unwrap();
    assert!(empty.token.is_none());
    assert_eq!(
        serde_json::to_value(SessionCredentialResponse::default()).unwrap(),
        serde_json::json!({})
    );
}

#[test]
fn stale_notification_wire_shape() {
    let notification = RuntimeCredentialStaleNotification {
        session_id: SessionId::new("s"),
        stale: true,
    };
    assert_eq!(
        serde_json::to_value(&notification).unwrap(),
        serde_json::json!({"sessionId": "s", "stale": true})
    );
    assert!(RuntimeCredentialStaleNotification::matches_method(
        SESSION_CREDENTIAL_STALE_METHOD
    ));
}
