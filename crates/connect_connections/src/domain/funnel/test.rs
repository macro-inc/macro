use chrono::TimeZone as _;

use super::*;

fn row(attempt: &str, step: &str, minute: u32, detail: Option<&str>) -> FunnelRow {
    FunnelRow {
        attempt: attempt.into(),
        customer_id: Uuid::nil(),
        external_user_id: format!("user-{attempt}"),
        step: step.into(),
        detail: detail.map(str::to_owned),
        workspace_id: (step == "installed" || step == "first_tool_call")
            .then(|| format!("T-{attempt}")),
        connection_id: None,
        at: Utc.with_ymd_and_hms(2026, 12, 1, 7, minute, 0).unwrap(),
        connected_now: false,
    }
}

#[test]
fn attempts_are_a_digest_of_the_token_and_never_the_token() {
    let id = attempt_id("secret-token");
    assert_eq!(id.len(), 16);
    assert_eq!(id, attempt_id("secret-token"));
    assert_ne!(id, attempt_id("other-token"));
    assert!(!id.contains("secret"));
}

#[test]
fn the_report_counts_each_step_once_per_attempt_and_says_where_each_stopped() {
    let rows = vec![
        row("a", "started", 0, None),
        row("a", "sent_to_vendor", 1, None),
        row("a", "sent_to_vendor", 2, None),
        row("a", "returned", 3, None),
        row("a", "installed", 3, None),
        row("a", "first_tool_call", 5, Some("search_messages")),
        row("b", "started", 10, None),
        row("b", "sent_to_vendor", 11, None),
        row("b", "returned", 12, Some("access_denied")),
        row("b", "failed", 12, Some("access_denied")),
        row("c", "started", 20, None),
        row("c", "sent_to_vendor", 21, None),
    ];
    let from = Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap();
    let report = report("slack", from, from + chrono::Duration::days(1), rows);
    let counts: Vec<(&str, usize, usize)> = report
        .steps
        .iter()
        .map(|step| (step.step.as_str(), step.attempts, step.workspaces))
        .collect();
    assert_eq!(
        counts,
        [
            ("started", 3, 1),
            ("sent_to_vendor", 3, 1),
            ("returned", 2, 1),
            ("installed", 1, 1),
            ("failed", 1, 0),
            ("first_tool_call", 1, 1),
        ]
    );
    assert_eq!(report.steps[2].details["access_denied"], 1);
    let stopped: Vec<(&str, &str)> = report
        .attempts
        .iter()
        .map(|attempt| (attempt.attempt.as_str(), attempt.last_step.as_str()))
        .collect();
    assert_eq!(
        stopped,
        [
            ("c", "sent_to_vendor"),
            ("b", "failed"),
            ("a", "first_tool_call")
        ]
    );
    assert_eq!(report.attempts[2].workspace_id.as_deref(), Some("T-a"));
}
