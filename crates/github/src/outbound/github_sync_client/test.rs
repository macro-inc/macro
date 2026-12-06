use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;
use std::time::Duration;

use super::*;

struct MockResponse {
    status: &'static str,
    body: String,
}

impl MockResponse {
    fn json(body: serde_json::Value) -> Self {
        Self {
            status: "200 OK",
            body: body.to_string(),
        }
    }
}

struct MockServer {
    base_url: String,
    requests: Receiver<String>,
    handle: JoinHandle<()>,
}

impl MockServer {
    fn start(responses: Vec<MockResponse>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let (request_sender, requests) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            for response in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let request = read_request(&mut stream);
                request_sender.send(request).unwrap();
                write!(
                    stream,
                    "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response.status,
                    response.body.len(),
                    response.body
                )
                .unwrap();
            }
        });

        Self {
            base_url,
            requests,
            handle,
        }
    }

    fn finish(self) -> Vec<String> {
        self.handle.join().unwrap();
        self.requests.try_iter().collect()
    }
}

fn read_request(stream: &mut TcpStream) -> String {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut request = Vec::new();
    let mut buffer = [0_u8; 4096];

    loop {
        let bytes_read = stream.read(&mut buffer).unwrap();
        if bytes_read == 0 {
            break;
        }
        request.extend_from_slice(&buffer[..bytes_read]);

        let Some(header_end) = request.windows(4).position(|bytes| bytes == b"\r\n\r\n") else {
            continue;
        };
        let headers = String::from_utf8_lossy(&request[..header_end]);
        let content_length = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().unwrap())
            })
            .unwrap_or(0);
        if request.len() >= header_end + 4 + content_length {
            break;
        }
    }

    String::from_utf8(request).unwrap()
}

#[tokio::test]
async fn exchanges_setup_code_for_access_token() {
    let server = MockServer::start(vec![MockResponse::json(serde_json::json!({
        "access_token": "returned-user-token",
        "token_type": "bearer",
        "scope": ""
    }))]);
    let client = GithubSyncClientImpl::with_api_base_url(server.base_url.clone());

    let token = client
        .exchange_setup_code("sync-client-id", "client-secret", "callback-code")
        .await
        .unwrap();

    assert_eq!(token.as_str(), "returned-user-token");
    let requests = server.finish();
    assert!(requests[0].starts_with("POST /login/oauth/access_token HTTP/1.1"));
    assert!(
        requests[0]
            .to_ascii_lowercase()
            .contains("accept: application/json")
    );
    assert!(requests[0].contains("\"client_id\":\"sync-client-id\""));
    assert!(requests[0].contains("\"client_secret\":\"client-secret\""));
    assert!(requests[0].contains("\"code\":\"callback-code\""));
}

#[tokio::test]
async fn rejects_unsuccessful_setup_code_exchange_without_leaking_secrets() {
    let server = MockServer::start(vec![MockResponse {
        status: "401 Unauthorized",
        body: "{\"error\":\"bad_verification_code\"}".to_string(),
    }]);
    let client = GithubSyncClientImpl::with_api_base_url(server.base_url.clone());

    let error = client
        .exchange_setup_code("sync-client-id", "very-secret", "sensitive-code")
        .await
        .err()
        .unwrap()
        .to_string();

    assert!(error.contains("401 Unauthorized"));
    assert!(!error.contains("very-secret"));
    assert!(!error.contains("sensitive-code"));
    server.finish();
}

#[tokio::test]
async fn finds_installation_on_a_later_page() {
    let first_page: Vec<_> = (1..=100)
        .map(|id| serde_json::json!({ "id": id }))
        .collect();
    let server = MockServer::start(vec![
        MockResponse::json(serde_json::json!({
            "total_count": 101,
            "installations": first_page
        })),
        MockResponse::json(serde_json::json!({
            "total_count": 101,
            "installations": [{ "id": 999 }]
        })),
    ]);
    let client = GithubSyncClientImpl::with_api_base_url(server.base_url.clone());

    let installations = client
        .list_user_installations("user-access-token")
        .await
        .unwrap();

    assert_eq!(installations.len(), 101);
    assert!(
        installations
            .iter()
            .any(|installation| installation.id == 999)
    );
    let requests = server.finish();
    assert!(requests[0].starts_with("GET /user/installations?per_page=100&page=1 HTTP/1.1"));
    assert!(requests[1].starts_with("GET /user/installations?per_page=100&page=2 HTTP/1.1"));
    for request in requests {
        let lowercase_request = request.to_ascii_lowercase();
        assert!(lowercase_request.contains("authorization: bearer user-access-token"));
        assert!(lowercase_request.contains("accept: application/vnd.github+json"));
        assert!(lowercase_request.contains("x-github-api-version: 2022-11-28"));
        assert!(lowercase_request.contains("user-agent: macro-auth-service"));
    }
}

