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
