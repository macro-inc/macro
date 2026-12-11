use super::*;
use http::StatusCode;
use integrations_core::models::ApiResponse;
use serde_json::json;
use {integration_catalog::fake::FakeConnection, integration_catalog::fake::FakeConnectors};
#[path = "../../../import_tracker/test_support.rs"]
mod support;

fn fixture(name: &str) -> Value {
    let path = format!("{}/src/client/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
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
        .inventory(&support::user(), "job", &|_, _| {})
        .await;
    (fake, found)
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
            "https://api.clickup.com/api/v2/team/1234/space?archived=false",
            "https://api.clickup.com/api/v2/space/789/folder?archived=false",
            "https://api.clickup.com/api/v2/space/789/list?archived=false",
            "https://api.clickup.com/api/v2/folder/456/list?archived=false",
            "https://api.clickup.com/api/v2/list/124/task?page=2&archived=false&include_closed=true&subtasks=true&include_markdown_description=true",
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
        support::ok(json!({"lists": []})),
        support::ok(json!({"lists": []})),
        // Space 791: nothing in it.
        support::ok(json!({"folders": []})),
        support::ok(json!({"lists": []})),
        // List 124's one page, and task 9hx's comments.
        support::ok(fixture("SYNTHETIC_get_task_in_a_tasks_page.json")),
        support::ok(fixture("DOCS_get_task_comments.json")),
    ])
    .await;
    let found = found.unwrap();

    assert_eq!(
        urls(&fake),
        [
            "https://api.clickup.com/api/v2/team",
            "https://api.clickup.com/api/v2/team/1234/space?archived=false",
            "https://api.clickup.com/api/v2/space/790/folder?archived=false",
            "https://api.clickup.com/api/v2/folder/457/list?archived=false",
            "https://api.clickup.com/api/v2/folder/458/list?archived=false",
            "https://api.clickup.com/api/v2/space/790/list?archived=false",
            "https://api.clickup.com/api/v2/space/791/folder?archived=false",
            "https://api.clickup.com/api/v2/space/791/list?archived=false",
            "https://api.clickup.com/api/v2/list/124/task?page=0&archived=false&include_closed=true&subtasks=true&include_markdown_description=true",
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
    // 1508369194377 is 2017-10-18T23:26:34Z. Ten hours later is the 19th:
    // the day that instant is 4 a.m. or later in zones east of UTC+04:33.
    assert_eq!(issue.due_date.as_deref(), Some("2017-10-19"));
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

/// The reference's Get Tasks example: two tasks on a page that is not the
/// last, so the next page is read until one comes back empty.
#[tokio::test(start_paused = true)]
async fn the_references_get_tasks_page_reads_through_to_an_empty_page() {
    let (fake, found) = inventory(vec![
        support::ok(json!({"teams": [{"id": "1", "name": "Acme", "members": []}]})),
        support::ok(json!({"spaces": [{"id": "10", "name": "Engineering"}]})),
        support::ok(json!({"folders": []})),
        support::ok(json!({"lists": [{"id": "100", "name": "Backlog", "content": ""}]})),
        support::ok(fixture("DOCS_get_tasks.json")),
        support::ok(json!({"comments": []})),
        support::ok(json!({"comments": []})),
        support::ok(json!({"tasks": [], "last_page": true})),
    ])
    .await;
    let found = found.unwrap();

    assert_eq!(
        found
            .issues
            .iter()
            .map(|issue| (issue.id.as_str(), issue.status_category.as_str()))
            .collect::<Vec<_>>(),
        [("9hx", "custom"), ("9hz", "open")]
    );
    assert_eq!(
        urls(&fake).last().unwrap(),
        "https://api.clickup.com/api/v2/list/100/task?page=1&archived=false&include_closed=true&subtasks=true&include_markdown_description=true"
    );
}

/// The body falls back from Markdown to the description to the plain text,
/// and a bare assignee id or an assignee without an email takes the
/// Workspace member's email.
#[tokio::test(start_paused = true)]
async fn bodies_fall_back_to_plain_text_and_assignees_resolve_through_members() {
    let (_, found) = inventory(vec![
        support::ok(json!({"teams": [{"id": "1", "name": "Acme", "members": [
            {"user": {"id": 42, "username": "Ada", "email": "ada@example.com"}},
            {"user": {"id": 7, "username": "Ben", "email": "ben@example.com"}},
        ]}]})),
        support::ok(json!({"spaces": [{"id": "10", "name": "Engineering"}]})),
        support::ok(json!({"folders": []})),
        support::ok(json!({"lists": [{"id": "100", "name": "Backlog", "content": ""}]})),
        support::ok(json!({"last_page": true, "tasks": [
            {
                "id": "abc",
                "custom_id": "ENG-7",
                "name": "Plain text only",
                "text_content": "only the plain text",
                "status": {"status": "complete", "type": "closed"},
                "assignees": ["42"],
                "tags": ["urgent"],
                "parent": "def",
                "url": "https://app.clickup.com/t/abc",
            },
            {
                "id": "def",
                "name": "Markdown first",
                "description": "plain",
                "markdown_description": "**bold**",
                "text_content": "plain",
                "status": {"status": "doing", "type": "custom"},
                "assignees": [{"id": 7, "username": "Ben", "email": null}],
                "url": "https://app.clickup.com/t/def",
            },
            {
                "id": "ghi",
                "name": "Unknown member",
                "status": {"status": "review", "type": "archived_review"},
                "assignees": ["999"],
                "url": "https://app.clickup.com/t/ghi",
            },
        ]})),
        support::ok(json!({"comments": []})),
        support::ok(json!({"comments": []})),
        support::ok(json!({"comments": []})),
    ])
    .await;
    let found = found.unwrap();
    let issues = &found.issues;

    assert_eq!(issues[0].identifier, "ENG-7");
    assert_eq!(issues[0].description, "only the plain text");
    assert_eq!(issues[0].assignee_email.as_deref(), Some("ada@example.com"));
    assert_eq!(issues[0].status_category, "closed");
    assert_eq!(issues[0].labels, ["urgent"]);
    assert_eq!(issues[0].parent.as_ref().map(ObjectId::as_str), Some("def"));
    assert_eq!(issues[0].dates, None);

    assert_eq!(issues[1].description, "**bold**");
    assert_eq!(issues[1].assignee_email.as_deref(), Some("ben@example.com"));

    assert_eq!(issues[2].description, "");
    assert_eq!(issues[2].assignee_email, None);
    // A status type this build does not know keeps its label.
    assert_eq!(issues[2].status_category, "archived_review");
}

/// An untimed due date is 4 a.m. local for whoever set it. The date is the
/// same calendar day from UTC+14 to UTC-09:30.
#[tokio::test(start_paused = true)]
async fn an_untimed_due_date_keeps_its_calendar_day_east_and_west() {
    let (_, found) = inventory(vec![
        support::ok(json!({"teams": [{"id": "1", "name": "Acme", "members": []}]})),
        support::ok(json!({"spaces": [{"id": "10", "name": "Engineering"}]})),
        support::ok(json!({"folders": []})),
        support::ok(json!({"lists": [{"id": "100", "name": "Backlog", "content": ""}]})),
        support::ok(json!({"last_page": true, "tasks": [
            // 2024-03-10 04:00 at UTC+14 is 2024-03-09T14:00:00Z.
            {"id": "kiritimati", "name": "East", "status": {"status": "open", "type": "open"},
             "due_date": "1709992800000", "url": "https://app.clickup.com/t/kiritimati"},
            // 2024-03-10 04:00 at UTC+05:30 is 2024-03-09T22:30:00Z.
            {"id": "kolkata", "name": "East of +4", "status": {"status": "open", "type": "open"},
             "due_date": "1710023400000", "url": "https://app.clickup.com/t/kolkata"},
            // 2024-03-10 04:00 at UTC-09:00 is 2024-03-10T13:00:00Z.
            {"id": "anchorage", "name": "West", "status": {"status": "open", "type": "open"},
             "due_date": "1710075600000", "url": "https://app.clickup.com/t/anchorage"},
        ]})),
        support::ok(json!({"comments": []})),
        support::ok(json!({"comments": []})),
        support::ok(json!({"comments": []})),
    ])
    .await;

    assert_eq!(
        found
            .unwrap()
            .issues
            .iter()
            .map(|issue| issue.due_date.as_deref())
            .collect::<Vec<_>>(),
        [Some("2024-03-10"), Some("2024-03-10"), Some("2024-03-10")]
    );
}

/// Tasks are read page by page from 0 until a page comes back empty, each
/// task's comments after it.
#[tokio::test(start_paused = true)]
async fn task_pages_continue_until_an_empty_page() {
    let (fake, found) = inventory(vec![
        support::ok(json!({"teams": [{"id": "1", "name": "Acme", "members": []}]})),
        support::ok(json!({"spaces": [{"id": "10", "name": "Engineering"}]})),
        support::ok(json!({"folders": []})),
        support::ok(json!({"lists": [{"id": "100", "name": "Backlog", "content": ""}]})),
        support::ok(json!({"last_page": false, "tasks": [
            {"id": "a", "name": "Task a", "status": {"status": "to do", "type": "open"},
             "url": "https://app.clickup.com/t/a"},
        ]})),
        support::ok(json!({"comments": []})),
        support::ok(json!({"last_page": false, "tasks": [
            {"id": "b", "name": "Task b", "status": {"status": "to do", "type": "open"},
             "url": "https://app.clickup.com/t/b"},
        ]})),
        support::ok(json!({"comments": []})),
        support::ok(json!({"last_page": false, "tasks": []})),
    ])
    .await;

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
            "https://api.clickup.com/api/v2/list/100/task?page=0&archived=false&include_closed=true&subtasks=true&include_markdown_description=true",
            "https://api.clickup.com/api/v2/task/a/comment",
            "https://api.clickup.com/api/v2/list/100/task?page=1&archived=false&include_closed=true&subtasks=true&include_markdown_description=true",
            "https://api.clickup.com/api/v2/task/b/comment",
            "https://api.clickup.com/api/v2/list/100/task?page=2&archived=false&include_closed=true&subtasks=true&include_markdown_description=true",
        ]
    );
}