#[tokio::test]
async fn rejects_unsuccessful_installation_list_without_leaking_token() {
    let server = MockServer::start(vec![MockResponse {
        status: "403 Forbidden",
        body: "{\"message\":\"forbidden\"}".to_string(),
    }]);
    let client = GithubSyncClientImpl::with_api_base_url(server.base_url.clone());

    let error = client
        .list_user_installations("sensitive-user-token")
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("403 Forbidden"));
    assert!(!error.contains("sensitive-user-token"));
    server.finish();
}

#[tokio::test]
async fn rejects_malformed_later_pagination_response_without_leaking_token() {
    let server = MockServer::start(vec![
        MockResponse::json(serde_json::json!({
            "total_count": 2,
            "installations": [{ "id": 1 }]
        })),
        MockResponse {
            status: "200 OK",
            body: "not-json sensitive-user-token".to_string(),
        },
    ]);
    let client = GithubSyncClientImpl::with_api_base_url(server.base_url.clone());

    let error = client
        .list_user_installations("sensitive-user-token")
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("malformed response"));
    assert!(!error.contains("sensitive-user-token"));
    assert_eq!(server.finish().len(), 2);
}

#[tokio::test]
async fn lists_repository_branches_across_pages_and_stops_on_a_short_page() {
    let first_page: Vec<_> = (1..=100)
        .map(|n| serde_json::json!({ "name": format!("branch-{n}") }))
        .collect();
    let server = MockServer::start(vec![
        MockResponse::json(serde_json::json!(first_page)),
        MockResponse::json(serde_json::json!([{ "name": "develop" }])),
    ]);
    let client = GithubSyncClientImpl::with_api_base_url(server.base_url.clone());

    let branches = client
        .list_repository_branches("ghs-scoped", "macro-inc", "macro")
        .await
        .unwrap();

    assert_eq!(branches.len(), 101);
    assert_eq!(branches[0], "branch-1");
    assert_eq!(branches[100], "develop");
    let requests = server.finish();
    assert!(
        requests[0].starts_with("GET /repos/macro-inc/macro/branches?per_page=100&page=1 HTTP/1.1")
    );
    assert!(
        requests[1].starts_with("GET /repos/macro-inc/macro/branches?per_page=100&page=2 HTTP/1.1")
    );
    for request in requests {
        let lowercase_request = request.to_ascii_lowercase();
        assert!(lowercase_request.contains("authorization: bearer ghs-scoped"));
        assert!(lowercase_request.contains("accept: application/vnd.github+json"));
    }
}

#[tokio::test]
async fn an_empty_repository_is_an_empty_branch_list() {
    let server = MockServer::start(vec![MockResponse {
        status: "404 Not Found",
        body: "{\"message\":\"Git Repository is empty.\"}".to_string(),
    }]);
    let client = GithubSyncClientImpl::with_api_base_url(server.base_url.clone());

    let branches = client
        .list_repository_branches("ghs-scoped", "macro-inc", "empty")
        .await
        .unwrap();

    assert!(branches.is_empty());
    server.finish();
}

#[tokio::test]
async fn rejects_an_unsuccessful_branch_list_without_leaking_the_token() {
    let server = MockServer::start(vec![MockResponse {
        status: "403 Forbidden",
        body: "{\"message\":\"forbidden\"}".to_string(),
    }]);
    let client = GithubSyncClientImpl::with_api_base_url(server.base_url.clone());

    let error = client
        .list_repository_branches("sensitive-install-token", "macro-inc", "macro")
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("403 Forbidden"));
    assert!(!error.contains("sensitive-install-token"));
    server.finish();
}

