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

struct MockServer {
    base_url: String,
    requests: Receiver<String>,
    handle: JoinHandle<()>,
}

impl MockServer {
    fn start(response: MockResponse) -> Self {
        Self::start_many(vec![response])
    }

    /// Answers one connection per response, in order.
    fn start_many(responses: Vec<MockResponse>) -> Self {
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

    fn finish(self) -> String {
        self.finish_all().remove(0)
    }

    fn finish_all(self) -> Vec<String> {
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
                    .then(|| value.trim().parse::<usize>().ok())
                    .flatten()
            })
            .unwrap_or(0);
        if request.len() >= header_end + 4 + content_length {
            break;
        }
    }

    String::from_utf8(request).unwrap()
}

#[tokio::test]
async fn merge_pull_request_sends_method_and_reports_merge() {
    let server = MockServer::start(MockResponse {
        status: "200 OK",
        body: serde_json::json!({
            "sha": "6dcb09b5b57875f334f61aebed695e2e4193db5e",
            "merged": true,
            "message": "Pull Request successfully merged"
        })
        .to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());

    let outcome = client
        .merge_pull_request("token", "macro", "app", 7, GithubMergeMethod::Squash)
        .await
        .unwrap();

    assert_eq!(
        outcome,
        GithubMergeOutcome::Merged(GithubPullRequestMerge {
            sha: "6dcb09b5b57875f334f61aebed695e2e4193db5e".to_string(),
            message: "Pull Request successfully merged".to_string(),
        })
    );
    let request = server.finish();
    assert!(request.starts_with("PUT /repos/macro/app/pulls/7/merge HTTP/1.1"));
    assert!(
        request
            .to_ascii_lowercase()
            .contains("authorization: bearer token")
    );
    assert!(request.ends_with(r#"{"merge_method":"squash"}"#));
}

#[tokio::test]
async fn merge_pull_request_reports_not_mergeable_with_github_message() {
    let server = MockServer::start(MockResponse {
        status: "405 Method Not Allowed",
        body: serde_json::json!({
            "message": "Required status check \"ci\" is expected.",
            "documentation_url": "https://docs.github.com"
        })
        .to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());

    let outcome = client
        .merge_pull_request("token", "macro", "app", 7, GithubMergeMethod::Merge)
        .await
        .unwrap();

    assert_eq!(
        outcome,
        GithubMergeOutcome::Rejected {
            rejection: GithubMergeRejection::NotMergeable,
            message: "Required status check \"ci\" is expected.".to_string(),
        }
    );
    server.finish();
}

#[tokio::test]
async fn merge_pull_request_maps_head_change_and_access_statuses() {
    for (status, expected) in [
        ("409 Conflict", GithubMergeRejection::HeadChanged),
        ("404 Not Found", GithubMergeRejection::NotFound),
        ("403 Forbidden", GithubMergeRejection::Forbidden),
        ("422 Unprocessable Entity", GithubMergeRejection::Invalid),
    ] {
        let server = MockServer::start(MockResponse {
            status,
            body: serde_json::json!({ "message": "declined" }).to_string(),
        });
        let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());

        let outcome = client
            .merge_pull_request("token", "macro", "app", 7, GithubMergeMethod::Merge)
            .await
            .unwrap();

        assert_eq!(
            outcome,
            GithubMergeOutcome::Rejected {
                rejection: expected,
                message: "declined".to_string(),
            },
            "status {status}"
        );
        server.finish();
    }
}

#[tokio::test]
async fn merge_pull_request_treats_a_failing_github_as_unavailable() {
    let server = MockServer::start(MockResponse {
        status: "502 Bad Gateway",
        body: "upstream down".to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());

    let error = client
        .merge_pull_request("token", "macro", "app", 7, GithubMergeMethod::Merge)
        .await
        .unwrap_err();

    assert_eq!(upstream_failure(error), Some(UpstreamFailure::Unavailable));
    server.finish();
}

fn upstream_failure(error: GithubError) -> Option<UpstreamFailure> {
    match error {
        GithubError::Upstream(UpstreamError { service, failure }) => {
            assert_eq!(service, "GitHub");
            Some(failure)
        }
        _ => None,
    }
}

async fn github_answering(response: wiremock::ResponseTemplate) -> wiremock::MockServer {
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::any())
        .respond_with(response)
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn token_check_reports_an_expired_token() {
    let server = github_answering(wiremock::ResponseTemplate::new(401)).await;
    let client = GithubOauthImpl::with_api_base_url(server.uri());

    assert!(client.is_access_token_expired("token").await.unwrap());
}

#[tokio::test]
async fn token_check_treats_an_exhausted_rate_limit_as_throttling() {
    let reset = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 120;
    let server = github_answering(
        wiremock::ResponseTemplate::new(403)
            .insert_header("x-ratelimit-remaining", "0")
            .insert_header("x-ratelimit-reset", reset.to_string().as_str())
            .set_body_string(r#"{"message":"API rate limit exceeded"}"#),
    )
    .await;
    let client = GithubOauthImpl::with_api_base_url(server.uri());

    let error = client.is_access_token_expired("token").await.unwrap_err();

    let Some(UpstreamFailure::RateLimited {
        retry_after: Some(retry_after),
    }) = upstream_failure(error)
    else {
        panic!("expected a rate limit with a delay");
    };
    assert!(
        (110..=120).contains(&retry_after.as_secs()),
        "{retry_after:?}"
    );
}

#[tokio::test]
async fn token_check_treats_a_secondary_rate_limit_as_throttling() {
    let server =
        github_answering(wiremock::ResponseTemplate::new(403).insert_header("retry-after", "30"))
            .await;
    let client = GithubOauthImpl::with_api_base_url(server.uri());

    let error = client.is_access_token_expired("token").await.unwrap_err();

    assert_eq!(
        upstream_failure(error),
        Some(UpstreamFailure::RateLimited {
            retry_after: Some(Duration::from_secs(30)),
        })
    );
}

#[tokio::test]
async fn a_secondary_rate_limit_without_headers_is_throttling() {
    // Primary quota left; its reset is an hour away and says nothing about
    // when the secondary limit lifts.
    let reset = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 3600;
    let secondary = || {
        wiremock::ResponseTemplate::new(403)
            .insert_header("x-ratelimit-remaining", "4999")
            .insert_header("x-ratelimit-reset", reset.to_string().as_str())
            .set_body_string(
                r#"{"message":"You have exceeded a secondary rate limit. Please wait a few minutes before you try again."}"#,
            )
    };
    let throttled = Some(UpstreamFailure::RateLimited { retry_after: None });

    let server = github_answering(secondary()).await;
    let client = GithubOauthImpl::with_api_base_url(server.uri());
    let error = client.is_access_token_expired("token").await.unwrap_err();
    assert_eq!(upstream_failure(error), throttled);

    let error = client
        .merge_pull_request("token", "macro", "app", 7, GithubMergeMethod::Merge)
        .await
        .unwrap_err();
    assert_eq!(upstream_failure(error), throttled);
}

#[tokio::test]
async fn token_check_treats_a_failing_github_as_unavailable() {
    let server = github_answering(wiremock::ResponseTemplate::new(503)).await;
    let client = GithubOauthImpl::with_api_base_url(server.uri());

    let error = client.is_access_token_expired("token").await.unwrap_err();

    assert_eq!(upstream_failure(error), Some(UpstreamFailure::Unavailable));
}

#[tokio::test]
async fn token_check_treats_an_unreachable_github_as_unavailable() {
    // Keep the port for the whole test, hanging up on every connection. A port
    // freed before the request can be taken by another test's server, which
    // would answer this request and lose that test its first response.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((connection, _)) = listener.accept().await {
            drop(connection);
        }
    });
    let client = GithubOauthImpl::with_api_base_url(format!("http://{address}"));

    let error = client.is_access_token_expired("token").await.unwrap_err();

    assert_eq!(upstream_failure(error), Some(UpstreamFailure::Unavailable));
}

#[tokio::test]
async fn token_check_keeps_a_plain_refusal_ours() {
    let server = github_answering(
        wiremock::ResponseTemplate::new(403).set_body_string(r#"{"message":"Forbidden"}"#),
    )
    .await;
    let client = GithubOauthImpl::with_api_base_url(server.uri());

    let error = client.is_access_token_expired("token").await.unwrap_err();

    assert!(matches!(error, GithubError::Internal(_)));
}

#[tokio::test]
async fn merge_pull_request_does_not_read_a_rate_limit_as_a_refusal() {
    let server = github_answering(
        wiremock::ResponseTemplate::new(403)
            .insert_header("x-ratelimit-remaining", "0")
            .set_body_string(r#"{"message":"API rate limit exceeded"}"#),
    )
    .await;
    let client = GithubOauthImpl::with_api_base_url(server.uri());

    let error = client
        .merge_pull_request("token", "macro", "app", 7, GithubMergeMethod::Merge)
        .await
        .unwrap_err();

    assert_eq!(
        upstream_failure(error),
        Some(UpstreamFailure::RateLimited { retry_after: None })
    );
}

#[tokio::test]
async fn get_repository_merge_settings_reads_allowed_methods_and_viewer_default() {
    let server = MockServer::start(MockResponse {
        status: "200 OK",
        body: serde_json::json!({ "data": { "repository": {
            "mergeCommitAllowed": true, "squashMergeAllowed": true,
            "rebaseMergeAllowed": false, "viewerDefaultMergeMethod": "MERGE"
        } } })
        .to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());
    let settings = client
        .get_repository_merge_settings("token", "macro", "app")
        .await
        .unwrap();
    assert_eq!(settings.default_method(), Some(GithubMergeMethod::Merge));
    assert!(!settings.allows(GithubMergeMethod::Rebase));
    let request = server.finish();
    assert!(request.starts_with("POST /graphql HTTP/1.1"));
}

#[tokio::test]
async fn get_repository_merge_settings_falls_back_to_squash_when_default_is_disallowed() {
    let server = MockServer::start(MockResponse {
        status: "200 OK",
        body: serde_json::json!({ "data": { "repository": {
            "mergeCommitAllowed": false, "squashMergeAllowed": true,
            "rebaseMergeAllowed": true, "viewerDefaultMergeMethod": "MERGE"
        } } })
        .to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());
    let settings = client
        .get_repository_merge_settings("token", "macro", "app")
        .await
        .unwrap();
    assert_eq!(settings.default_method(), Some(GithubMergeMethod::Squash));
    server.finish();
}

fn graphql_body(request: &str) -> serde_json::Value {
    let body = request.split("\r\n\r\n").nth(1).unwrap();
    serde_json::from_str(body).unwrap()
}

#[tokio::test]
async fn set_pull_request_draft_converts_an_open_pull_request() {
    let server = MockServer::start_many(vec![
        MockResponse {
            status: "200 OK",
            body: serde_json::json!({
                "data": { "repository": { "pullRequest": { "id": "PR_node", "isDraft": false } } }
            })
            .to_string(),
        },
        MockResponse {
            status: "200 OK",
            body: serde_json::json!({
                "data": { "convertPullRequestToDraft": { "pullRequest": { "isDraft": true } } }
            })
            .to_string(),
        },
    ]);
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());

    let outcome = client
        .set_pull_request_draft("token", "macro", "app", 7, true)
        .await
        .unwrap();

    assert_eq!(outcome, GithubDraftOutcome::Changed { draft: true });
    let requests = server.finish_all();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].starts_with("POST /graphql HTTP/1.1"));
    let lookup = graphql_body(&requests[0]);
    assert_eq!(
        lookup["variables"],
        serde_json::json!({ "owner": "macro", "repo": "app", "number": 7 })
    );
    let mutation = graphql_body(&requests[1]);
    assert!(
        mutation["query"]
            .as_str()
            .unwrap()
            .contains("convertPullRequestToDraft")
    );
    assert_eq!(
        mutation["variables"],
        serde_json::json!({ "id": "PR_node" })
    );
}

#[tokio::test]
async fn set_pull_request_draft_skips_the_mutation_when_already_in_state() {
    let server = MockServer::start(MockResponse {
        status: "200 OK",
        body: serde_json::json!({
            "data": { "repository": { "pullRequest": { "id": "PR_node", "isDraft": false } } }
        })
        .to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());

    let outcome = client
        .set_pull_request_draft("token", "macro", "app", 7, false)
        .await
        .unwrap();

    assert_eq!(outcome, GithubDraftOutcome::Changed { draft: false });
    assert_eq!(server.finish_all().len(), 1);
}

#[tokio::test]
async fn set_pull_request_draft_reports_graphql_refusals() {
    let server = MockServer::start_many(vec![
        MockResponse {
            status: "200 OK",
            body: serde_json::json!({
                "data": { "repository": { "pullRequest": { "id": "PR_node", "isDraft": true } } }
            })
            .to_string(),
        },
        MockResponse {
            status: "200 OK",
            body: serde_json::json!({
                "data": { "markPullRequestReadyForReview": null },
                "errors": [{ "type": "FORBIDDEN", "message": "Resource not accessible" }]
            })
            .to_string(),
        },
    ]);
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());

    let outcome = client
        .set_pull_request_draft("token", "macro", "app", 7, false)
        .await
        .unwrap();

    assert_eq!(
        outcome,
        GithubDraftOutcome::Rejected {
            rejection: GithubPullRequestUpdateRejection::Forbidden,
            message: "Resource not accessible".to_string(),
        }
    );
    let requests = server.finish_all();
    assert!(
        graphql_body(&requests[1])["query"]
            .as_str()
            .unwrap()
            .contains("markPullRequestReadyForReview")
    );
}

#[tokio::test]
async fn set_pull_request_draft_reports_a_missing_pull_request() {
    let server = MockServer::start(MockResponse {
        status: "200 OK",
        body: serde_json::json!({
            "data": { "repository": null },
            "errors": [{ "type": "NOT_FOUND", "message": "Could not resolve to a Repository" }]
        })
        .to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());

    let outcome = client
        .set_pull_request_draft("token", "macro", "app", 7, true)
        .await
        .unwrap();

    assert_eq!(
        outcome,
        GithubDraftOutcome::Rejected {
            rejection: GithubPullRequestUpdateRejection::NotFound,
            message: "Could not resolve to a Repository".to_string(),
        }
    );
    server.finish();
}

#[tokio::test]
async fn set_pull_request_state_sends_the_state_and_reports_githubs_answer() {
    let server = MockServer::start(MockResponse {
        status: "200 OK",
        body: serde_json::json!({ "number": 7, "state": "closed", "merged": false }).to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());

    let outcome = client
        .set_pull_request_state("token", "macro", "app", 7, GithubPullRequestState::Closed)
        .await
        .unwrap();

    assert_eq!(
        outcome,
        GithubStateOutcome::Changed {
            state: GithubPullRequestState::Closed,
        }
    );
    let request = server.finish();
    assert!(request.starts_with("PATCH /repos/macro/app/pulls/7 HTTP/1.1"));
    assert!(
        request
            .to_ascii_lowercase()
            .contains("authorization: bearer token")
    );
    assert!(request.ends_with(r#"{"state":"closed"}"#));
}

#[tokio::test]
async fn set_pull_request_state_maps_access_and_validation_statuses() {
    for (status, expected) in [
        ("403 Forbidden", GithubPullRequestUpdateRejection::Forbidden),
        ("404 Not Found", GithubPullRequestUpdateRejection::NotFound),
        (
            "422 Unprocessable Entity",
            GithubPullRequestUpdateRejection::Invalid,
        ),
    ] {
        let server = MockServer::start(MockResponse {
            status,
            body: serde_json::json!({ "message": "declined" }).to_string(),
        });
        let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());

        let outcome = client
            .set_pull_request_state("token", "macro", "app", 7, GithubPullRequestState::Open)
            .await
            .unwrap();

        assert_eq!(
            outcome,
            GithubStateOutcome::Rejected {
                rejection: expected,
                message: "declined".to_string(),
            },
            "status {status}"
        );
        let request = server.finish();
        assert!(request.ends_with(r#"{"state":"open"}"#));
    }
}

#[tokio::test]
async fn set_pull_request_state_reports_the_validation_reason() {
    let server = MockServer::start(MockResponse {
        status: "422 Unprocessable Entity",
        body: serde_json::json!({
            "message": "Validation Failed",
            "errors": [{
                "resource": "PullRequest",
                "code": "custom",
                "message": "state cannot be changed. The head branch was deleted."
            }]
        })
        .to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());

    let outcome = client
        .set_pull_request_state("token", "macro", "app", 7, GithubPullRequestState::Open)
        .await
        .unwrap();

    assert_eq!(
        outcome,
        GithubStateOutcome::Rejected {
            rejection: GithubPullRequestUpdateRejection::Invalid,
            message: "state cannot be changed. The head branch was deleted.".to_string(),
        }
    );
    server.finish();
}

#[tokio::test]
async fn set_pull_request_state_reports_a_failing_github_as_unavailable() {
    let server = MockServer::start(MockResponse {
        status: "502 Bad Gateway",
        body: "upstream down".to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());

    let error = client
        .set_pull_request_state("token", "macro", "app", 7, GithubPullRequestState::Closed)
        .await
        .unwrap_err();

    assert_eq!(upstream_failure(error), Some(UpstreamFailure::Unavailable));
    server.finish();
}

#[tokio::test]
async fn set_pull_request_state_does_not_read_a_rate_limit_as_a_refusal() {
    let server = github_answering(
        wiremock::ResponseTemplate::new(403)
            .insert_header("x-ratelimit-remaining", "0")
            .set_body_string(r#"{"message":"API rate limit exceeded"}"#),
    )
    .await;
    let client = GithubOauthImpl::with_api_base_url(server.uri());

    let error = client
        .set_pull_request_state("token", "macro", "app", 7, GithubPullRequestState::Closed)
        .await
        .unwrap_err();

    assert_eq!(
        upstream_failure(error),
        Some(UpstreamFailure::RateLimited { retry_after: None })
    );
}

#[tokio::test]
async fn get_pull_request_mergeability_batches_and_skips_hidden_pull_requests() {
    let server = MockServer::start(MockResponse {
        status: "200 OK",
        body: serde_json::json!({
            "data": {
                "p0": { "pullRequest": { "mergeable": "CONFLICTING" } },
                "p1": null,
                "p2": { "pullRequest": { "mergeable": "UNKNOWN" } }
            },
            "errors": [{ "type": "NOT_FOUND", "message": "Could not resolve to a Repository" }]
        })
        .to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());
    let number = |repo: &str, number| GithubPullRequestNumber {
        owner: "macro".to_string(),
        repo: repo.to_string(),
        number,
    };

    let entries = client
        .get_pull_request_mergeability(
            "token",
            &[number("app", 7), number("secret", 1), number("app", 9)],
        )
        .await
        .unwrap();

    assert_eq!(
        entries,
        vec![
            GithubPullRequestMergeabilityEntry {
                owner: "macro".to_string(),
                repo: "app".to_string(),
                number: 7,
                mergeability: GithubPullRequestMergeability::Conflicting,
            },
            GithubPullRequestMergeabilityEntry {
                owner: "macro".to_string(),
                repo: "app".to_string(),
                number: 9,
                mergeability: GithubPullRequestMergeability::Unknown,
            },
        ]
    );
    let body = graphql_body(&server.finish());
    assert_eq!(body["variables"]["r1"], "secret");
    assert_eq!(body["variables"]["n2"], 9);
    assert!(body["query"].as_str().unwrap().contains("p2: repository"));
}

#[tokio::test]
async fn merge_options_reads_branch_queue_and_viewer_default() {
    let server = MockServer::start(MockResponse {
        status: "200 OK",
        body: serde_json::json!({ "data": { "repository": {
            "mergeCommitAllowed": false, "squashMergeAllowed": true,
            "rebaseMergeAllowed": true, "autoMergeAllowed": true,
            "viewerDefaultMergeMethod": "REBASE",
            "pullRequest": {
                "id": "PR_7", "headRefOid": "head", "isMergeQueueEnabled": true,
                "viewerCanEnableAutoMerge": true, "viewerCanDisableAutoMerge": false,
                "autoMergeRequest": null,
                "mergeQueue": { "configuration": { "mergeMethod": "SQUASH" } },
                "mergeQueueEntry": { "id": "MQ_7", "enqueuedBy": { "login": "enqueuer" } }
            }
        } } })
        .to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());
    let state = client
        .get_pull_request_merge_options("token", "owner", "repo", 7)
        .await
        .unwrap();
    assert_eq!(
        state.options.default_merge_method,
        Some(GithubMergeMethod::Rebase)
    );
    assert_eq!(
        state.options.allowed_merge_methods,
        vec![GithubMergeMethod::Squash, GithubMergeMethod::Rebase]
    );
    assert!(state.options.merge_queue.required);
    assert_eq!(
        state.options.merge_queue.merge_method,
        Some(GithubMergeMethod::Squash)
    );
    assert_eq!(state.options.merge_queue.entry.unwrap().id, "MQ_7");
    let request = server.finish();
    let body = graphql_body(&request);
    assert_eq!(body["variables"]["number"], 7);
    assert!(
        body["query"]
            .as_str()
            .unwrap()
            .contains("isMergeQueueEnabled")
    );
}

#[tokio::test]
async fn native_queue_enqueue_sends_expected_head_without_merge_method() {
    let server = MockServer::start(MockResponse {
        status: "200 OK",
        body: serde_json::json!({ "data": { "enqueuePullRequest": { "clientMutationId": null } } })
            .to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());
    client
        .set_pull_request_auto_merge(
            "token",
            "PR_7",
            Some("head".into()),
            GithubAutoMergeOperation::Enqueue,
            None,
            false,
        )
        .await
        .unwrap();
    let body = graphql_body(&server.finish());
    assert_eq!(body["variables"]["input"]["expectedHeadOid"], "head");
    assert!(body["variables"]["input"].get("mergeMethod").is_none());
    assert!(
        body["query"]
            .as_str()
            .unwrap()
            .contains("enqueuePullRequest")
    );
}

#[tokio::test]
async fn native_queue_dequeue_uses_pull_request_id() {
    let server = MockServer::start(MockResponse {
        status: "200 OK",
        body: serde_json::json!({ "data": { "dequeuePullRequest": { "clientMutationId": null } } })
            .to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());
    client
        .set_pull_request_auto_merge(
            "token",
            "PR_7",
            None,
            GithubAutoMergeOperation::Dequeue,
            None,
            false,
        )
        .await
        .unwrap();
    let body = graphql_body(&server.finish());
    assert_eq!(
        body["variables"]["input"],
        serde_json::json!({ "id": "PR_7" })
    );
}

#[tokio::test]
async fn merge_options_preserve_graphql_rate_limits_even_with_partial_data() {
    for errors in [
        serde_json::json!([{ "type": "RATE_LIMITED", "message": "API rate limit exceeded" }]),
        serde_json::json!([
            { "type": "NOT_FOUND", "message": "A referenced resource is unavailable" },
            { "type": "RATE_LIMITED", "message": "API rate limit exceeded" }
        ]),
    ] {
        let server = github_answering(wiremock::ResponseTemplate::new(200).set_body_json(
            serde_json::json!({
                "data": { "repository": {
                    "mergeCommitAllowed": true, "squashMergeAllowed": true,
                    "rebaseMergeAllowed": true, "viewerDefaultMergeMethod": "SQUASH"
                } },
                "errors": errors
            }),
        ))
        .await;
        let client = GithubOauthImpl::with_api_base_url(server.uri());
        let settings = client
            .get_repository_merge_settings("token", "owner", "repo")
            .await
            .unwrap_err();
        assert_eq!(
            upstream_failure(settings),
            Some(UpstreamFailure::RateLimited { retry_after: None })
        );
        let options = client
            .get_pull_request_merge_options("token", "owner", "repo", 7)
            .await
            .unwrap_err();
        assert_eq!(
            upstream_failure(options),
            Some(UpstreamFailure::RateLimited { retry_after: None })
        );
        let changed = client
            .set_pull_request_auto_merge(
                "token",
                "PR_7",
                None,
                GithubAutoMergeOperation::Enable,
                Some(GithubMergeMethod::Squash),
                false,
            )
            .await
            .unwrap_err();
        assert_eq!(
            upstream_failure(changed),
            Some(UpstreamFailure::RateLimited { retry_after: None })
        );
    }
}

#[tokio::test]
async fn stack_merge_preserves_pending_handles_and_terminal_outcomes() {
    use crate::domain::models::{
        GithubAsyncMergeAction, GithubAsyncMergeResult, GithubAsyncMergeSubmission,
    };
    let uuid = "630b9d5e-3f2a-4f7e-8b0c-2d5f9a8c1e42";
    for (status, body) in [
        (
            "202 Accepted",
            serde_json::json!({"status":"pending","details":{"uuid":uuid,"merge_method":"squash","merge_action":"direct_merge","expected_head_sha":"head","message":"Accepted"}}),
        ),
        (
            "409 Conflict",
            serde_json::json!({"status":"pending","details":{"uuid":uuid,"merge_method":"default","merge_action":"merge_queue","expected_head_sha":"earlier-head","message":"Existing request"}}),
        ),
        (
            "200 OK",
            serde_json::json!({"status":"merged","details":{"sha":"merged-head","message":"Merged"}}),
        ),
        (
            "200 OK",
            serde_json::json!({"status":"enqueued","details":{"message":"Queued"}}),
        ),
        (
            "400 Bad Request",
            serde_json::json!({"status":"failed","details":{"message":"Pull request is closed"}}),
        ),
    ] {
        let server = MockServer::start(MockResponse {
            status,
            body: body.to_string(),
        });
        let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());
        let outcome = client
            .submit_pull_request_merge(
                "token",
                &GithubPullRequestNumber {
                    owner: "owner".into(),
                    repo: "repo".into(),
                    number: 7,
                },
                &GithubAsyncMergeSubmission {
                    action: GithubAsyncMergeAction::DirectMerge,
                    merge_method: Some(GithubMergeMethod::Squash),
                    expected_head_sha: "head".into(),
                },
            )
            .await
            .unwrap();
        match outcome {
            GithubAsyncMergeResult::Pending {
                uuid: actual,
                merge_method,
                expected_head_sha,
                ..
            } => {
                assert_eq!(actual.to_string(), uuid);
                assert_eq!(merge_method, body["details"]["merge_method"]);
                assert_eq!(expected_head_sha, body["details"]["expected_head_sha"]);
            }
            GithubAsyncMergeResult::Merged { sha, .. } => assert_eq!(sha, "merged-head"),
            GithubAsyncMergeResult::Enqueued { .. } => assert_eq!(body["status"], "enqueued"),
            GithubAsyncMergeResult::Failed { message } => {
                assert_eq!(message, "Pull request is closed")
            }
        }
        let request = server.finish();
        assert!(request.starts_with("PUT /repos/owner/repo/pulls/7/merge-async "));
        let input = graphql_body(&request);
        assert_eq!(
            input,
            serde_json::json!({"merge_action":"direct_merge","merge_method":"squash","sha":"head"})
        );
    }
}

#[tokio::test]
async fn unusable_async_merge_responses_are_upstream_failures() {
    for status in ["202 Accepted", "409 Conflict", "200 OK", "400 Bad Request"] {
        let server = MockServer::start(MockResponse {
            status,
            body: r#"{"status":"pending","details":"#.into(),
        });
        let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());
        let error = client
            .read_pull_request_merge_status(
                "token",
                &ReadGithubPullRequestMergeStatus {
                    owner: "owner".into(),
                    repo: "repo".into(),
                    number: 7,
                    uuid: uuid::Uuid::nil(),
                },
            )
            .await
            .unwrap_err();
        assert_eq!(upstream_failure(error), Some(UpstreamFailure::Unavailable));
        server.finish();
    }
}

#[tokio::test]
async fn stack_merge_status_reads_one_operation_without_resubmitting() {
    use crate::domain::models::{GithubAsyncMergeResult, ReadGithubPullRequestMergeStatus};
    let server = MockServer::start(MockResponse {
        status: "200 OK",
        body: serde_json::json!({"status":"enqueued","details":{"message":"Queued, not merged"}})
            .to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());
    let request = ReadGithubPullRequestMergeStatus {
        owner: "owner".into(),
        repo: "repo".into(),
        number: 7,
        uuid: uuid::Uuid::nil(),
    };
    assert!(matches!(
        client
            .read_pull_request_merge_status("token", &request)
            .await
            .unwrap(),
        GithubAsyncMergeResult::Enqueued { .. }
    ));
    assert!(server.finish().starts_with(
        "GET /repos/owner/repo/pulls/7/merge-async/00000000-0000-0000-0000-000000000000 "
    ));
}

#[tokio::test]
async fn stack_auto_merge_enable_and_disable_send_explicit_scope() {
    for operation in [
        GithubAutoMergeOperation::Enable,
        GithubAutoMergeOperation::Disable,
    ] {
        let server = MockServer::start(MockResponse {
            status: "200 OK",
            body: serde_json::json!({"data":{"changed":{"clientMutationId":null}}}).to_string(),
        });
        let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());
        client
            .set_pull_request_auto_merge(
                "token",
                "PR_7",
                Some("head".into()),
                operation,
                Some(GithubMergeMethod::Squash),
                true,
            )
            .await
            .unwrap();
        assert_eq!(
            graphql_body(&server.finish())["variables"]["input"]["includeStack"],
            true
        );
    }
}

#[test]
fn graphql_failure_hides_provider_content_outside_explicit_recovery() {
    let error = GithubError::Graphql(crate::domain::models::GraphqlFailure::new(
        crate::domain::models::GraphqlFailureCategory::Forbidden,
        "provider-secret-message".into(),
        Some(serde_json::json!({ "secret": "provider-secret-data" })),
    ));
    assert!(!format!("{error:?}").contains("provider-secret"));
    assert!(!error.to_string().contains("provider-secret"));
    let GithubError::Graphql(failure) = error else {
        unreachable!()
    };
    assert_eq!(failure.message, "provider-secret-message");
    assert_eq!(
        failure.partial::<serde_json::Value>(),
        Some(serde_json::json!({ "secret": "provider-secret-data" }))
    );
}

#[tokio::test]
async fn draft_lookup_keeps_accessible_partial_data() {
    let server = MockServer::start(MockResponse {
        status: "200 OK",
        body: serde_json::json!({
            "data": { "repository": { "pullRequest": { "id": "PR_7", "isDraft": true } } },
            "errors": [{ "type": "FORBIDDEN", "message": "an optional field is hidden" }]
        })
        .to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());
    assert_eq!(
        client
            .set_pull_request_draft("token", "owner", "repo", 7, true)
            .await
            .unwrap(),
        GithubDraftOutcome::Changed { draft: true }
    );
    server.finish();
}

#[tokio::test]
async fn graphql_transport_bounds_responses_and_keeps_first_refusal() {
    use crate::domain::models::GraphqlFailureCategory;
    for (body, expected) in [
        (
            serde_json::json!({"data":null,"errors":[
                {"type":"FORBIDDEN","message":"first"},
                {"type":"NOT_FOUND","message":"second"}
            ]})
            .to_string(),
            GraphqlFailureCategory::Forbidden,
        ),
        (
            "x".repeat(16 * 1024 * 1024 + 1),
            GraphqlFailureCategory::LimitExceeded,
        ),
    ] {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .and(wiremock::matchers::path("/graphql"))
            .respond_with(wiremock::ResponseTemplate::new(200).set_body_string(body))
            .mount(&server)
            .await;
        let error = crate::outbound::graphql::execute::<serde_json::Value>(
            &reqwest::Client::new(),
            &server.uri(),
            "token",
            "query { viewer { id } }",
            serde_json::json!({}),
        )
        .await
        .unwrap_err();
        let GithubError::Graphql(failure) = error else {
            panic!("expected classified GraphQL failure")
        };
        assert_eq!(failure.category, expected);
    }
}

#[tokio::test]
async fn generic_graphql_pagination_keeps_state_and_rejects_null_nodes() {
    use crate::outbound::graphql::{Connection, PageInfo, paginate};
    let (items, count) = paginate(2, 2, 0, |cursor, count| async move {
        assert_eq!(cursor, (count == 1).then(|| "next".to_string()));
        Ok((
            Connection {
                nodes: vec![Some(count)],
                page_info: PageInfo {
                    has_next_page: count == 0,
                    end_cursor: Some("next".into()),
                },
            },
            count + 1,
        ))
    })
    .await
    .unwrap();
    assert_eq!(items, vec![0, 1]);
    assert_eq!(count, 2);
    assert!(
        paginate(1, 1, (), |_, ()| async {
            Ok((
                Connection::<u8> {
                    nodes: vec![None],
                    page_info: PageInfo {
                        has_next_page: false,
                        end_cursor: None,
                    },
                },
                (),
            ))
        })
        .await
        .is_err()
    );
}

#[tokio::test]
async fn graphql_unauthorized_remains_an_authentication_failure() {
    let server = MockServer::start(MockResponse {
        status: "401 Unauthorized",
        body: serde_json::json!({"message":"Bad credentials"}).to_string(),
    });
    let client = GithubOauthImpl::with_api_base_url(server.base_url.clone());
    assert!(matches!(
        client
            .get_repository_merge_settings("expired-token", "owner", "repo")
            .await,
        Err(GithubError::ReauthenticationRequired)
    ));
    server.finish();
}
