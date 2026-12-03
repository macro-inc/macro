use super::*;
use import_tracker::domain::model::{GroupKind, ObjectId};

fn issue(id: &str, parent: Option<&str>, group: Option<&str>) -> Issue {
    Issue {
        id: ObjectId::parse(id).unwrap(),
        identifier: format!("ENG-{id}"),
        title: format!("Issue {id}"),
        description: "Body **kept**".into(),
        status: "Doing".into(),
        status_category: "started".into(),
        issue_type: None,
        priority: Some("Highest".into()),
        assignee_email: Some("owner@example.com".into()),
        due_date: Some("2026-11-01".into()),
        due_at: None,
        labels: vec!["bug".into()],
        estimate: Some(3.0),
        parent: parent.map(|id| ObjectId::parse(id).unwrap()),
        group: group.map(|id| ObjectId::parse(id).unwrap()),
        team: None,
        cycle: None,
        url: format!("https://example.com/{id}"),
        comments: Vec::new(),
        dates: None,
    }
}

#[test]
fn stages_parents_first_and_inherits_group_skip_without_losing_content() {
    let inventory = Inventory {
        groups: vec![Group {
            id: ObjectId::parse("project").unwrap(),
            title: "Project".into(),
            kind: GroupKind::Project,
            parent: None,
            url: None,
            description: None,
        }],
        issues: vec![
            issue("child", Some("parent"), Some("project")),
            issue("parent", None, Some("project")),
        ],
        ..Inventory::default()
    };
    let rows = plan::rows(
        ImportSource::Linear,
        &inventory,
        NotionSharing::Personal,
        false,
    )
    .unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| row.foreign_id.as_str())
            .collect::<Vec<_>>(),
        ["group:project", "parent", "child"]
    );
    let verdict = triage::Verdict {
        key: "group:project".into(),
        decision: NotionDecision::Skip,
        reason: Some("Archived work".into()),
        task_fields: None,
        shared: None,
        shared_reason: None,
    };
    let decided = plan::decide(
        &rows,
        &HashMap::from([("group:project".into(), verdict)]),
        NotionSharing::Personal,
        false,
    )
    .unwrap();
    for row in &decided {
        let meta: TrackerMeta = serde_json::from_value(row.metadata.clone()).unwrap();
        assert_eq!(meta.plan.decision, Some(NotionDecision::Skip));
        assert!(!meta.plan.shared);
    }
    let meta: TrackerMeta = serde_json::from_value(decided[2].metadata.clone()).unwrap();
    let TrackerObject::Issue(issue) = meta.object else {
        panic!("issue payload lost")
    };
    assert_eq!(issue.description, "Body **kept**");
    assert_eq!(issue.parent.unwrap().as_str(), "parent");
}

#[test]
fn cyclic_parents_are_broken_and_teamless_ai_plans_stay_personal() {
    let inventory = Inventory {
        issues: vec![issue("a", Some("b"), None), issue("b", Some("a"), None)],
        ..Inventory::default()
    };
    let rows = plan::rows(ImportSource::Jira, &inventory, NotionSharing::Ai, false).unwrap();
    assert!(rows[0].parent_foreign_id.is_none());
    let decided = plan::decide(&rows, &HashMap::new(), NotionSharing::Ai, false).unwrap();
    for row in decided {
        let meta: TrackerMeta = serde_json::from_value(row.metadata).unwrap();
        assert!(!meta.plan.shared);
        assert!(!meta.plan.shareable);
    }
}

#[test]
fn maps_task_fields_and_keeps_unmapped_details_in_markdown() {
    let issue = issue("12", None, None);
    let properties = values::properties(&issue);
    assert_eq!(properties.status.as_deref(), Some("In Progress"));
    assert_eq!(properties.priority.as_deref(), Some("Urgent"));
    assert_eq!(properties.due_date.as_deref(), Some("2026-11-01"));
    assert_eq!(
        properties.assignee_email.as_deref(),
        Some("owner@example.com")
    );
    let body = values::task_body(&issue);
    assert!(body.contains("Body **kept**"));
    assert!(body.contains("Estimate: 3"));
    assert!(body.contains("Labels: bug"));
}