#[test]
fn pull_request_list_keeps_opening_time_reviewers_and_default_branch() {
    use crate::outbound::pull_request_metadata::GithubOpenPullRequestResponse;
    let response: GithubOpenPullRequestResponse = serde_json::from_value(serde_json::json!({
        "number":7, "title":"Review metadata", "html_url":"https://github.com/example/repo/pull/7",
        "created_at":"2026-11-01T10:00:00Z", "updated_at":"2026-11-02T10:00:00Z",
        "base":{"ref":"release", "repo":{"id":99,"default_branch":"main"}},
        "requested_reviewers":[{"id":42,"login":"reviewer"}]
    }))
    .unwrap();
    let enriched = response.into_enriched_pull_request("example", "repo");
    assert_eq!(
        enriched.github_created_at,
        Some("2026-11-01T10:00:00Z".parse().unwrap())
    );
    assert_eq!(enriched.default_branch.as_deref(), Some("main"));
    assert_eq!(enriched.base.unwrap().name.as_deref(), Some("release"));
    assert_eq!(
        enriched.requested_reviewer_github_user_ids.unwrap(),
        vec!["42"]
    );
    let requested = enriched.requested_reviewers.unwrap();
    assert_eq!(requested[0].github_user_id, "42");
    assert_eq!(requested[0].login.as_deref(), Some("reviewer"));
}

#[test]
fn submitted_reviews_keep_empty_bodies_state_and_numeric_authors() {
    use crate::domain::models::GithubPullRequestReviewState;
    use crate::outbound::pull_request_metadata::GithubReviewResponse;
    for (state, expected) in [
        ("APPROVED", GithubPullRequestReviewState::Approved),
        (
            "CHANGES_REQUESTED",
            GithubPullRequestReviewState::ChangesRequested,
        ),
        ("COMMENTED", GithubPullRequestReviewState::Commented),
        ("DISMISSED", GithubPullRequestReviewState::Dismissed),
    ] {
        for body in [None, Some(""), Some("Review body")] {
            let review: GithubReviewResponse = serde_json::from_value(serde_json::json!({
                "id":123, "state":state, "body":body,
                "user":{"id":42,"login":"reviewer"}, "submitted_at":"2026-11-02T10:00:00Z"
            }))
            .unwrap();
            let comment = review.into_pull_request_comment().unwrap();
            assert_eq!(comment.body, body.unwrap_or_default());
            assert_eq!(comment.source, "review");
            assert_eq!(comment.review_state, Some(expected));
            assert_eq!(comment.author_id, Some(42));
            assert_eq!(serde_json::to_value(&comment).unwrap()["authorId"], 42);
        }
    }
    for state in [None, Some("PENDING")] {
        let review: GithubReviewResponse = serde_json::from_value(serde_json::json!({
            "id":124, "state":state, "body":"Unsubmitted", "user":{"id":42}
        }))
        .unwrap();
        assert!(review.into_pull_request_comment().is_none());
    }
}