/// A page that only repeats tasks already read fails the read instead of
/// looping on a provider that ignores `page`.
#[tokio::test(start_paused = true)]
async fn a_repeated_task_page_fails() {
    let (_, found) = inventory(vec![
        support::ok(json!({"teams": [{"id": "1", "name": "Acme", "members": []}]})),
        support::ok(json!({"spaces": [{"id": "10", "name": "Engineering"}]})),
        support::ok(json!({"folders": []})),
        support::ok(json!({"lists": [{"id": "100", "name": "Backlog", "content": ""}]})),
        support::ok(json!({"last_page": false, "tasks": [
            {"id": "a", "name": "Task a", "status": {"status": "to do", "type": "open"},
             "url": "https://app.clickup.com/t/a"},
        ]})),
        support::ok(json!({"comments": []})),
        // The same row again, now unreadable: its id still identifies it.
        support::ok(json!({"last_page": false, "tasks": [{"id": "a"}]})),
    ])
    .await;

    assert!(
        matches!(
            &found,
            Err(TrackerError::Decode("ClickUp repeated a page of tasks"))
        ),
        "{found:?}"
    );
}

/// A page of rows without readable ids cannot be told apart from a repeat,
/// and a page that is not the last must list its tasks: both fail at once.
#[tokio::test(start_paused = true)]
async fn task_pages_that_cannot_be_followed_fail() {
    for (page, reason) in [
        (
            json!({"last_page": false, "tasks": [{"name": "no id"}]}),
            "a ClickUp Get Tasks page with no readable task ids",
        ),
        (
            json!({"last_page": false}),
            "a ClickUp Get Tasks page without tasks that is not the last",
        ),
    ] {
        let (_, found) = inventory(vec![
            support::ok(json!({"teams": [{"id": "1", "name": "Acme", "members": []}]})),
            support::ok(json!({"spaces": [{"id": "10", "name": "Engineering"}]})),
            support::ok(json!({"folders": []})),
            support::ok(json!({"lists": [{"id": "100", "name": "Backlog", "content": ""}]})),
            support::ok(page),
        ])
        .await;
        assert!(
            matches!(&found, Err(TrackerError::Decode(found)) if *found == reason),
            "{found:?}"
        );
    }
}

