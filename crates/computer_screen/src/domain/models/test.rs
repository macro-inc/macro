use chrono::{TimeZone as _, Utc};

use super::{AgentNotice, HandBackReason, NoticeName};

#[test]
fn a_notice_recorded_before_reasons_still_reads() {
    let notice: AgentNotice = serde_json::from_value(serde_json::json!({
        "name": "computer.screen.handBack",
        "driverName": "Alice",
        "startedAt": "2026-11-20T10:00:00Z",
        "endedAt": "2026-11-20T10:02:00Z",
        "note": "signed you in",
    }))
    .unwrap();

    assert_eq!(notice.name, NoticeName::HandBack);
    assert_eq!(notice.reason, None);
}

#[test]
fn a_hand_back_says_why_and_a_take_over_says_nothing() {
    let started_at = Utc.with_ymd_and_hms(2026, 11, 20, 10, 0, 0).unwrap();
    let hand_back = AgentNotice {
        name: NoticeName::HandBack,
        driver_name: None,
        started_at,
        ended_at: Some(started_at),
        note: None,
        reason: Some(HandBackReason::Idle),
    };
    let take_over = AgentNotice {
        name: NoticeName::TakeOver,
        ended_at: None,
        reason: None,
        ..hand_back.clone()
    };

    assert_eq!(serde_json::to_value(&hand_back).unwrap()["reason"], "idle");
    assert!(
        serde_json::to_value(&take_over)
            .unwrap()
            .get("reason")
            .is_none()
    );
    for (reason, wire) in [
        (HandBackReason::HandBack, "handBack"),
        (HandBackReason::Idle, "idle"),
        (HandBackReason::Lapsed, "lapsed"),
    ] {
        assert_eq!(serde_json::to_value(reason).unwrap(), wire);
        assert_eq!(reason.as_ref(), wire);
    }
}
