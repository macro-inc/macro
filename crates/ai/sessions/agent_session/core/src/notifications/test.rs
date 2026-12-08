use super::*;

#[test]
fn producer_bounds_payloads_and_scopes_default_deduplication_to_kind_and_subject() {
    let session = AgentSessionId::new();
    let input = ProduceNotification {
        session_id: session,
        event: NotificationEvent::AppConnected {
            app_slug: "connection-1".into(),
            app: "Calendar".into(),
        },
        dedupe_key: None,
        wake: true,
    };
    let first = PendingNotification::new(input.clone()).unwrap();
    let second = PendingNotification::new(input.clone()).unwrap();
    assert_eq!(first.dedupe_key, "app.connected:connection-1");
    assert_eq!(first.dedupe_key, second.dedupe_key);
    assert_ne!(first.notification.id, second.notification.id);
    let mut oversized = input.clone();
    oversized.event = NotificationEvent::AppConnected {
        app_slug: "x".repeat(513),
        app: "Calendar".into(),
    };
    assert!(PendingNotification::new(oversized).is_err());
    let mut oversized = input;
    oversized.event = NotificationEvent::AppConnected {
        app_slug: "connection-1".into(),
        app: "x".repeat(65536),
    };
    assert!(PendingNotification::new(oversized).is_err());
}