/// A full page of 25 comments asks for the next from its last row's date
/// and id, even when that row cannot be read as a comment; a shorter page
/// ends it. Comments are kept oldest first.
#[tokio::test(start_paused = true)]
async fn comment_pages_follow_the_last_row() {
    let (fake, found) = inventory(vec![
        support::ok(json!({"teams": [{"id": "1", "name": "Acme", "members": []}]})),
        support::ok(json!({"spaces": [{"id": "10", "name": "Engineering"}]})),
        support::ok(json!({"folders": []})),
        support::ok(json!({"lists": [{"id": "100", "name": "Backlog", "content": ""}]})),
        support::ok(json!({"last_page": true, "tasks": [
            {"id": "a", "name": "Task a", "status": {"status": "to do", "type": "open"},
             "url": "https://app.clickup.com/t/a"},
        ]})),
        support::ok(fixture("SYNTHETIC_full_comment_page_unreadable_last.json")),
        support::ok(json!({"comments": [
            {"id": "c25", "comment_text": "comment 25", "user": {"id": 1, "username": "Ada"}, "date": "1975"},
        ]})),
    ])
    .await;
    let found = found.unwrap();
    let issue = &found.issues[0];

    assert_eq!(
        urls(&fake).last().unwrap(),
        "https://api.clickup.com/api/v2/task/a/comment?start=1976&start_id=c24"
    );
    assert_eq!(issue.comments.len(), 25);
    assert_eq!(issue.comments[0].id.as_str(), "c25");
    assert_eq!(issue.comments[24].id.as_str(), "c0");
    assert_eq!(
        found.warnings,
        ["Skipped a comment ClickUp sent in an unreadable shape."]
    );
}

