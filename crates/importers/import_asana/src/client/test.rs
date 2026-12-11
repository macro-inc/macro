use super::*;
use http::StatusCode;
use integrations_core::models::ApiResponse;
use serde_json::json;
use {integration_catalog::fake::FakeConnection, integration_catalog::fake::FakeConnectors};
#[path = "../../../import_tracker/test_support.rs"]
mod support;

/// An Asana `200` answer with `json` as its body.
fn body(json: &str) -> ApiResponse {
    ApiResponse {
        status: StatusCode::OK,
        headers: http::HeaderMap::new(),
        body: json.to_owned(),
    }
}

fn id(value: &str) -> ObjectId {
    ObjectId::parse(value).unwrap()
}

#[test]
fn every_read_is_a_fixed_get_on_asanas_api_with_only_the_mapped_fields() {
    assert_eq!(
        AsanaRead::Workspaces { offset: None }.url(),
        "https://app.asana.com/api/1.0/workspaces?limit=100&opt_fields=name"
    );
    assert_eq!(
        AsanaRead::Users {
            workspace: id("1100"),
            offset: None
        }
        .url(),
        "https://app.asana.com/api/1.0/users?workspace=1100&limit=100&opt_fields=name%2Cemail"
    );
    assert_eq!(
        AsanaRead::Projects {
            workspace: id("1100"),
            offset: Some("a b&c=d".into())
        }
        .url(),
        "https://app.asana.com/api/1.0/projects?workspace=1100&limit=100&opt_fields=name%2Cnotes%2Cpermalink_url%2Cteam.name&offset=a+b%26c%3Dd"
    );
    assert_eq!(
        AsanaRead::Tasks {
            project: id("1201"),
            offset: None
        }
        .url(),
        "https://app.asana.com/api/1.0/tasks?project=1201&limit=100&opt_fields=name%2Cnotes%2Ccompleted%2Cdue_on%2Cdue_at%2Cassignee%2Cparent%2Cmemberships.project%2Cmemberships.section.name%2Ctags.name%2Ccustom_fields.display_value%2Cdependencies%2Cnum_subtasks%2Cpermalink_url%2Cresource_subtype"
    );
    assert!(
        AsanaRead::Subtasks {
            task: id("1301"),
            offset: None
        }
        .url()
        .starts_with(
            "https://app.asana.com/api/1.0/tasks/1301/subtasks?limit=100&opt_fields=name%2Cnotes"
        )
    );
    assert_eq!(
        AsanaRead::Stories {
            task: id("1301"),
            offset: None
        }
        .url(),
        "https://app.asana.com/api/1.0/tasks/1301/stories?resource_subtype=comment_added&limit=100&opt_fields=resource_subtype%2Ctext%2Ccreated_at%2Ccreated_by.name"
    );
}

/// The request path and filter of each call, without the paging and field
/// parameters the URL test pins.
fn reads(fake: &FakeConnectors) -> Vec<String> {
    fake.api_calls()
        .into_iter()
        .map(|call| {
            let url = url::Url::parse(&call.url).unwrap();
            let filters: Vec<String> = url
                .query_pairs()
                .filter(|(name, _)| !["limit", "opt_fields"].contains(&name.as_ref()))
                .map(|(name, value)| format!("{name}={value}"))
                .collect();
            format!("{}?{}", url.path(), filters.join("&"))
        })
        .collect()
}

