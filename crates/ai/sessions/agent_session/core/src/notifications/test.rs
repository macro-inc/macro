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

#[test]
fn sibling_wake_hold_expires_from_the_first_result_and_ignores_later_runs() {
    let first = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    let second = first + TimeDelta::seconds(9);
    let hold = SiblingWakeHold {
        oldest_outstanding: first - TimeDelta::seconds(3),
    };
    let events: Vec<_> = [first, second]
        .into_iter()
        .map(|at| Notification {
            id: macro_uuid::generate_uuid_v7(),
            created_at: at.to_rfc3339(),
            event: NotificationEvent::SubagentFinished {
                run_id: macro_uuid::generate_uuid_v7(),
                finished: agent_runtime_protocol_core::notification::SubagentFinished {
                    title: "Read workspace".into(),
                    status: "failed".into(),
                    summary: "The run failed.".into(),
                    model: "example".into(),
                },
            },
        })
        .collect();

    assert!(hold.should_defer(first, second, events.iter().map(Some)));
    assert!(!hold.should_defer(
        first,
        first + TimeDelta::seconds(10),
        events.iter().map(Some)
    ));
    assert!(
        !SiblingWakeHold {
            oldest_outstanding: first + TimeDelta::seconds(1),
        }
        .should_defer(first, second, events.iter().map(Some))
    );

    let other_wake = Notification {
        id: macro_uuid::generate_uuid_v7(),
        created_at: second.to_rfc3339(),
        event: NotificationEvent::AppConnected {
            app_slug: "calendar".into(),
            app: "Calendar".into(),
        },
    };
    assert!(!hold.should_defer(first, second, events.iter().chain([&other_wake]).map(Some)));
}