/// A comment page that hands back the same cursor fails the read.
#[tokio::test(start_paused = true)]
async fn a_repeated_comment_cursor_fails() {
    let (_, found) = inventory(vec![
        support::ok(json!({"teams": [{"id": "1", "name": "Acme", "members": []}]})),
        support::ok(json!({"spaces": [{"id": "10", "name": "Engineering"}]})),
        support::ok(json!({"folders": []})),
        support::ok(json!({"lists": [{"id": "100", "name": "Backlog", "content": ""}]})),
        support::ok(json!({"last_page": true, "tasks": [
            {"id": "a", "name": "Task a", "status": {"status": "to do", "type": "open"},
             "url": "https://app.clickup.com/t/a"},
        ]})),
        support::ok(fixture("SYNTHETIC_full_comment_page_unreadable_last.json")),
        support::ok(fixture("SYNTHETIC_full_comment_page_unreadable_last.json")),
    ])
    .await;

    assert!(
        matches!(
            &found,
            Err(TrackerError::Decode(
                "ClickUp repeated a page of task comments"
            ))
        ),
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
        json!({"err": "Rate limit reached", "ECODE": "APP_002"}),
    );
    limited
        .headers
        .insert("x-ratelimit-remaining", "0".parse().unwrap());
    limited
        .headers
        .insert("x-ratelimit-reset", reset.to_string().parse().unwrap());
    let started = tokio::time::Instant::now();
    let (fake, found) = inventory(vec![
        support::ok(json!({"teams": [{"id": "1", "name": "Acme", "members": []}]})),
        support::ok(json!({"spaces": [{"id": "10", "name": "Engineering"}]})),
        limited,
        support::ok(json!({"folders": []})),
        support::ok(json!({"lists": [{"id": "100", "name": "Backlog", "content": ""}]})),
        support::ok(json!({"tasks": [], "last_page": true})),
    ])
    .await;

    assert!(found.is_ok(), "{found:?}");
    let calls = urls(&fake);
    assert_eq!(calls[2], calls[3], "the limited read is sent again");
    assert!(tokio::time::Instant::now() - started >= Duration::from_secs(28));
}