/// A whole workspace, read in order: users, both project pages, each
/// project's tasks, the subtasks of the one task that has some, then each
/// task's comments.
#[tokio::test(start_paused = true)]
async fn a_workspace_maps_into_the_tracker_inventory() {
    let (fake, service) = support::connected(
        "asana",
        vec![
            body(include_str!("fixtures/workspaces.json")),
            body(include_str!("fixtures/users.json")),
            body(include_str!("fixtures/projects_page1.json")),
            body(include_str!("fixtures/projects_page2.json")),
            body(include_str!("fixtures/tasks_1201.json")),
            body(include_str!("fixtures/tasks_1202.json")),
            body(include_str!("fixtures/subtasks_1301.json")),
            body(include_str!("fixtures/stories_1301.json")),
            body(include_str!("fixtures/stories_empty.json")),
            body(include_str!("fixtures/stories_empty.json")),
            body(include_str!("fixtures/stories_empty.json")),
            body(include_str!("fixtures/stories_empty.json")),
        ],
    );
    let counts = std::sync::Mutex::new(Vec::new());
    let inventory = AsanaConnections::new(service)
        .inventory(&support::user(), "job", &|issues, _| {
            counts.lock().unwrap().push(issues)
        })
        .await
        .unwrap();
    // The scan count only grows, even while comments are read.
    let counts = counts.into_inner().unwrap();
    assert!(
        counts.windows(2).all(|pair| pair[0] <= pair[1]),
        "{counts:?}"
    );
    assert_eq!(counts.last(), Some(&inventory.issues.len()));

    assert_eq!(
        reads(&fake),
        [
            "/api/1.0/workspaces?",
            "/api/1.0/users?workspace=1100",
            "/api/1.0/projects?workspace=1100",
            "/api/1.0/projects?workspace=1100&offset=eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.projects",
            "/api/1.0/tasks?project=1201",
            "/api/1.0/tasks?project=1202",
            "/api/1.0/tasks/1301/subtasks?",
            "/api/1.0/tasks/1301/stories?resource_subtype=comment_added",
            "/api/1.0/tasks/1302/stories?resource_subtype=comment_added",
            "/api/1.0/tasks/1303/stories?resource_subtype=comment_added",
            "/api/1.0/tasks/1304/stories?resource_subtype=comment_added",
            "/api/1.0/tasks/1305/stories?resource_subtype=comment_added",
        ]
    );
    assert!(
        fake.api_calls()
            .iter()
            .all(|call| call.method == Method::GET)
    );
    assert!(support::bodies(&fake).iter().all(Option::is_none));

    // The team and the workspace (for the project with no team) are groups.
    let groups: Vec<(&str, &str, GroupKind, Option<&str>)> = inventory
        .groups
        .iter()
        .map(|group| {
            (
                group.id.as_str(),
                group.title.as_str(),
                group.kind,
                group.parent.as_ref().map(ObjectId::as_str),
            )
        })
        .collect();
    assert_eq!(
        groups,
        vec![
            ("1101", "Marketing", GroupKind::Team, None),
            ("1201", "Website relaunch", GroupKind::Project, Some("1101")),
            ("1100", "Acme", GroupKind::Team, None),
            ("1202", "Old backlog", GroupKind::Project, Some("1100")),
        ]
    );
    assert_eq!(
        inventory.groups[1].description.as_deref(),
        Some("Ship the new site.")
    );
    assert_eq!(
        inventory.groups[1].url.as_deref(),
        Some("https://app.asana.com/0/1201/1201")
    );
    assert_eq!(inventory.groups[3].description, None);
    assert_eq!(inventory.users.len(), 3);
    assert_eq!(inventory.users[2].email, None);

    let ids: Vec<&str> = inventory.issues.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["1301", "1302", "1303", "1304", "1305"]);

    let copy = &inventory.issues[0];
    assert_eq!(copy.identifier, "1301");
    assert_eq!(copy.title, "Draft landing copy");
    assert_eq!(copy.description, "First pass at the hero text.");
    assert_eq!(copy.status, "In progress");
    assert_eq!(copy.status_category, "incomplete");
    assert_eq!(copy.issue_type, None);
    assert_eq!(copy.assignee_email.as_deref(), Some("ada@example.com"));
    assert_eq!(copy.due_date.as_deref(), Some("2026-12-15"));
    assert_eq!(copy.labels, ["copy"]);
    assert_eq!(copy.parent, None);
    assert_eq!(copy.group.as_ref().map(ObjectId::as_str), Some("1201"));
    assert_eq!(copy.url, "https://app.asana.com/0/1201/1301");
    // Only the comment with text; the assignment story is not a comment.
    assert_eq!(copy.comments.len(), 1);
    assert_eq!(copy.comments[0].id.as_str(), "1701");
    assert_eq!(copy.comments[0].author, "Ben Builder");
    assert_eq!(copy.comments[0].body, "Looks good to me.");
    assert_eq!(
        copy.comments[0].created_at.as_deref(),
        Some("2026-11-20T10:00:00.000Z")
    );

    // Multi-homed: listed under both projects, kept once, homed under the
    // smaller project gid, with that project's section as its status.
    let domain = &inventory.issues[1];
    assert_eq!(domain.group.as_ref().map(ObjectId::as_str), Some("1201"));
    assert_eq!(domain.status, "Done");
    assert_eq!(domain.status_category, "completed");
    assert_eq!(domain.assignee_email, None);

    let launch = &inventory.issues[2];
    assert_eq!(launch.issue_type.as_deref(), Some("Milestone"));
    assert_eq!(launch.assignee_email, None, "the guest's email is hidden");

    let archive = &inventory.issues[3];
    assert_eq!(archive.group.as_ref().map(ObjectId::as_str), Some("1202"));

    // A subtask without a project of its own goes under its parent's.
    let subtask = &inventory.issues[4];
    assert_eq!(subtask.parent.as_ref().map(ObjectId::as_str), Some("1301"));
    assert_eq!(subtask.group.as_ref().map(ObjectId::as_str), Some("1201"));
    assert_eq!(subtask.status, "Incomplete");
    assert_eq!(subtask.assignee_email.as_deref(), Some("ben@example.com"));

    assert_eq!(
        inventory.warnings,
        [
            "1 Asana task has custom field values, which were not imported.",
            "1 Asana task has dependencies, which were not imported.",
            "1 Asana task is in more than one project; it was imported once, under one of them.",
            "1 Asana comment had no text and was left out.",
            "Asana attachments, and tasks that are in no project, are not imported.",
        ]
    );
}

