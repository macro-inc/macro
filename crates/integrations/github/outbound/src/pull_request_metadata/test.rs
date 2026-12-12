use std::time::Duration;

use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::{ChecksNotGranted, fetch_check_runs};

const HEAD_SHA: &str = "0123456789abcdef";

fn not_accessible_by_integration() -> ResponseTemplate {
    ResponseTemplate::new(403).set_body_json(serde_json::json!({
        "message": "Resource not accessible by integration",
        "documentation_url": "https://docs.github.com/rest/checks/runs#list-check-runs-for-a-git-reference",
        "status": "403"
    }))
}

async fn mount_check_runs(
    server: &MockServer,
    owner: &str,
    response: ResponseTemplate,
    calls: u64,
) {
    Mock::given(method("GET"))
        .and(path(format!(
            "/repos/{owner}/app/commits/{HEAD_SHA}/check-runs"
        )))
        .respond_with(response)
        .expect(calls)
        .mount(server)
        .await;
}

async fn check_run_count(
    server: &MockServer,
    not_granted: &ChecksNotGranted,
    owner: &str,
) -> Option<usize> {
    fetch_check_runs(
        &reqwest::Client::new(),
        &server.uri(),
        not_granted,
        "token",
        owner,
        "app",
        HEAD_SHA,
    )
    .await
    .map(|checks| checks.len())
}

#[tokio::test]
async fn skips_check_runs_for_an_account_whose_installation_refused_them() {
    let server = MockServer::start().await;
    mount_check_runs(&server, "acme", not_accessible_by_integration(), 1).await;
    mount_check_runs(
        &server,
        "other",
        ResponseTemplate::new(200)
            .set_body_json(serde_json::json!({ "total_count": 0, "check_runs": [] })),
        1,
    )
    .await;
    let not_granted = ChecksNotGranted::new(Duration::from_secs(60));

    assert_eq!(check_run_count(&server, &not_granted, "acme").await, None);
    // Owner logins are case-insensitive; the second read makes no request.
    assert_eq!(check_run_count(&server, &not_granted, "ACME").await, None);
    assert_eq!(
        check_run_count(&server, &not_granted, "other").await,
        Some(0)
    );
}

#[tokio::test]
async fn fetches_check_runs_again_once_a_refusal_expires() {
    let server = MockServer::start().await;
    mount_check_runs(&server, "acme", not_accessible_by_integration(), 2).await;
    let not_granted = ChecksNotGranted::new(Duration::ZERO);

    assert_eq!(check_run_count(&server, &not_granted, "acme").await, None);
    assert_eq!(check_run_count(&server, &not_granted, "acme").await, None);
}