/// A refusal keeps only the reason its documented `ECODE` gives; a code
/// that appears only in the message is not read.
#[tokio::test(start_paused = true)]
async fn refusals_are_classified_by_their_error_code() {
    for (body, reason) in [
        (
            json!({"err": "Token invalid", "ECODE": "OAUTH_025"}),
            ForbiddenReason::AccessRevoked,
        ),
        (
            json!({"err": "Team not authorized", "ECODE": "OAUTH_027"}),
            ForbiddenReason::WorkspaceNotAuthorized,
        ),
        (
            json!({"err": "Team not authorized", "ECODE": "OAUTH_045"}),
            ForbiddenReason::WorkspaceNotAuthorized,
        ),
        (
            json!({"err": "Mentions OAUTH_025 in the text", "ECODE": "ITEM_015"}),
            ForbiddenReason::Other,
        ),
        (json!({"err": "No code"}), ForbiddenReason::Other),
    ] {
        let (_, found) = inventory(vec![support::answer(StatusCode::UNAUTHORIZED, body)]).await;
        assert!(
            matches!(found, Err(TrackerError::Forbidden { status: 401, reason: found }) if found == reason),
            "{reason:?}"
        );
    }
}

/// An unreadable member or task is skipped with a warning that quotes none
/// of its content; the rest of its Workspace is still read.
#[tokio::test(start_paused = true)]
async fn unreadable_items_are_skipped_with_a_warning() {
    let (_, found) = inventory(vec![
        support::ok(json!({"teams": [{"id": "1", "name": "Acme", "members": [
            {"user": {"id": "Secret member", "username": "Secret member"}},
            {"user": {"id": 7, "username": "Ben", "email": "ben@example.com"}},
        ]}]})),
        support::ok(json!({"spaces": [{"id": "10", "name": "Engineering"}]})),
        support::ok(json!({"folders": []})),
        support::ok(json!({"lists": [{"id": "100", "name": "Backlog", "content": ""}]})),
        support::ok(json!({"last_page": true, "tasks": [
            {"id": "x", "name": "Secret plans"},
            {"id": "a", "name": "Task a", "status": {"status": "to do", "type": "open"},
             "url": "https://app.clickup.com/t/a"},
        ]})),
        support::ok(json!({"comments": []})),
    ])
    .await;
    let found = found.unwrap();

    assert_eq!(found.users.len(), 1);
    assert_eq!(found.issues.len(), 1);
    assert_eq!(
        found.warnings,
        [
            "Skipped a Workspace member ClickUp sent in an unreadable shape.",
            "Skipped a task ClickUp sent in an unreadable shape.",
        ]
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
            .inventory(&user, "job", &|_, _| {})
            .await,
        Err(TrackerError::NotConnected)
    ));

    // An overlaid ClickUp (its native MCP server) gives no API.
    let overlaid = FakeConnectors::new()
        .with_overlay("clickup", "https://mcp.clickup.com/mcp")
        .with_connection(&user, FakeConnection::app("clickup"));
    assert!(matches!(
        ClickupConnections::new(Arc::new(overlaid.build()))
            .inventory(&user, "job", &|_, _| {})
            .await,
        Err(TrackerError::NotConnected)
    ));
}

/// A page whose rows never decode, repeated from the first page on, is a
/// repeat too: the walk fails instead of reading the same page forever.
#[tokio::test(start_paused = true)]
async fn a_repeated_page_of_unreadable_tasks_fails() {
    let (_, found) = inventory(vec![
        support::ok(json!({"teams": [{"id": "1", "name": "Acme", "members": []}]})),
        support::ok(json!({"spaces": [{"id": "10", "name": "Engineering"}]})),
        support::ok(json!({"folders": []})),
        support::ok(json!({"lists": [{"id": "100", "name": "Backlog", "content": ""}]})),
        support::ok(json!({"last_page": false, "tasks": [{"id": "a"}]})),
        support::ok(json!({"last_page": false, "tasks": [{"id": "a"}]})),
    ])
    .await;

    assert!(
        matches!(
            &found,
            Err(TrackerError::Decode("ClickUp repeated a page of tasks"))
        ),
        "{found:?}"
    );
}

