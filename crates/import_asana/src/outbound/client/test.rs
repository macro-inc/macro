use super::*;
use connectors::ApiResponse;
use connectors::fake::{FakeConnection, FakeConnectors};
use http::StatusCode;
#[path = "../../../../import_tracker/test_support.rs"]
mod support;

fn fixture(name: &str) -> ApiResponse {
    let body = match name {
        "workspaces" => include_str!("fixtures/workspaces.json"),
        "users" => include_str!("fixtures/users.json"),
        "projects_page1" => include_str!("fixtures/projects_page1.json"),
        "projects_page2" => include_str!("fixtures/projects_page2.json"),
        "tasks_1201" => include_str!("fixtures/tasks_1201.json"),
        "tasks_1202" => include_str!("fixtures/tasks_1202.json"),
        "subtasks_1301" => include_str!("fixtures/subtasks_1301.json"),
        "stories_1301" => include_str!("fixtures/stories_1301.json"),
        "stories_empty" => include_str!("fixtures/stories_empty.json"),
        other => panic!("no fixture {other}"),
    };
    ApiResponse {
        status: StatusCode::OK,
        headers: http::HeaderMap::new(),
        body: body.to_owned(),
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
        "https://app.asana.com/api/1.0/tasks?project=1201&limit=100&opt_fields=name%2Cnotes%2Ccompleted%2Cdue_on%2Cassignee%2Cparent%2Cmemberships.project%2Cmemberships.section.name%2Ctags.name%2Ccustom_fields.display_value%2Cdependencies%2Cnum_subtasks%2Cpermalink_url%2Cresource_subtype"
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
        "https://app.asana.com/api/1.0/tasks/1301/stories?resource_subtype=comment_added&limit=100&opt_fields=type%2Ctext%2Ccreated_at%2Ccreated_by.name"
    );
}