/// A task whose response leaves out its subtask count, memberships and
/// section is still read whole: its subtasks are listed anyway, it stays in
/// the project that listed it, and the gap is counted.
#[tokio::test(start_paused = true)]
async fn a_task_missing_requested_fields_keeps_what_its_listings_proved() {
    let mut responses = vec![
        support::ok(json!({"data": [{"gid": "1100", "name": "Acme"}], "next_page": null})),
        support::ok(json!({"data": [], "next_page": null})),
        support::ok(
            json!({"data": [{"gid": "1201", "name": "P", "team": null}], "next_page": null}),
        ),
        support::ok(
            json!({"data": [json!({"gid": "1301", "name": "Bare", "completed": false})], "next_page": null}),
        ),
    ];
    responses.push(support::ok(json!({"data": [
        {"gid": "1305", "name": "Child", "completed": false, "num_subtasks": 0, "memberships": [], "parent": null}
    ], "next_page": null})));
    responses.push(support::ok(json!({"data": [], "next_page": null})));
    responses.push(support::ok(json!({"data": [], "next_page": null})));
    let (fake, service) = support::connected("asana", responses);
    let inventory = AsanaConnections::new(service)
        .inventory(&support::user(), "job", &|_, _| {})
        .await
        .unwrap();

    assert!(reads(&fake).contains(&"/api/1.0/tasks/1301/subtasks?".to_string()));
    let bare = &inventory.issues[0];
    assert_eq!(bare.group.as_ref().map(ObjectId::as_str), Some("1201"));
    assert_eq!(bare.status, "Incomplete");
    // The subtask listing proves the parent the payload left out.
    let child = &inventory.issues[1];
    assert_eq!(child.parent.as_ref().map(ObjectId::as_str), Some("1301"));
    assert_eq!(child.group.as_ref().map(ObjectId::as_str), Some("1201"));
    assert!(
        inventory
            .warnings
            .iter()
            .any(|warning| warning.starts_with("2 Asana tasks came back without some")),
        "{:?}",
        inventory.warnings
    );
}

