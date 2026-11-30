use super::*;
use connectors::ApiResponse;
use connectors::fake::{FakeConnection, FakeConnectors};
use http::StatusCode;
use serde_json::json;
#[path = "../../../../import_tracker/test_support.rs"]
mod support;

fn fixture(name: &str) -> Value {
    let path = format!(
        "{}/src/outbound/client/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn id(value: &str) -> ObjectId {
    ObjectId::parse(value).unwrap()
}

fn urls(fake: &FakeConnectors) -> Vec<String> {
    fake.api_calls().into_iter().map(|call| call.url).collect()
}

async fn inventory(
    responses: Vec<ApiResponse>,
) -> (FakeConnectors, Result<Inventory, TrackerError>) {
    let (fake, service) = support::connected("clickup", responses);
    let found = ClickupConnections::new(service)
        .inventory(&support::user(), &|_, _| {})
        .await;
    (fake, found)
}

/// One Workspace with one Space whose only List is folderless.
fn one_list() -> Vec<ApiResponse> {
    vec![
        support::ok(json!({"teams":[{"id":"1","name":"Acme","members":[]}]})),
        support::ok(json!({"spaces":[{"id":"10","name":"Engineering"}]})),
        support::ok(json!({"folders":[]})),
        support::ok(json!({"lists":[{"id":"100","name":"Backlog","content":""}]})),
    ]
}

fn task(id: &str) -> Value {
    json!({
        "id": id,
        "name": format!("Task {id}"),
        "status": {"status": "to do", "type": "open"},
        "url": format!("https://app.clickup.com/t/{id}"),
    })
}

/// Every ClickUp read is a GET with no body, at the reference's exact path.
#[test]
fn every_request_only_reads() {
    let reads = [
        ClickupRead::Workspaces,
        ClickupRead::Spaces {
            workspace: id("1234"),
        },
        ClickupRead::Folders { space: id("789") },
        ClickupRead::FolderlessLists { space: id("789") },
        ClickupRead::Lists { folder: id("456") },
        ClickupRead::Tasks {
            list: id("124"),
            page: 2,
        },
        ClickupRead::Comments {
            task: id("9hx"),
            after: None,
        },
        ClickupRead::Comments {
            task: id("9hx"),
            after: Some(CommentCursor {
                date: 1568036964079,
                id: id("458"),
            }),
        },
    ];
    let mut seen = Vec::new();
    for read in reads {
        assert_eq!(read.method(), Method::GET);
        // Exhaustive: a new read must be classified here before it compiles.
        match read {
            ClickupRead::Workspaces
            | ClickupRead::Spaces { .. }
            | ClickupRead::Folders { .. }
            | ClickupRead::FolderlessLists { .. }
            | ClickupRead::Lists { .. }
            | ClickupRead::Tasks { .. }
            | ClickupRead::Comments { .. } => seen.push(read.url()),
        }
    }
    assert_eq!(
        seen,
        [
            "https://api.clickup.com/api/v2/team",
            "https://api.clickup.com/api/v2/team/1234/space",
            "https://api.clickup.com/api/v2/space/789/folder",
            "https://api.clickup.com/api/v2/space/789/list",
            "https://api.clickup.com/api/v2/folder/456/list",
            "https://api.clickup.com/api/v2/list/124/task?page=2&include_closed=true&subtasks=true&include_markdown_description=true",
            "https://api.clickup.com/api/v2/task/9hx/comment",
            "https://api.clickup.com/api/v2/task/9hx/comment?start=1568036964079&start_id=458",
        ]
    );
}

/// The reference's own examples read end to end: a Workspace, two Spaces, a
/// Folder with a subfolder, a List, a task and its comment.
#[tokio::test(start_paused = true)]
async fn the_references_examples_become_groups_and_a_task() {
    let (fake, found) = inventory(vec![
        support::ok(fixture("DOCS_get_authorized_workspaces.json")),
        support::ok(fixture("DOCS_get_spaces.json")),
        // Space 790: Folder 457 and its subfolder 458.
        support::ok(fixture("DOCS_get_folders.json")),
        support::ok(fixture("DOCS_get_folderless_lists.json")),
        support::ok(json!({"lists":[]})),
        support::ok(json!({"lists":[]})),
        // Space 791: nothing in it.
        support::ok(json!({"folders":[]})),
        support::ok(json!({"lists":[]})),
        // List 124's one page, and task 9hx's comments.
        support::ok(fixture("DOCS_get_task_in_a_tasks_page.json")),
        support::ok(fixture("DOCS_get_task_comments.json")),
    ])
    .await;
    let found = found.unwrap();

    assert_eq!(
        urls(&fake),
        [
            "https://api.clickup.com/api/v2/team",
            "https://api.clickup.com/api/v2/team/1234/space",
            "https://api.clickup.com/api/v2/space/790/folder",
            "https://api.clickup.com/api/v2/folder/457/list",
            "https://api.clickup.com/api/v2/folder/458/list",
            "https://api.clickup.com/api/v2/space/790/list",
            "https://api.clickup.com/api/v2/space/791/folder",
            "https://api.clickup.com/api/v2/space/791/list",
            "https://api.clickup.com/api/v2/list/124/task?page=0&include_closed=true&subtasks=true&include_markdown_description=true",
            "https://api.clickup.com/api/v2/task/9hx/comment",
        ]
    );
    assert!(support::bodies(&fake).iter().all(Option::is_none));
    assert_eq!(
        found
            .groups
            .iter()
            .map(|group| (
                group.id.as_str(),
                group.kind,
                group.parent.as_ref().map(ObjectId::as_str)
            ))
            .collect::<Vec<_>>(),
        [
            ("workspace:1234", GroupKind::Workspace, None),
            ("space:790", GroupKind::Space, Some("workspace:1234")),
            ("folder:457", GroupKind::Folder, Some("space:790")),
            ("list:124", GroupKind::List, Some("folder:457")),
            ("folder:458", GroupKind::Folder, Some("folder:457")),
            ("space:791", GroupKind::Space, Some("workspace:1234")),
        ]
    );
    assert_eq!(
        found.groups[3].description.as_deref(),
        Some("Updated List Content")
    );

    // The Workspace example's member has no email.
    assert_eq!(found.users.len(), 1);
    assert_eq!(found.users[0].id.as_str(), "123");
    assert_eq!(found.users[0].name, "John Doe");
    assert_eq!(found.users[0].email, None);

    assert_eq!(found.issues.len(), 1);
    let issue = &found.issues[0];
    assert_eq!(issue.id.as_str(), "9hx");
    assert_eq!(issue.identifier, "9hx");
    assert_eq!(issue.title, "Fix login bug");
    assert_eq!(
        issue.description,
        "Users are unable to log in when SSO is enabled."
    );
    assert_eq!(issue.status, "in progress");
    assert_eq!(issue.status_category, "custom");
    assert_eq!(issue.priority.as_deref(), Some("normal"));
    assert_eq!(issue.assignee_email.as_deref(), Some("user@example.com"));
    assert_eq!(issue.due_date.as_deref(), Some("2017-10-18"));
    assert_eq!(issue.labels, ["bug"]);
    assert_eq!(issue.estimate, Some(3.0));
    assert_eq!(issue.parent, None);
    assert_eq!(issue.group.as_ref().map(ObjectId::as_str), Some("list:124"));
    assert_eq!(issue.url, "https://app.clickup.com/t/9hx");
    let dates = issue.dates.unwrap();
    assert_eq!(dates.created.timestamp_millis(), 1567780450202);
    assert_eq!(dates.updated.timestamp_millis(), 1567780450202);
    assert_eq!(issue.comments.len(), 1);
    assert_eq!(issue.comments[0].id.as_str(), "458");
    assert_eq!(issue.comments[0].author, "John Doe");
    assert_eq!(issue.comments[0].body, "Task comment content");
    assert_eq!(
        issue.comments[0].created_at.as_deref(),
        Some("2019-09-09T13:49:24.079+00:00")
    );
    assert!(found.warnings.is_empty(), "{:?}", found.warnings);
}

/// Markdown descriptions win over plain ones; Get Tasks' string assignees
/// and tags are read too; a subtask keeps its parent and a custom id is the
/// identifier.
#[tokio::test(start_paused = true)]
async fn markdown_subtasks_and_get_tasks_string_shapes() {
    let mut responses = one_list();
    responses.extend([
        support::ok(json!({"last_page": true, "tasks": [
            {
                "id": "abc",
                "custom_id": "ENG-7",
                "name": "Child",
                "description": "plain",
                "markdown_description": "**bold**",
                "status": {"status": "complete", "type": "closed"},
                "assignees": ["42", {"id": 7, "username": "Ben", "email": "ben@example.com"}],
                "tags": ["urgent"],
                "parent": "def",
                "priority": null,
                "due_date": null,
                "url": "https://app.clickup.com/t/abc",
            },
        ]})),
        support::ok(json!({"comments": []})),
    ]);
    let (_, found) = inventory(responses).await;
    let issue = &found.unwrap().issues[0];

    assert_eq!(issue.identifier, "ENG-7");
    assert_eq!(issue.description, "**bold**");
    assert_eq!(issue.status_category, "closed");
    assert_eq!(issue.assignee_email.as_deref(), Some("ben@example.com"));
    assert_eq!(issue.labels, ["urgent"]);
    assert_eq!(issue.parent.as_ref().map(ObjectId::as_str), Some("def"));
    assert_eq!(issue.priority, None);
    assert_eq!(issue.due_date, None);
    assert_eq!(issue.dates, None);
}

/// Tasks are read page by page from 0 until a page comes back empty, each
/// task's comments after it.
#[tokio::test(start_paused = true)]
async fn task_pages_continue_until_an_empty_page() {
    let mut responses = one_list();
    responses.extend([
        support::ok(json!({"tasks": [task("a")], "last_page": false})),
        support::ok(json!({"comments": []})),
        support::ok(json!({"tasks": [task("b")], "last_page": false})),
        support::ok(json!({"comments": []})),
        support::ok(json!({"tasks": [], "last_page": false})),
    ]);
    let (fake, found) = inventory(responses).await;

    assert_eq!(
        found
            .unwrap()
            .issues
            .iter()
            .map(|issue| issue.id.as_str().to_owned())
            .collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert_eq!(
        urls(&fake)[4..],
        [
            "https://api.clickup.com/api/v2/list/100/task?page=0&include_closed=true&subtasks=true&include_markdown_description=true",
            "https://api.clickup.com/api/v2/task/a/comment",
            "https://api.clickup.com/api/v2/list/100/task?page=1&include_closed=true&subtasks=true&include_markdown_description=true",
            "https://api.clickup.com/api/v2/task/b/comment",
            "https://api.clickup.com/api/v2/list/100/task?page=2&include_closed=true&subtasks=true&include_markdown_description=true",
        ]
    );
}

/// A page that only repeats tasks already read fails the read instead of
/// looping on a provider that ignores `page`.
#[tokio::test(start_paused = true)]
async fn a_repeated_task_page_fails() {
    let mut responses = one_list();
    responses.extend([
        support::ok(json!({"tasks": [task("a")], "last_page": false})),
        support::ok(json!({"comments": []})),
        support::ok(json!({"tasks": [task("a")], "last_page": false})),
    ]);
    let (_, found) = inventory(responses).await;

    assert!(
        matches!(&found, Err(TrackerError::Decode(message)) if message.contains("repeated a page of tasks")),
        "{found:?}"
    );
}

fn comments(from: u64, count: u64) -> Value {
    json!({"comments": (0..count).map(|offset| json!({
        "id": format!("c{}", from + offset),
        "comment_text": format!("comment {}", from + offset),
        "user": {"id": 1, "username": "Ada"},
        // Newest first.
        "date": (2_000 - from - offset).to_string(),
    })).collect::<Vec<_>>()})
}

/// A full page of 25 comments asks for the next from its last comment's
/// date and id; a shorter page ends it. Comments are kept oldest first.
#[tokio::test(start_paused = true)]
async fn comment_pages_follow_the_last_comment() {
    let mut responses = one_list();
    responses.extend([
        support::ok(json!({"tasks": [task("a")], "last_page": true})),
        support::ok(comments(0, 25)),
        support::ok(comments(25, 2)),
    ]);
    let (fake, found) = inventory(responses).await;
    let issue = &found.unwrap().issues[0];

    assert_eq!(
        urls(&fake).last().unwrap(),
        "https://api.clickup.com/api/v2/task/a/comment?start=1976&start_id=c24"
    );
    assert_eq!(issue.comments.len(), 27);
    assert_eq!(issue.comments[0].id.as_str(), "c26");
    assert_eq!(issue.comments[26].id.as_str(), "c0");
}

/// A comment page that hands back the same cursor fails the read.
#[tokio::test(start_paused = true)]
async fn a_repeated_comment_cursor_fails() {
    let mut responses = one_list();
    responses.extend([
        support::ok(json!({"tasks": [task("a")], "last_page": true})),
        support::ok(comments(0, 25)),
        support::ok(comments(0, 25)),
    ]);
    let (_, found) = inventory(responses).await;

    assert!(
        matches!(&found, Err(TrackerError::Decode(message)) if message.contains("repeated a page of task comments")),
        "{found:?}"
    );
}

/// A 429 holds the account until `X-RateLimit-Reset` (Unix seconds), then
/// the same read is retried and the walk goes on.
#[tokio::test(start_paused = true)]
async fn a_rate_limit_waits_for_the_reset_and_retries() {
    let reset = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 30;
    let mut limited = support::answer(
        StatusCode::TOO_MANY_REQUESTS,
        json!({"err": "Rate limit reached"}),
    );
    limited
        .headers
        .insert("x-ratelimit-remaining", "0".parse().unwrap());
    limited
        .headers
        .insert("x-ratelimit-reset", reset.to_string().parse().unwrap());
    let mut responses = one_list();
    responses.insert(2, limited);
    responses.push(support::ok(json!({"tasks": [], "last_page": true})));
    let started = tokio::time::Instant::now();
    let (fake, found) = inventory(responses).await;

    assert!(found.is_ok(), "{found:?}");
    let calls = urls(&fake);
    assert_eq!(calls[2], calls[3], "the limited read is sent again");
    assert!(tokio::time::Instant::now() - started >= Duration::from_secs(28));
}

/// A refusal keeps only the reason ClickUp's documented code gives.
#[tokio::test(start_paused = true)]
async fn refusals_are_classified_by_documented_code() {
    for (body, reason) in [
        (
            json!({"err": "Token invalid", "ECODE": "OAUTH_025"}),
            ForbiddenReason::AccessRevoked,
        ),
        (
            json!({"err": "Team not authorized", "ECODE": "OAUTH_027"}),
            ForbiddenReason::WorkspaceNotAuthorized,
        ),
        (json!({"err": "Nope"}), ForbiddenReason::Other),
    ] {
        let (_, found) = inventory(vec![support::answer(StatusCode::UNAUTHORIZED, body)]).await;
        assert!(
            matches!(found, Err(TrackerError::Forbidden { status: 401, reason: found }) if found == reason),
            "{reason:?}"
        );
    }
}

/// A Workspace or task ClickUp sends in an unreadable shape is skipped with
/// a warning that quotes none of its content.
#[tokio::test(start_paused = true)]
async fn unreadable_items_are_skipped_with_a_warning() {
    let mut responses = one_list();
    responses.extend([
        support::ok(
            json!({"tasks": [{"id": "x", "name": "Secret plans"}, task("a")], "last_page": true}),
        ),
        support::ok(json!({"comments": []})),
    ]);
    let (_, found) = inventory(responses).await;
    let found = found.unwrap();

    assert_eq!(found.issues.len(), 1);
    assert_eq!(
        found.warnings,
        ["Skipped a task ClickUp sent in an unreadable shape."]
    );
}

/// The importer reads ClickUp only through a connection that provides its
/// API.
#[tokio::test(start_paused = true)]
async fn an_inventory_needs_a_connection_with_api_access() {
    let user = support::user();
    let disabled =
        FakeConnectors::new().with_connection(&user, FakeConnection::app("clickup").disabled());
    assert!(matches!(
        ClickupConnections::new(Arc::new(disabled.build()))
            .inventory(&user, &|_, _| {})
            .await,
        Err(TrackerError::NotConnected)
    ));

    // An overlaid ClickUp (its native MCP server) gives no API.
    let overlaid = FakeConnectors::new()
        .with_overlay("clickup", "https://mcp.clickup.com/mcp")
        .with_connection(&user, FakeConnection::app("clickup"));
    assert!(matches!(
        ClickupConnections::new(Arc::new(overlaid.build()))
            .inventory(&user, &|_, _| {})
            .await,
        Err(TrackerError::NotConnected)
    ));
}