#[test]
fn target_ids_are_stable_random_uuids() {
    let ledger = Uuid::now_v7();
    let id = values::target_id(ledger);
    assert_eq!(id, values::target_id(ledger));
    assert_ne!(id, values::target_id(Uuid::now_v7()));
    // Project descriptions are collab surfaces, which reject non-random ids.
    assert_eq!(id.get_version(), Some(uuid::Version::Random));
}

/// Asana's `completed` flag decides completion; an open task's section maps
/// like a status name where it can, and is Not Started otherwise.
#[test]
fn an_asana_task_status_comes_from_completed_then_its_section() {
    let status = |section: &str, category: &str| {
        let mut task = issue("1301", None, None);
        task.status = section.into();
        task.status_category = category.into();
        values::properties(&task).status
    };
    assert_eq!(
        status("Untitled section", "completed").as_deref(),
        Some("Completed")
    );
    assert_eq!(
        status("In progress", "incomplete").as_deref(),
        Some("In Progress")
    );
    assert_eq!(
        status("Ideas", "incomplete").as_deref(),
        Some("Not Started")
    );
    assert_eq!(
        status("Done", "incomplete").as_deref(),
        Some("Not Started"),
        "an open task in a Done section is not complete"
    );
}

#[test]
fn tracker_backlog_is_distinct_from_unstarted_statuses() {
    let mut task = issue("1301", None, None);
    task.status_category = "backlog".into();
    assert_eq!(values::properties(&task).status.as_deref(), Some("Backlog"));
    task.status_category = "unstarted".into();
    assert_eq!(
        values::properties(&task).status.as_deref(),
        Some("Not Started")
    );
}

/// A tracker's refusal reads by its status alone: lost access, a refused
/// part of the workspace (premium-only or legally restricted objects too),
/// something missing, or a rate limit.
#[test]
fn tracker_failures_are_classified_by_status() {
    use crate::domain::models::RunErrorKind;
    use crate::domain::ports::ImportError;
    use import_tracker::domain::model::{TrackerError, UpstreamReason};
    let kind = |status| {
        crate::domain::service::failure_kind(&ImportError::Tracker(TrackerError::Upstream {
            status,
            reason: UpstreamReason::Other,
        }))
    };
    assert_eq!(kind(401), RunErrorKind::AccessLost);
    assert_eq!(kind(402), RunErrorKind::Forbidden);
    assert_eq!(kind(404), RunErrorKind::NotFound);
    assert_eq!(kind(429), RunErrorKind::RateLimited);
    assert_eq!(kind(451), RunErrorKind::Forbidden);
    assert_eq!(kind(500), RunErrorKind::Unreachable);
}

/// A due date derived from a source instant says it is approximate and keeps
/// the exact instant, to the precision the source gave, in the body; an instant no day
/// could be derived from is kept alone.
#[test]
fn an_approximate_due_date_keeps_its_exact_source_instant_in_the_body() {
    let mut issue = issue("13", None, None);
    issue.due_date = Some("2024-03-11".into());
    // 2024-03-10T18:00:07.123Z.
    issue.due_at = chrono::DateTime::from_timestamp_millis(1710093607123);
    let body = values::task_body(&issue);
    assert!(
        body.contains(
            "Due: 2024-03-11 (approximate; due in the source at 2024-03-10T18:00:07.123Z)"
        ),
        "{body}"
    );
    assert_eq!(
        values::properties(&issue).due_date.as_deref(),
        Some("2024-03-11")
    );

    // The latest instant chrono represents: no day can be derived from it.
    issue.due_date = None;
    issue.due_at = chrono::DateTime::from_timestamp_millis(8210266876799999);
    let body = values::task_body(&issue);
    assert!(
        body.contains("Due in the source at +262142-12-31T23:59:59.999Z"),
        "{body}"
    );
    assert_eq!(values::properties(&issue).due_date, None);

    // A finer instant keeps every digit the source gave.
    issue.due_at = chrono::DateTime::parse_from_rfc3339("2024-03-10T18:00:07.123456Z")
        .ok()
        .map(|at| at.to_utc());
    let body = values::task_body(&issue);
    assert!(
        body.contains("Due in the source at 2024-03-10T18:00:07.123456Z"),
        "{body}"
    );
}