/// A whole workspace, read in order: users, both project pages, each
/// project's tasks, the subtasks of the one task that has some, then each
/// task's comments.
#[tokio::test(start_paused = true)]
async fn a_workspace_maps_into_the_tracker_inventory() {
    let (fake, service) = support::connected(
        "asana",
        [
            "workspaces",
            "users",
            "projects_page1",
            "projects_page2",
            "tasks_1201",
            "tasks_1202",
            "subtasks_1301",
            "stories_1301",
            "stories_empty",
            "stories_empty",
            "stories_empty",
            "stories_empty",
        ]
        .into_iter()
        .map(fixture)
        .collect(),
    );
    let inventory = AsanaConnections::new(service)
        .inventory(&support::user(), &|_, _| {})
        .await
        .unwrap();

    let urls: Vec<String> = fake.api_calls().into_iter().map(|call| call.url).collect();
    let workspace = id("1100");
    let next_projects = Some("eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.projects".to_string());
    let expected: Vec<String> = [
        AsanaRead::Workspaces { offset: None },
        AsanaRead::Users {
            workspace: workspace.clone(),
            offset: None,
        },
        AsanaRead::Projects {
            workspace: workspace.clone(),
            offset: None,
        },
        AsanaRead::Projects {
            workspace,
            offset: next_projects,
        },
        AsanaRead::Tasks {
            project: id("1201"),
            offset: None,
        },
        AsanaRead::Tasks {
            project: id("1202"),
            offset: None,
        },
        AsanaRead::Subtasks {
            task: id("1301"),
            offset: None,
        },
        AsanaRead::Stories {
            task: id("1301"),
            offset: None,
        },
        AsanaRead::Stories {
            task: id("1302"),
            offset: None,
        },
        AsanaRead::Stories {
            task: id("1303"),
            offset: None,
        },
        AsanaRead::Stories {
            task: id("1304"),
            offset: None,
        },
        AsanaRead::Stories {
            task: id("1305"),
            offset: None,
        },
    ]
    .iter()
    .map(AsanaRead::url)
    .collect();
    assert_eq!(urls, expected);
    assert!(
        fake.api_calls()
            .iter()
            .all(|call| call.method == Method::GET)
    );
    assert!(support::bodies(&fake).iter().all(Option::is_none));

    // The team and the workspace (for the project with no team) are groups.
    let groups: Vec<(&str, GroupKind, Option<&str>)> = inventory
        .groups
        .iter()
        .map(|group| {
            (
                group.id.as_str(),
                group.kind,
                group.parent.as_ref().map(ObjectId::as_str),
            )
        })
        .collect();
    assert_eq!(
        groups,
        vec![
            ("1101", GroupKind::Team, None),
            ("1201", GroupKind::Project, Some("1101")),
            ("1100", GroupKind::Team, None),
            ("1202", GroupKind::Project, Some("1100")),
        ]
    );
    assert_eq!(inventory.groups[1].title, "Website relaunch");
    assert_eq!(
        inventory.groups[1].description.as_deref(),
        Some("Ship the new site.")
    );
    assert_eq!(
        inventory.groups[1].url.as_deref(),
        Some("https://app.asana.com/0/1201/1201")
    );
    assert_eq!(inventory.groups[2].title, "Workspace");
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
    assert_eq!(copy.comments.len(), 1, "system stories are not comments");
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
            "Asana attachments, and tasks that are in no project, are not imported.",
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_repeated_offset_stops_the_read_instead_of_looping() {
    let page = serde_json::json!({
        "data": [{"gid": "1100", "name": "Acme"}],
        "next_page": {"offset": "same", "path": "/workspaces?offset=same", "uri": "https://app.asana.com/api/1.0/workspaces?offset=same"}
    });
    let (fake, service) =
        support::connected("asana", vec![support::ok(page.clone()), support::ok(page)]);
    let error = AsanaConnections::new(service)
        .inventory(&support::user(), &|_, _| {})
        .await
        .unwrap_err();
    assert!(
        matches!(&error, TrackerError::Decode(message) if message.contains("repeated")),
        "{error:?}"
    );
    assert_eq!(fake.api_calls().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_workspace_that_hides_its_members_still_imports() {
    let (_, service) = support::connected(
        "asana",
        vec![
            fixture("workspaces"),
            support::answer(
                StatusCode::FORBIDDEN,
                serde_json::json!({"errors":[{"message":"Forbidden"}]}),
            ),
            support::ok(serde_json::json!({"data": [], "next_page": null})),
        ],
    );
    let inventory = AsanaConnections::new(service)
        .inventory(&support::user(), &|_, _| {})
        .await
        .unwrap();
    assert!(inventory.users.is_empty());
    assert_eq!(
        inventory.warnings[0],
        "An Asana workspace does not allow listing its members; tasks assigned there are imported unassigned."
    );
}

#[tokio::test(start_paused = true)]
async fn an_unreadable_task_is_skipped_with_a_warning() {
    let (_, service) = support::connected(
        "asana",
        vec![
            fixture("workspaces"),
            support::ok(serde_json::json!({"data": [], "next_page": null})),
            support::ok(
                serde_json::json!({"data": [{"gid": "1201", "name": "P", "team": null}], "next_page": null}),
            ),
            support::ok(
                serde_json::json!({"data": [{"gid": "bad/gid", "name": "Broken"}], "next_page": null}),
            ),
        ],
    );
    let inventory = AsanaConnections::new(service)
        .inventory(&support::user(), &|_, _| {})
        .await
        .unwrap();
    assert!(inventory.issues.is_empty());
    assert!(
        inventory.warnings[0].starts_with("Skipped an unreadable Asana task"),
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
            .inventory(&user, &|_, _| {})
            .await,
        Err(TrackerError::NotConnected)
    ));

    let overlaid = FakeConnectors::new()
        .with_catalog_app("asana")
        .with_overlay("asana", "https://mcp.asana.com/mcp")
        .with_connection(&user, FakeConnection::app("asana"));
    assert!(matches!(
        AsanaConnections::new(Arc::new(overlaid.build()))
            .inventory(&user, &|_, _| {})
            .await,
        Err(TrackerError::NotConnected)
    ));
    assert!(overlaid.api_calls().is_empty());
}