#[test]
fn native_stack_mapping_orders_base_to_tip_and_rejects_incomplete_or_ambiguous_members() {
    use crate::outbound::code_review_stack::Stack;
    use github_pull_requests::domain::models::CodeReviewStackStatus;
    let fixture = serde_json::json!({"id":"stack-1","size":4,"entries":{
        "nodes":[
            {"position":4,"pullRequest":{"id":"review-4","number":4,"title":"Closed","state":"CLOSED","isDraft":false,"url":"https://github.com/owner/repo/pull/4"}},
            {"position":2,"pullRequest":{"id":"review-2","number":2,"title":"Draft","state":"OPEN","isDraft":true,"url":"https://github.com/owner/repo/pull/2"}},
            {"position":1,"pullRequest":{"id":"review-1","number":1,"title":"Open","state":"OPEN","isDraft":false,"url":"https://github.com/owner/repo/pull/1"}},
            {"position":3,"pullRequest":{"id":"review-3","number":3,"title":"Merged","state":"MERGED","isDraft":false,"url":"https://github.com/owner/repo/pull/3"}}
        ],"pageInfo":{"hasNextPage":false,"endCursor":null}
    }});
    let result = serde_json::from_value::<Stack>(fixture.clone())
        .unwrap()
        .into_domain(3, 3)
        .unwrap();
    assert_eq!(
        result
            .items
            .iter()
            .map(|item| item.number)
            .collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    assert_eq!(
        result
            .items
            .iter()
            .map(|item| item.status)
            .collect::<Vec<_>>(),
        vec![
            CodeReviewStackStatus::Open,
            CodeReviewStackStatus::Draft,
            CodeReviewStackStatus::Merged,
            CodeReviewStackStatus::Closed
        ]
    );
    assert!(result.items.iter().all(|item| item.macro_pr_id.is_none()));
    for reason in [
        "missing",
        "duplicate-number",
        "duplicate-position",
        "hidden",
        "wrong-current",
    ] {
        let mut invalid = fixture.clone();
        match reason {
            "missing" => invalid["size"] = serde_json::json!(5),
            "duplicate-number" => {
                invalid["entries"]["nodes"][0]["pullRequest"]["number"] = serde_json::json!(3)
            }
            "duplicate-position" => {
                invalid["entries"]["nodes"][0]["position"] = serde_json::json!(3)
            }
            "hidden" => invalid["entries"]["nodes"][0]["pullRequest"] = serde_json::Value::Null,
            _ => {}
        }
        let position = if reason == "wrong-current" { 2 } else { 3 };
        assert!(
            serde_json::from_value::<Stack>(invalid)
                .unwrap()
                .into_domain(3, position)
                .is_err(),
            "{reason}"
        );
    }
}

#[tokio::test]
async fn sync_reads_complete_native_stack_with_its_installation_token() {
    use github_pull_requests::domain::models::CodeReviewReference;
    let server = MockServer::start(vec![
        MockResponse::json(serde_json::json!({"data":{"repository":{"pullRequest":{
            "stackEntry":{"position":2},"stack":{"id":"stack-1","size":2,"entries":{
                "nodes":[{"position":1,"pullRequest":{"id":"PR_1","number":1,"title":"Base","state":"MERGED","isDraft":false,"url":"https://github.com/owner/repo/pull/1"}}],
                "pageInfo":{"hasNextPage":true,"endCursor":"next-page"}
            }}
        }}}})),
        MockResponse::json(serde_json::json!({"data":{"repository":{"pullRequest":{
            "stackEntry":{"position":2},"stack":{"id":"stack-1","size":2,"entries":{
                "nodes":[{"position":2,"pullRequest":{"id":"PR_2","number":2,"title":"Tip","state":"OPEN","isDraft":false,"url":"https://github.com/owner/repo/pull/2"}}],
                "pageInfo":{"hasNextPage":false,"endCursor":null}
            }}
        }}}})),
    ]);
    let client = GithubSyncClientImpl::with_api_base_url(server.base_url.clone());
    let stack = client
        .get_pull_request_stack(
            "installation-token",
            &CodeReviewReference {
                repository: "owner/repo".into(),
                number: 2,
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stack.position, 2);
    assert_eq!(
        stack
            .items
            .iter()
            .map(|item| item.number)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert!(stack.items.iter().all(|item| item.macro_pr_id.is_none()));
    let requests = server.finish();
    assert_eq!(requests.len(), 2);
    assert!(requests.iter().all(|request| {
        request
            .to_ascii_lowercase()
            .contains("authorization: bearer installation-token")
    }));
    assert!(requests[1].contains("next-page"));
}

#[tokio::test]
async fn sync_distinguishes_confirmed_standalone_from_partial_stack_response() {
    use github_pull_requests::domain::models::CodeReviewReference;
    let server = MockServer::start(vec![
        MockResponse::json(
            serde_json::json!({"data":{"repository":{"pullRequest":{"stackEntry":null,"stack":null}}}}),
        ),
        MockResponse::json(
            serde_json::json!({"data":{"repository":{"pullRequest":{"stackEntry":null,"stack":null}}},"errors":[{"message":"Unavailable field"}]}),
        ),
    ]);
    let client = GithubSyncClientImpl::with_api_base_url(server.base_url.clone());
    let reference = CodeReviewReference {
        repository: "owner/repo".into(),
        number: 1,
    };
    assert!(
        client
            .get_pull_request_stack("token", &reference)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        client
            .get_pull_request_stack("token", &reference)
            .await
            .is_err()
    );
    assert_eq!(server.finish().len(), 2);
}

#[tokio::test]
async fn review_threads_read_every_thread_and_comment_page_with_numeric_ids() {
    use crate::outbound::pull_request_metadata::review_threads;
    let server = MockServer::start(vec![
        MockResponse::json(
            serde_json::json!({"data":{"repository":{"databaseId":99,"pullRequest":{"reviewThreads":{
            "nodes":[{"id":"thread-1","isResolved":true,"isOutdated":true,
                "resolvedBy":{"login":"resolver","fullDatabaseId":93},"path":"src/lib.rs",
                "line":null,"originalLine":7,"comments":{
                    "nodes":[{"fullDatabaseId":"9000000000","body":"first","author":{"login":"author","fullDatabaseId":41},
                        "authorAssociation":"CONTRIBUTOR","url":"https://example.test/comment/1",
                        "createdAt":"2026-11-01T10:00:00Z","updatedAt":"2026-11-02T10:00:00Z",
                        "replyTo":null,"pullRequestReview":{"fullDatabaseId":77},"path":"src/lib.rs","line":null,"originalLine":7}],
                    "pageInfo":{"hasNextPage":true,"endCursor":"comment-next"}}}],
            "pageInfo":{"hasNextPage":true,"endCursor":"thread-next"}}}}}}),
        ),
        MockResponse::json(
            serde_json::json!({"data":{"repository":{"databaseId":99,"pullRequest":{"reviewThreads":{
            "nodes":[{"id":"thread-2","isResolved":false,"isOutdated":false,"resolvedBy":null,
                "path":"README.md","line":4,"originalLine":4,"comments":{"nodes":[],
                    "pageInfo":{"hasNextPage":false,"endCursor":null}}}],
            "pageInfo":{"hasNextPage":false,"endCursor":null}}}}}}),
        ),
        MockResponse::json(serde_json::json!({"data":{"node":{"comments":{
            "nodes":[{"fullDatabaseId":9000000001_u64,"body":"reply","author":{"login":"other","fullDatabaseId":42},
                "replyTo":{"fullDatabaseId":"9000000000"},"path":"src/lib.rs","line":8,"originalLine":7}],
            "pageInfo":{"hasNextPage":false,"endCursor":null}}}}})),
    ]);
    let result = review_threads::fetch(
        &reqwest::Client::new(),
        &server.base_url,
        "installation-token",
        "owner",
        "repo",
        4,
    )
    .await
    .unwrap();
    assert_eq!(result.threads().len(), 2);
    assert_eq!(
        result.threads()[0].comment_ids,
        vec![9000000000, 9000000001]
    );
    assert_eq!(
        result.threads()[0]
            .resolved_by
            .as_ref()
            .unwrap()
            .github_user_id,
        "93"
    );
    assert!(result.threads()[0].is_resolved && result.threads()[0].is_outdated);
    assert_eq!(result.threads()[0].original_line, Some(7));
    assert_eq!(result.comments().len(), 2);
    assert_eq!(result.comments()[0].author_id, Some(41));
    assert_eq!(result.comments()[0].pull_request_review_id, Some(77));
    assert_eq!(
        result.comments()[0].author_association.as_deref(),
        Some("CONTRIBUTOR")
    );
    assert_eq!(
        result.comments()[0].url.as_deref(),
        Some("https://example.test/comment/1")
    );
    assert!(result.comments()[0].created_at.is_some());
    assert!(result.comments()[0].updated_at.is_some());
    assert_eq!(result.comments()[1].in_reply_to_id, Some(9000000000));
    assert_eq!(result.comments()[1].source, "review_comment");
    assert_eq!(
        result
            .comments()
            .iter()
            .filter_map(|comment| comment.author_id)
            .collect::<Vec<_>>(),
        vec![41, 42]
    );
    let requests = server.finish();
    assert_eq!(requests.len(), 3);
    assert!(requests.iter().all(|request| {
        request
            .to_ascii_lowercase()
            .contains("authorization: bearer installation-token")
    }));
    assert!(requests[1].contains("thread-next"));
    assert!(requests[2].contains("comment-next"));
    assert!(
        !requests
            .iter()
            .any(|request| request.contains("/pulls/4/comments"))
    );
}

#[tokio::test]
async fn review_threads_empty_success_and_partial_failure_are_distinct() {
    use crate::outbound::pull_request_metadata::review_threads;
    let server = MockServer::start(vec![
        MockResponse::json(
            serde_json::json!({"data":{"repository":{"databaseId":99,"pullRequest":{"reviewThreads":{
            "nodes":[],"pageInfo":{"hasNextPage":false,"endCursor":null}}}}}}),
        ),
        MockResponse::json(
            serde_json::json!({"data":{"repository":{"databaseId":99,"pullRequest":{"reviewThreads":{
            "nodes":[],"pageInfo":{"hasNextPage":false,"endCursor":null}}}}},
            "errors":[{"message":"partial result"}]}),
        ),
    ]);
    let client = reqwest::Client::new();
    let empty = review_threads::fetch(&client, &server.base_url, "token", "owner", "repo", 1)
        .await
        .unwrap();
    assert!(empty.threads().is_empty() && empty.comments().is_empty());
    assert!(
        review_threads::fetch(&client, &server.base_url, "token", "owner", "repo", 1)
            .await
            .is_err()
    );
    assert_eq!(server.finish().len(), 2);
}

#[tokio::test]
async fn review_threads_reject_missing_and_repeated_cursors() {
    use crate::outbound::pull_request_metadata::review_threads;
    let page = |cursor: Option<&str>| {
        serde_json::json!({"data":{"repository":{"databaseId":99,"pullRequest":{"reviewThreads":{
        "nodes":[{"id":"a","isResolved":false,"isOutdated":false,"path":"f","line":1,
            "originalLine":1,"comments":{"nodes":[],"pageInfo":{"hasNextPage":false,"endCursor":null}}}],
        "pageInfo":{"hasNextPage":true,"endCursor":cursor}}}}}})
    };
    let server = MockServer::start(vec![
        MockResponse::json(page(None)),
        MockResponse::json(page(Some("same"))),
        MockResponse::json(page(Some("same"))),
    ]);
    let client = reqwest::Client::new();
    assert!(
        review_threads::fetch(&client, &server.base_url, "token", "owner", "repo", 1)
            .await
            .is_err()
    );
    assert!(
        review_threads::fetch(&client, &server.base_url, "token", "owner", "repo", 1)
            .await
            .is_err()
    );
    assert_eq!(server.finish().len(), 3);
}

#[tokio::test]
async fn review_threads_reject_oversized_results_without_truncating() {
    let nodes: Vec<_> = (0..1001)
        .map(|index| {
            serde_json::json!({
                "id":format!("thread-{index}"),"isResolved":false,"isOutdated":false,
                "path":"src/lib.rs","line":1,"originalLine":1,
                "comments":{"nodes":[],"pageInfo":{"hasNextPage":false,"endCursor":null}}
            })
        })
        .collect();
    let server = MockServer::start(vec![MockResponse::json(serde_json::json!({
        "data":{"repository":{"databaseId":99,"pullRequest":{"reviewThreads":{
            "nodes":nodes,"pageInfo":{"hasNextPage":false,"endCursor":null}
        }}}}
    }))]);
    let client = GithubSyncClientImpl::with_api_base_url(server.base_url.clone());
    let error = client
        .get_pull_request_review_threads("token", "owner", "repo", 1)
        .await
        .err()
        .unwrap();
    assert!(matches!(error, GithubError::ReviewThreadSnapshotTooLarge));
    assert_eq!(server.finish().len(), 1);
}

#[tokio::test]
async fn review_threads_reject_incomplete_nested_comment_page() {
    use crate::outbound::pull_request_metadata::review_threads;
    let server = MockServer::start(vec![MockResponse::json(
        serde_json::json!({"data":{"repository":{"databaseId":99,"pullRequest":{"reviewThreads":{
            "nodes":[{"id":"thread-1","isResolved":false,"isOutdated":false,"path":"f",
                "line":1,"originalLine":1,"comments":{"nodes":[],
                    "pageInfo":{"hasNextPage":true,"endCursor":"next"}}}],
            "pageInfo":{"hasNextPage":false,"endCursor":null}}}}}}),
    )]);
    let result = review_threads::fetch(
        &reqwest::Client::new(),
        &server.base_url,
        "token",
        "owner",
        "repo",
        1,
    )
    .await;
    assert!(result.is_err());
    assert_eq!(server.finish().len(), 1);
}

#[tokio::test]
async fn discussion_refresh_keeps_approvals_when_issue_comments_fail() {
    for (issue_response, comments_available) in [
        (MockResponse::json(serde_json::json!([])), true),
        (
            MockResponse {
                status: "503 Service Unavailable",
                body: "{}".to_owned(),
            },
            false,
        ),
    ] {
        let server = MockServer::start(vec![
            issue_response,
            MockResponse::json(serde_json::json!([{
                "id": 123, "user": { "id": 456, "login": "reviewer" },
                "state": "APPROVED", "body": "", "submitted_at": "2026-01-01T00:00:00Z"
            }])),
        ]);
        let discussion = crate::outbound::pull_request_metadata::fetch_comments(
            &reqwest::Client::new(),
            &server.base_url,
            "test-token",
            "owner",
            "repo",
            1,
        )
        .await;
        assert_eq!(discussion.comments.is_some(), comments_available);
        let reviews = discussion
            .reviews
            .expect("independent review fetch succeeds");
        assert_eq!(reviews.len(), 1);
        assert_eq!(
            reviews[0].state,
            crate::domain::models::GithubPullRequestReviewState::Approved
        );
        let requests = server.finish();
        assert_eq!(requests.len(), 2);
        assert!(requests[1].starts_with("GET /repos/owner/repo/pulls/1/reviews?"));
    }
}

#[tokio::test]
async fn review_thread_errors_distinguish_gone_throttled_and_transient() {
    for (status, kind, throttled, gone) in [
        (429, "RATE_LIMITED", true, false),
        (403, "RATE_LIMITED", true, false),
        (200, "RATE_LIMITED", true, false),
        (401, "BAD_CREDENTIALS", false, true),
        (404, "NOT_FOUND", false, true),
        (200, "NOT_FOUND", false, true),
        (403, "FORBIDDEN", false, true),
        (500, "INTERNAL", false, false),
    ] {
        let server = wiremock::MockServer::start().await;
        let mut response = wiremock::ResponseTemplate::new(status).set_body_json(
            serde_json::json!({"data":null,"errors":[{"type":kind,"message":"provider failure"}]}),
        );
        if throttled {
            response = response.insert_header("Retry-After", "120");
        }
        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .respond_with(response)
            .expect(1)
            .mount(&server)
            .await;
        let client = GithubSyncClientImpl::with_api_base_url(server.uri());
        let error = client
            .get_pull_request_review_threads("token", "owner", "repo", 7)
            .await
            .err()
            .unwrap();
        match error {
            GithubError::Upstream(upstream_error::UpstreamError {
                failure: upstream_error::UpstreamFailure::RateLimited { retry_after },
                ..
            }) => {
                assert!(throttled);
                assert_eq!(retry_after, Some(Duration::from_secs(120)));
            }
            GithubError::ReviewThreadUnavailable => assert!(gone),
            GithubError::Upstream(_) => assert!(!throttled && !gone),
            other => panic!("unexpected error: {other:?}"),
        }
    }
    let server = wiremock::MockServer::start().await;
    let reset = chrono::Utc::now().timestamp() + 120;
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .respond_with(
            wiremock::ResponseTemplate::new(403)
                .insert_header("x-ratelimit-remaining", "0")
                .insert_header("x-ratelimit-reset", reset.to_string())
                .set_body_string("rate limit"),
        )
        .mount(&server)
        .await;
    let error = GithubSyncClientImpl::with_api_base_url(server.uri())
        .get_pull_request_review_threads("token", "owner", "repo", 7)
        .await
        .err()
        .unwrap();
    let GithubError::Upstream(upstream_error::UpstreamError {
        failure:
            upstream_error::UpstreamFailure::RateLimited {
                retry_after: Some(delay),
            },
        ..
    }) = error
    else {
        panic!("expected primary quota reset")
    };
    assert!((110..=120).contains(&delay.as_secs()));
}

#[tokio::test]
async fn review_thread_authors_keep_bot_suffixes_and_mannequin_ids() {
    for (kind, login, expected) in [
        ("Bot", "reviewer", "reviewer[bot]"),
        ("User", "reviewer", "reviewer"),
        ("Mannequin", "imported", "imported"),
    ] {
        let server = MockServer::start(vec![MockResponse::json(
            serde_json::json!({"data":{"repository":{"databaseId":42,"pullRequest":{"reviewThreads":{
                "nodes":[{"id":"thread","isResolved":false,"isOutdated":false,"path":"a.rs","comments":{
                    "nodes":[{"fullDatabaseId":"10","body":"review","author":{"__typename":kind,"login":login,"fullDatabaseId":17}}],
                    "pageInfo":{"hasNextPage":false,"endCursor":null}
                }}],"pageInfo":{"hasNextPage":false,"endCursor":null}
            }}}}}),
        )]);
        let result = GithubSyncClientImpl::with_api_base_url(server.base_url.clone())
            .get_pull_request_review_threads("token", "owner", "repo", 7)
            .await
            .unwrap();
        assert_eq!(result.comments()[0].author_login.as_deref(), Some(expected));
        assert_eq!(result.comments()[0].author_id, Some(17));
        server.finish();
    }
}