/// The due date follows the documented rule whatever the source meant: a
/// deadline timed 18:00 UTC lands on the next day, 4 a.m. at UTC-09:30 on
/// its own day and 4 a.m. at UTC-10:00 a day late. The exact instant is kept
/// beside it. A due time too far out for a calendar day is left out, with
/// one warning, and the task is kept.
#[tokio::test(start_paused = true)]
async fn due_dates_follow_the_documented_rule_and_keep_their_instant() {
    let (_, found) = inventory(vec![
        support::ok(json!({"teams": [{"id": "1", "name": "Acme", "members": []}]})),
        support::ok(json!({"spaces": [{"id": "10", "name": "Engineering"}]})),
        support::ok(json!({"folders": []})),
        support::ok(json!({"lists": [{"id": "100", "name": "Backlog", "content": ""}]})),
        support::ok(json!({"last_page": true, "tasks": [
            // 2024-03-10T18:00:00Z, a deadline with a time.
            {"id": "timed", "name": "Timed", "status": {"status": "open", "type": "open"},
             "due_date": "1710093600000", "url": "https://app.clickup.com/t/timed"},
            // 2024-03-10 04:00 at UTC-09:30 is 2024-03-10T13:30:00Z.
            {"id": "marquesas", "name": "UTC-09:30", "status": {"status": "open", "type": "open"},
             "due_date": "1710077400000", "url": "https://app.clickup.com/t/marquesas"},
            // 2024-03-10 04:00 at UTC-10:00 is 2024-03-10T14:00:00Z.
            {"id": "honolulu", "name": "UTC-10", "status": {"status": "open", "type": "open"},
             "due_date": "1710079200000", "url": "https://app.clickup.com/t/honolulu"},
            // The latest instant chrono represents: no day ten hours later.
            {"id": "far", "name": "Far", "status": {"status": "open", "type": "open"},
             "due_date": "8210266876799999", "url": "https://app.clickup.com/t/far"},
            {"id": "farther", "name": "Farther", "status": {"status": "open", "type": "open"},
             "due_date": "8210266876799999", "url": "https://app.clickup.com/t/farther"},
        ]})),
        support::ok(json!({"comments": []})),
        support::ok(json!({"comments": []})),
        support::ok(json!({"comments": []})),
        support::ok(json!({"comments": []})),
        support::ok(json!({"comments": []})),
    ])
    .await;
    let found = found.unwrap();

    assert_eq!(
        found
            .issues
            .iter()
            .map(|issue| (
                issue.id.as_str(),
                issue.due_date.as_deref(),
                issue.due_at.map(|at| at.timestamp_millis())
            ))
            .collect::<Vec<_>>(),
        [
            ("timed", Some("2024-03-11"), Some(1710093600000)),
            ("marquesas", Some("2024-03-10"), Some(1710077400000)),
            ("honolulu", Some("2024-03-11"), Some(1710079200000)),
            ("far", None, Some(8210266876799999)),
            ("farther", None, Some(8210266876799999)),
        ]
    );
    assert_eq!(
        found.warnings,
        ["Omitted a ClickUp due date too far in the future to place on a calendar day."]
    );
}

/// A response that is valid JSON of the wrong shape fails with the read's
/// name, never the value it carried.
#[tokio::test(start_paused = true)]
async fn a_wrongly_shaped_response_names_the_read_not_its_values() {
    let (_, found) = inventory(vec![
        support::ok(json!({"teams": [{"id": "1", "name": "Acme", "members": []}]})),
        support::ok(json!({"spaces": "sensitive space name"})),
    ])
    .await;
    let error = found.unwrap_err();

    assert!(
        matches!(
            error,
            TrackerError::Decode("a ClickUp Get Spaces response with an unexpected shape")
        ),
        "{error:?}"
    );
    assert!(!format!("{error} {error:?}").contains("sensitive"));
}
