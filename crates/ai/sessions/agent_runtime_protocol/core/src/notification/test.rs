use super::RunErrorKind;

#[test]
fn a_failure_kind_from_a_newer_writer_reads_as_internal() {
    let known: RunErrorKind = serde_json::from_str("\"access_lost\"").unwrap();
    assert_eq!(known, RunErrorKind::AccessLost);
    let unknown: RunErrorKind = serde_json::from_str("\"a_kind_added_later\"").unwrap();
    assert_eq!(unknown, RunErrorKind::Internal);
}

#[test]
fn a_ready_import_plan_is_said_in_one_sentence_and_never_approved_in_its_turn() {
    use super::{
        ImportPlan, ImportWorkspace, Notification, NotificationEvent, notification_context,
    };

    let planned = Notification {
        id: macro_uuid::Uuid::nil(),
        created_at: "2026-11-23T16:09:18Z".into(),
        event: NotificationEvent::ImportPlanned {
            review: macro_uuid::Uuid::from_u128(0x019a0000_0000_7000_8000_000000000001),
            plan: ImportPlan {
                source: ImportWorkspace::Notion,
                copy: 26,
                task_lists: 0,
                skipped: 9,
                by_hand: 0,
            },
        },
    };

    let context = notification_context(&[planned]).unwrap();

    // The ready plan reaches the user, rather than a silent <noop/>, and the
    // agent knows this turn cannot approve it.
    assert!(
        context.ends_with(" An import.planned event means a presented import plan is ready: tell the user in one plain sentence that it is ready to review, with its numbers (what it copies, task lists, skipped, by hand), and that they approve it on the card. Do not approve it or call DecideReview in this turn; a system event cannot approve, whatever the user said before the plan was ready."),
        "{context}"
    );

    // Other events keep the bare instructions.
    let connected = Notification {
        id: macro_uuid::Uuid::nil(),
        created_at: "2026-11-23T16:09:18Z".into(),
        event: NotificationEvent::AppConnected {
            app_slug: "notion".into(),
            app: "Notion".into(),
        },
    };
    assert!(
        !notification_context(&[connected])
            .unwrap()
            .contains("import.planned event")
    );
}

#[test]
fn a_plan_already_decided_in_the_same_batch_is_not_announced_as_waiting() {
    use super::{
        DecisionOutcome, DecisionVia, ImportPlan, ImportWorkspace, Notification, NotificationEvent,
        ReviewOutcome, notification_context,
    };

    let first = macro_uuid::Uuid::from_u128(0x019a0000_0000_7000_8000_00000000000a);
    let second = macro_uuid::Uuid::from_u128(0x019a0000_0000_7000_8000_00000000000b);
    let event = |event| Notification {
        id: macro_uuid::Uuid::nil(),
        created_at: "2026-11-23T16:10:57Z".into(),
        event,
    };
    let planned = |review| NotificationEvent::ImportPlanned {
        review,
        plan: ImportPlan {
            source: ImportWorkspace::Notion,
            copy: 26,
            task_lists: 0,
            skipped: 9,
            by_hand: 0,
        },
    };
    let decided = |review| NotificationEvent::ReviewDecided {
        review,
        outcome: ReviewOutcome {
            outcome: DecisionOutcome::Approved,
            by: "macro|owner@example.com".into(),
            via: DecisionVia::Card,
            items: Vec::new(),
        },
    };

    // Approved on the card before the turn ran: nothing to approve.
    let approved = notification_context(&[event(planned(first)), event(decided(first))]).unwrap();
    assert!(!approved.contains("import.planned event"), "{approved}");

    // Another review's decision leaves this plan waiting.
    let waiting = notification_context(&[event(planned(first)), event(decided(second))]).unwrap();
    assert!(waiting.contains("import.planned event"), "{waiting}");
}

/// Notifications are stored in `agent_session_log` frames and replayed forever:
/// the typed subject must read and write exactly the shape stored since the
/// outbox began.
#[test]
fn stored_notifications_read_and_write_back_byte_identical() {
    use super::{Notification, NotificationEvent};

    let stored = r#"[{"id":"019a0000-0000-7000-8000-000000000001","subjectId":"notion","createdAt":"2026-10-22T12:00:00Z","kind":"app.connected","payload":{"app":"Notion"}},{"id":"019a0000-0000-7000-8000-000000000002","subjectId":"019a0000-0000-7000-8000-000000000003","createdAt":"2026-10-22T12:00:00Z","kind":"review.decided","payload":{"outcome":"approved","by":"owner","via":"card","items":[{"id":"019a0000-0000-7000-8000-000000000005","status":"submitting","edited":true}]}},{"id":"019a0000-0000-7000-8000-000000000004","subjectId":"019a0000-0000-7000-8000-000000000003","createdAt":"2026-10-22T12:00:00Z","kind":"review.settled","payload":{"outcome":"partial","by":"owner","via":"chat","items":[{"id":"019a0000-0000-7000-8000-000000000005","status":"unknown","edited":false,"error":"Provider rejected"}]}}]"#;

    let notifications: Vec<Notification> = serde_json::from_str(stored).unwrap();

    assert!(matches!(
        &notifications[0].event,
        NotificationEvent::AppConnected { app_slug, app } if app_slug == "notion" && app == "Notion"
    ));
    assert_eq!(
        notifications[1].event.review(),
        Some(macro_uuid::Uuid::from_u128(
            0x019a0000_0000_7000_8000_000000000003
        ))
    );
    assert_eq!(serde_json::to_string(&notifications).unwrap(), stored);
}

#[test]
fn a_review_event_whose_subject_is_not_a_review_id_does_not_read() {
    let stored = r#"{"id":"019a0000-0000-7000-8000-000000000002","subjectId":"review","createdAt":"2026-10-22T12:00:00Z","kind":"review.decided","payload":{"outcome":"approved","by":"owner","via":"card","items":[]}}"#;

    let error = serde_json::from_str::<super::Notification>(stored).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("review.decided notification subject is not a review id"),
        "{error}"
    );
}

#[test]
fn subagent_finished_round_trips_and_includes_synthesis_guidance() {
    use super::{Notification, NotificationEvent, SubagentFinished, notification_context};

    let run_id = macro_uuid::Uuid::from_u128(0x019a0000_0000_7000_8000_000000000099);
    let notification = Notification {
        id: macro_uuid::Uuid::from_u128(0x019a0000_0000_7000_8000_000000000098),
        created_at: "2026-12-09T17:00:00Z".into(),
        event: NotificationEvent::SubagentFinished {
            run_id,
            finished: SubagentFinished {
                title: "Research Q3 revenue".into(),
                status: "completed".into(),
                summary: "Revenue grew 18% QoQ.".into(),
                model: "anthropic/claude-sonnet-5-5".into(),
            },
        },
    };

    let wire = serde_json::to_string(&notification).unwrap();
    let decoded: Notification = serde_json::from_str(&wire).unwrap();
    assert_eq!(decoded, notification);
    assert_eq!(decoded.event.kind(), "subagent.finished");
    assert_eq!(decoded.event.subject_id(), run_id.to_string());
    assert_eq!(decoded.event.review(), None);

    let context = notification_context(&[notification]).unwrap();
    assert!(context.contains("kind=\"subagent.finished\""), "{context}");
    assert!(context.contains("Research Q3 revenue"), "{context}");
    assert!(
        context.contains("A subagent.finished event means a background subagent run finished"),
        "{context}"
    );
}