/// A membership with `section: null` is a task outside any section, not a
/// missing field; a membership without `section` is.
#[tokio::test(start_paused = true)]
async fn a_null_section_is_unsectioned_and_a_missing_one_is_counted() {
    for (membership, degraded) in [
        (json!({"project": {"gid": "1201"}, "section": null}), false),
        (json!({"project": {"gid": "1201"}}), true),
        (
            json!({"project": {"gid": "1201"}, "section": {"gid": "1401"}}),
            true,
        ),
    ] {
        let mut responses = vec![
            support::ok(json!({"data": [{"gid": "1100", "name": "Acme"}], "next_page": null})),
            support::ok(json!({"data": [], "next_page": null})),
            support::ok(
                json!({"data": [{"gid": "1201", "name": "P", "team": null}], "next_page": null}),
            ),
            support::ok(json!({"data": [json!({
            "gid": "1301", "name": "T", "completed": true, "notes": "", "due_on": null, "due_at": null,
            "assignee": null, "parent": null, "memberships": [membership], "tags": [],
            "custom_fields": [], "dependencies": [], "num_subtasks": 0,
        })], "next_page": null})),
        ];
        responses.push(support::ok(json!({"data": [], "next_page": null})));
        let (_, service) = support::connected("asana", responses);
        let inventory = AsanaConnections::new(service)
            .inventory(&support::user(), "job", &|_, _| {})
            .await
            .unwrap();
        assert_eq!(inventory.issues[0].status, "Completed");
        assert_eq!(
            inventory
                .warnings
                .iter()
                .any(|warning| warning.contains("came back without")),
            degraded
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_repeated_offset_stops_the_read_instead_of_looping() {
    let page = json!({
        "data": [{"gid": "1100", "name": "Acme"}],
        "next_page": {"offset": "same", "path": "/workspaces?offset=same", "uri": "https://app.asana.com/api/1.0/workspaces?offset=same"}
    });
    let (fake, service) =
        support::connected("asana", vec![support::ok(page.clone()), support::ok(page)]);
    let error = AsanaConnections::new(service)
        .inventory(&support::user(), "job", &|_, _| {})
        .await
        .unwrap_err();
    assert!(
        matches!(&error, TrackerError::Decode(message) if message.contains("repeated")),
        "{error:?}"
    );
    assert_eq!(fake.api_calls().len(), 2);
}

/// A page without `next_page`, or with an empty offset, is malformed: it
/// never reads as the last page.
#[tokio::test(start_paused = true)]
async fn a_page_without_a_usable_marker_is_an_error() {
    for page in [
        json!({"data": [{"gid": "1100", "name": "Acme"}]}),
        json!({"data": [], "next_page": {"offset": "", "path": "/workspaces", "uri": "https://app.asana.com/api/1.0/workspaces"}}),
    ] {
        let (fake, service) = support::connected("asana", vec![support::ok(page)]);
        let error = AsanaConnections::new(service)
            .inventory(&support::user(), "job", &|_, _| {})
            .await
            .unwrap_err();
        assert!(
            matches!(&error, TrackerError::Decode(message) if message.contains("workspace")),
            "{error:?}"
        );
        assert_eq!(fake.api_calls().len(), 1, "nothing is read past it");
    }
}

/// A 403 on the member list (a guest, or a grant without users:read) still
/// imports, unassigned and said so; a 401 is lost access and fails.
#[tokio::test(start_paused = true)]
async fn a_member_list_refusal_degrades_and_lost_access_fails() {
    let refused = |status| {
        vec![
            support::ok(json!({"data": [{"gid": "1100", "name": "Acme"}], "next_page": null})),
            support::answer(status, json!({"errors": [{"message": "Not Authorized"}]})),
            support::ok(json!({"data": [], "next_page": null})),
        ]
    };
    let (_, service) = support::connected("asana", refused(StatusCode::FORBIDDEN));
    let inventory = AsanaConnections::new(service)
        .inventory(&support::user(), "job", &|_, _| {})
        .await
        .unwrap();
    assert!(inventory.users.is_empty());
    assert_eq!(
        inventory.warnings[0],
        "Asana refused to list a workspace's members (a guest account, or a connection without permission to read users), so tasks assigned there are imported unassigned."
    );

    let (_, service) = support::connected("asana", refused(StatusCode::UNAUTHORIZED));
    let error = AsanaConnections::new(service)
        .inventory(&support::user(), "job", &|_, _| {})
        .await
        .unwrap_err();
    assert!(
        matches!(error, TrackerError::Forbidden { status: 401, .. }),
        "{error:?}"
    );
}

/// An unreadable task is skipped and counted by its gid; nothing Asana sent
/// in it reaches the warnings.
#[tokio::test(start_paused = true)]
async fn an_unreadable_task_is_counted_without_its_contents() {
    let (_, service) = support::connected(
        "asana",
        vec![
            support::ok(json!({"data": [{"gid": "1100", "name": "Acme"}], "next_page": null})),
            support::ok(json!({"data": [], "next_page": null})),
            support::ok(
                json!({"data": [{"gid": "1201", "name": "P", "team": null}], "next_page": null}),
            ),
            support::ok(
                json!({"data": [json!({"gid": "1301", "name": "T", "completed": "SENTINEL-provider-text"})], "next_page": null}),
            ),
        ],
    );
    let inventory = AsanaConnections::new(service)
        .inventory(&support::user(), "job", &|_, _| {})
        .await
        .unwrap();
    assert!(inventory.issues.is_empty());
    assert_eq!(
        inventory.warnings[0],
        "Skipped 1 unreadable Asana task (1301)."
    );
    assert!(
        inventory
            .warnings
            .iter()
            .all(|warning| !warning.contains("SENTINEL")),
        "{:?}",
        inventory.warnings
    );
}

/// A task deleted between being listed and having its comments read is that
/// task's counted loss; the rest of the workspace still imports.
#[tokio::test(start_paused = true)]
async fn a_task_that_vanished_mid_read_is_a_counted_loss() {
    let mut responses = vec![
        support::ok(json!({"data": [{"gid": "1100", "name": "Acme"}], "next_page": null})),
        support::ok(json!({"data": [], "next_page": null})),
        support::ok(
            json!({"data": [{"gid": "1201", "name": "P", "team": null}], "next_page": null}),
        ),
        support::ok(json!({"data": [json!({
        "gid": "1301", "name": "Gone", "completed": false, "notes": "", "due_on": null, "due_at": null,
        "assignee": null, "parent": null, "memberships": [], "tags": [],
        "custom_fields": [], "dependencies": [], "num_subtasks": 0,
    })], "next_page": null})),
    ];
    responses.push(support::answer(
        StatusCode::NOT_FOUND,
        json!({"errors": [{"message": "task: Unknown object: 1301"}]}),
    ));
    let (_, service) = support::connected("asana", responses);
    let inventory = AsanaConnections::new(service)
        .inventory(&support::user(), "job", &|_, _| {})
        .await
        .unwrap();
    assert_eq!(inventory.issues.len(), 1);
    assert!(inventory.issues[0].comments.is_empty());
    assert!(
        inventory
            .warnings
            .iter()
            .any(|warning| warning.starts_with("1 Asana task could not be read again")),
        "{:?}",
        inventory.warnings
    );
}

/// The importer reads Asana only through a connection that gives API
/// access: a disabled one, or Asana overlaid onto its vendor MCP server,
/// reads nothing.
#[tokio::test(start_paused = true)]
async fn an_inventory_needs_a_connection_with_api_access() {
    let user = support::user();
    let disabled =
        FakeConnectors::new().with_connection(&user, FakeConnection::app("asana").disabled());
    assert!(matches!(
        AsanaConnections::new(Arc::new(disabled.build()))
            .inventory(&user, "job", &|_, _| {})
            .await,
        Err(TrackerError::NotConnected)
    ));

    let overlaid = FakeConnectors::new()
        .with_catalog_app("asana")
        .with_overlay("asana", "https://mcp.asana.com/mcp")
        .with_connection(&user, FakeConnection::app("asana"));
    assert!(matches!(
        AsanaConnections::new(Arc::new(overlaid.build()))
            .inventory(&user, "job", &|_, _| {})
            .await,
        Err(TrackerError::NotConnected)
    ));
    assert!(overlaid.api_calls().is_empty());
}

/// Asana gives a deadline as a date (`due_on`) or a UTC time (`due_at`). A
/// date stays a date; a time becomes its UTC date for the Due property, keeps
/// its timestamp for the details, and is counted; no deadline stays none; a
/// value that is neither is left off and counted, never passed on or quoted.
#[tokio::test(start_paused = true)]
async fn a_deadline_is_a_date_a_time_or_none() {
    let task = |gid: &str, due_on: serde_json::Value, due_at: serde_json::Value| {
        json!({
            "gid": gid, "name": gid, "completed": false, "notes": "", "due_on": due_on,
            "due_at": due_at, "assignee": null, "parent": null,
            "memberships": [{"project": {"gid": "1201"}, "section": null}], "tags": [],
            "custom_fields": [], "dependencies": [], "num_subtasks": 0,
        })
    };
    let (_, service) = support::connected(
        "asana",
        vec![
            support::ok(json!({"data": [{"gid": "1100", "name": "Acme"}], "next_page": null})),
            support::ok(json!({"data": [], "next_page": null})),
            support::ok(
                json!({"data": [{"gid": "1201", "name": "P", "team": null}], "next_page": null}),
            ),
            support::ok(json!({"data": [
                task("1301", json!("2026-12-15"), json!(null)),
                task("1302", json!(null), json!("2026-12-15T23:30:00.000Z")),
                task("1303", json!(null), json!(null)),
                task("1304", json!("next tuesday"), json!(null)),
                task("1305", json!(null), json!("SENTINEL-not-a-time")),
            ], "next_page": null})),
            support::ok(json!({"data": [], "next_page": null})),
            support::ok(json!({"data": [], "next_page": null})),
            support::ok(json!({"data": [], "next_page": null})),
            support::ok(json!({"data": [], "next_page": null})),
            support::ok(json!({"data": [], "next_page": null})),
        ],
    );
    let inventory = AsanaConnections::new(service)
        .inventory(&support::user(), "job", &|_, _| {})
        .await
        .unwrap();
    let deadlines: Vec<(Option<&str>, Option<String>)> = inventory
        .issues
        .iter()
        .map(|issue| {
            (
                issue.due_date.as_deref(),
                issue.due_at.map(|at| at.to_rfc3339()),
            )
        })
        .collect();
    assert_eq!(
        deadlines,
        [
            (Some("2026-12-15"), None),
            (Some("2026-12-15"), Some("2026-12-15T23:30:00+00:00".into())),
            (None, None),
            (None, None),
            (None, None),
        ]
    );
    assert!(
        inventory.warnings.contains(
            &"2 Asana tasks had deadlines Macro could not read; they were left off.".to_string()
        ),
        "{:?}",
        inventory.warnings
    );
    assert!(
        inventory
            .warnings
            .iter()
            .all(|warning| !warning.contains("SENTINEL") && !warning.contains("tuesday")),
        "{:?}",
        inventory.warnings
    );
    assert!(
        inventory
            .warnings
            .contains(&"1 Asana task is due at a time of day; its Due date keeps the date, and its details keep the time.".to_string()),
        "{:?}",
        inventory.warnings
    );
}

/// Workspaces and projects carry everything else, so a listing of them where
/// nothing can be read fails the import instead of planning an empty one.
#[tokio::test(start_paused = true)]
async fn a_wholly_unreadable_required_listing_fails() {
    let (_, service) = support::connected(
        "asana",
        vec![support::ok(
            json!({"data": [{"gid": "bad/gid", "name": "Acme"}], "next_page": null}),
        )],
    );
    let error = AsanaConnections::new(service)
        .inventory(&support::user(), "job", &|_, _| {})
        .await
        .unwrap_err();
    assert!(
        matches!(&error, TrackerError::Decode(message) if *message == "no Asana workspace could be read"),
        "{error:?}"
    );

    let (_, service) = support::connected(
        "asana",
        vec![
            support::ok(json!({"data": [{"gid": "1100", "name": "Acme"}], "next_page": null})),
            support::ok(json!({"data": [], "next_page": null})),
            support::ok(json!({"data": [{"gid": "1201"}, {"gid": "1202"}], "next_page": null})),
        ],
    );
    let error = AsanaConnections::new(service)
        .inventory(&support::user(), "job", &|_, _| {})
        .await
        .unwrap_err();
    assert!(
        matches!(&error, TrackerError::Decode(message) if *message == "no Asana project could be read"),
        "{error:?}"
    );
}

/// A task deleted between two pages of its comments keeps the comments
/// already read, and the gap is counted.
#[tokio::test(start_paused = true)]
async fn comments_read_before_a_task_vanished_are_kept() {
    let (_, service) = support::connected(
        "asana",
        vec![
            support::ok(json!({"data": [{"gid": "1100", "name": "Acme"}], "next_page": null})),
            support::ok(json!({"data": [], "next_page": null})),
            support::ok(
                json!({"data": [{"gid": "1201", "name": "P", "team": null}], "next_page": null}),
            ),
            support::ok(json!({"data": [{
                "gid": "1301", "name": "Gone", "completed": false, "notes": "", "due_on": null,
                "due_at": null, "assignee": null, "parent": null, "memberships": [], "tags": [],
                "custom_fields": [], "dependencies": [], "num_subtasks": 0,
            }], "next_page": null})),
            support::ok(json!({
                "data": [{
                    "gid": "1701", "resource_subtype": "comment_added", "text": "First.",
                    "created_at": "2026-11-20T10:00:00.000Z", "created_by": {"name": "Ben Builder"},
                }],
                "next_page": {"offset": "page-2", "path": "/tasks/1301/stories?offset=page-2", "uri": "https://app.asana.com/api/1.0/tasks/1301/stories?offset=page-2"},
            })),
            support::answer(
                StatusCode::NOT_FOUND,
                json!({"errors": [{"message": "task: Unknown object: 1301"}]}),
            ),
        ],
    );
    let inventory = AsanaConnections::new(service)
        .inventory(&support::user(), "job", &|_, _| {})
        .await
        .unwrap();
    let bodies: Vec<&str> = inventory.issues[0]
        .comments
        .iter()
        .map(|comment| comment.body.as_str())
        .collect();
    assert_eq!(bodies, ["First."]);
    assert!(
        inventory
            .warnings
            .iter()
            .any(|warning| warning.starts_with("1 Asana task could not be read again")),
        "{:?}",
        inventory.warnings
    );
}

/// A team Asana sends without its name keeps its projects under it, titled
/// as untitled, and the gap is counted.
#[tokio::test(start_paused = true)]
async fn a_team_without_its_name_keeps_its_projects() {
    let (_, service) = support::connected(
        "asana",
        vec![
            support::ok(json!({"data": [{"gid": "1100", "name": "Acme"}], "next_page": null})),
            support::ok(json!({"data": [], "next_page": null})),
            support::ok(
                json!({"data": [{"gid": "1201", "name": "P", "team": {"gid": "1101"}}], "next_page": null}),
            ),
            support::ok(json!({"data": [], "next_page": null})),
        ],
    );
    let inventory = AsanaConnections::new(service)
        .inventory(&support::user(), "job", &|_, _| {})
        .await
        .unwrap();
    let groups: Vec<(&str, &str, Option<&str>)> = inventory
        .groups
        .iter()
        .map(|group| {
            (
                group.id.as_str(),
                group.title.as_str(),
                group.parent.as_ref().map(ObjectId::as_str),
            )
        })
        .collect();
    assert_eq!(
        groups,
        [
            ("1101", "Untitled Asana team", None),
            ("1201", "P", Some("1101")),
        ]
    );
    assert!(
        inventory.warnings.contains(
            &"1 Asana team came back without its name; its projects are under \"Untitled Asana team\"."
                .to_string()
        ),
        "{:?}",
        inventory.warnings
    );
}

fn empty_page() -> ApiResponse {
    support::ok(json!({"data": [], "next_page": null}))
}

/// A task whose subtask and comment reads both fail after it was listed is
/// one vanished task, not two.
#[tokio::test(start_paused = true)]
async fn a_vanished_task_is_counted_once() {
    let gone = || {
        support::answer(
            StatusCode::NOT_FOUND,
            json!({"errors": [{"message": "task: Unknown object: 1301"}]}),
        )
    };
    let (_, service) = support::connected(
        "asana",
        vec![
            support::ok(json!({"data": [{"gid": "1100", "name": "Acme"}], "next_page": null})),
            empty_page(),
            support::ok(
                json!({"data": [{"gid": "1201", "name": "P", "team": null}], "next_page": null}),
            ),
            support::ok(json!({"data": [json!({
                    "gid": "1301", "name": "1301", "completed": false, "notes": "",
                    "due_on": null, "due_at": null, "assignee": null, "parent": null,
                    "memberships": [], "tags": [], "custom_fields": [],
                    "dependencies": [], "num_subtasks": 1,
                })], "next_page": null})),
            gone(),
            gone(),
        ],
    );
    let inventory = AsanaConnections::new(service)
        .inventory(&support::user(), "job", &|_, _| {})
        .await
        .unwrap();
    assert!(
        inventory
            .warnings
            .iter()
            .any(|warning| warning.starts_with("1 Asana task could not be read again")),
        "{:?}",
        inventory.warnings
    );
}

/// A task listed under two projects has its subtasks read when any copy
/// says it has some, whichever copy came first.
#[tokio::test(start_paused = true)]
async fn any_copy_with_subtasks_has_them_read() {
    let (fake, service) = support::connected(
        "asana",
        vec![
            support::ok(json!({"data": [{"gid": "1100", "name": "Acme"}], "next_page": null})),
            empty_page(),
            support::ok(json!({"data": [
                {"gid": "1201", "name": "P", "team": null},
                {"gid": "1202", "name": "Q", "team": null},
            ], "next_page": null})),
            support::ok(json!({"data": [json!({
                    "gid": "1301", "name": "1301", "completed": false, "notes": "",
                    "due_on": null, "due_at": null, "assignee": null, "parent": null,
                    "memberships": [], "tags": [], "custom_fields": [],
                    "dependencies": [], "num_subtasks": 0,
                })], "next_page": null})),
            support::ok(json!({"data": [json!({
                    "gid": "1301", "name": "1301", "completed": false, "notes": "",
                    "due_on": null, "due_at": null, "assignee": null, "parent": null,
                    "memberships": [], "tags": [], "custom_fields": [],
                    "dependencies": [], "num_subtasks": 1,
                })], "next_page": null})),
            support::ok(json!({"data": [json!({
                    "gid": "1302", "name": "1302", "completed": false, "notes": "",
                    "due_on": null, "due_at": null, "assignee": null, "parent": null,
                    "memberships": [], "tags": [], "custom_fields": [],
                    "dependencies": [], "num_subtasks": 0,
                })], "next_page": null})),
            empty_page(),
            empty_page(),
        ],
    );
    let inventory = AsanaConnections::new(service)
        .inventory(&support::user(), "job", &|_, _| {})
        .await
        .unwrap();
    assert!(
        reads(&fake).contains(&"/api/1.0/tasks/1301/subtasks?".to_string()),
        "{:?}",
        reads(&fake)
    );
    let subtask = inventory
        .issues
        .iter()
        .find(|issue| issue.id == id("1302"))
        .expect("the subtask was read");
    assert_eq!(subtask.parent, Some(id("1301")));
}

/// A multi-homed task's home merges every copy's memberships, so it does not
/// depend on which copy came first.
#[tokio::test(start_paused = true)]
async fn a_multi_homed_task_merges_every_copys_memberships() {
    let (_, service) = support::connected(
        "asana",
        vec![
            support::ok(json!({"data": [{"gid": "1100", "name": "Acme"}], "next_page": null})),
            empty_page(),
            support::ok(json!({"data": [
                {"gid": "1200", "name": "O", "team": null},
                {"gid": "1201", "name": "P", "team": null},
                {"gid": "1202", "name": "Q", "team": null},
            ], "next_page": null})),
            empty_page(),
            support::ok(json!({"data": [json!({
                    "gid": "1301", "name": "1301", "completed": false, "notes": "",
                    "due_on": null, "due_at": null, "assignee": null, "parent": null,
                    "memberships": [], "tags": [], "custom_fields": [],
                    "dependencies": [], "num_subtasks": 0,
                })], "next_page": null})),
            support::ok(json!({"data": [json!({
                    "gid": "1301", "name": "1301", "completed": false, "notes": "",
                    "due_on": null, "due_at": null, "assignee": null, "parent": null,
                    "memberships": [ {"project": {"gid": "1200"}, "section": null}, {"project": {"gid": "1202"}, "section": null}, ], "tags": [], "custom_fields": [],
                    "dependencies": [], "num_subtasks": 0,
                })], "next_page": null})),
            empty_page(),
        ],
    );
    let inventory = AsanaConnections::new(service)
        .inventory(&support::user(), "job", &|_, _| {})
        .await
        .unwrap();
    assert_eq!(inventory.issues[0].group, Some(id("1200")));
}

/// Copies of a task that agree on its project but not on how much they say
/// about its section merge to the most complete section, in either order: a
/// copy that omits the section never hides one that names it.
#[tokio::test(start_paused = true)]
async fn a_named_section_survives_whichever_copy_comes_first() {
    let omitted = json!({
        "gid": "1301", "name": "1301", "completed": false, "notes": "",
        "due_on": null, "due_at": null, "assignee": null, "parent": null,
        "memberships": [{"project": {"gid": "1201"}}],
        "tags": [], "custom_fields": [], "dependencies": [], "num_subtasks": 0,
    });
    let named = json!({
        "gid": "1301", "name": "1301", "completed": false, "notes": "",
        "due_on": null, "due_at": null, "assignee": null, "parent": null,
        "memberships": [
            {"project": {"gid": "1201"}, "section": {"gid": "1501", "name": "In review"}},
        ],
        "tags": [], "custom_fields": [], "dependencies": [], "num_subtasks": 0,
    });
    for (first, second) in [(omitted.clone(), named.clone()), (named, omitted)] {
        let (_, service) = support::connected(
            "asana",
            vec![
                support::ok(json!({"data": [{"gid": "1100", "name": "Acme"}], "next_page": null})),
                empty_page(),
                support::ok(json!({"data": [
                    {"gid": "1201", "name": "P", "team": null},
                    {"gid": "1202", "name": "Q", "team": null},
                ], "next_page": null})),
                support::ok(json!({"data": [first], "next_page": null})),
                support::ok(json!({"data": [second], "next_page": null})),
                empty_page(),
            ],
        );
        let inventory = AsanaConnections::new(service)
            .inventory(&support::user(), "job", &|_, _| {})
            .await
            .unwrap();
        assert_eq!(inventory.issues[0].status, "In review");
        assert_eq!(inventory.issues[0].group, Some(id("1201")));
    }
}
