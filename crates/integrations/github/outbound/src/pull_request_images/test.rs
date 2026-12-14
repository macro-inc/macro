use super::*;

use crate::github_sync_client::GithubSyncClientImpl;
use github_core::models::GithubAppInstallationSource;
use github_core::ports::MockGithubSyncRepo;
use github_core::service::InstallationTokenConfig;
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const ATTACHMENT: &str = "e219d3e6-d2cd-4222-8f04-9838f84db1a3";
const SIGNED_PATH: &str = "/50156/670603650-e219d3e6-d2cd-4222-8f04-9838f84db1a3.png";

fn attachment() -> GithubAttachmentId {
    GithubAttachmentId::parse(&format!(
        "https://github.com/user-attachments/assets/{ATTACHMENT}"
    ))
    .unwrap()
}

/// A client whose user may reach installation 42, which GitHub reports for `owner/repo`, and
/// which mints a token with `permissions` only.
async fn client(
    server: &MockServer,
    permissions: serde_json::Value,
) -> GithubPullRequestImageClient<MockGithubSyncRepo, GithubSyncClientImpl> {
    let minted = ResponseTemplate::new(201).set_body_json(serde_json::json!({
        "token": "repository-read-token",
        "expires_at": "2030-01-01T00:00:00Z"
    }));
    client_minting(server, permissions, minted).await
}

/// [`client`] whose token mint GitHub answers with `minted`.
async fn client_minting(
    server: &MockServer,
    permissions: serde_json::Value,
    minted: ResponseTemplate,
) -> GithubPullRequestImageClient<MockGithubSyncRepo, GithubSyncClientImpl> {
    let mut installations = MockGithubSyncRepo::new();
    installations
        .expect_get_installation_sources()
        .with(mockall::predicate::eq("42"))
        .returning(|_| {
            Box::pin(async {
                Ok(vec![GithubAppInstallationSource::User(
                    "macro|user@example.com".to_owned(),
                )])
            })
        });
    Mock::given(method("GET"))
        .and(path("/repos/owner/repo/installation"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "id": 42 })))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/app/installations/42/access_tokens"))
        .and(body_json(serde_json::json!({
            "repositories": ["repo"],
            "permissions": permissions
        })))
        .respond_with(minted)
        .expect(1)
        .mount(server)
        .await;

    let tokens = InstallationTokenService::new(
        InstallationTokenConfig {
            client_id: "Iv1.testclient".to_owned(),
            private_key_pem: include_str!(
                "../../../core/src/service/installation_tokens/test_key.pem"
            )
            .to_owned(),
        },
        installations,
        GithubSyncClientImpl::with_api_base_url(server.uri()),
    );
    GithubPullRequestImageClient::with_origins(tokens, server.uri(), server.uri())
}

fn rendered(html: String) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({ "body_html": html }))
}

fn signed_image_html() -> String {
    format!(
        r#"<p><img alt="shot" src="https://{GITHUB_SIGNED_ATTACHMENT_HOST}{SIGNED_PATH}?jwt=signed&amp;v=1"></p>"#
    )
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("user@example.com").unwrap()
}

fn pull_request() -> PullRequestRef {
    PullRequestRef::parse("https://github.com/owner/repo/pull/7").unwrap()
}

#[tokio::test]
async fn reads_a_description_image_through_its_signed_url_with_a_pull_request_read_token() {
    let server = MockServer::start().await;
    let reader = client(&server, serde_json::json!({ "pull_requests": "read" })).await;
    Mock::given(method("GET"))
        .and(path("/repos/owner/repo/pulls/7"))
        .and(header("Authorization", "Bearer repository-read-token"))
        .and(header("Accept", "application/vnd.github.html+json"))
        .respond_with(rendered(signed_image_html()))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(SIGNED_PATH))
        .and(wiremock::matchers::query_param("jwt", "signed"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "image/png")
                .set_body_bytes(b"\x89PNG".to_vec()),
        )
        .expect(1)
        .mount(&server)
        .await;

    let image = reader
        .read(
            &user(),
            &pull_request(),
            PullRequestBody::Description,
            attachment(),
        )
        .await
        .unwrap();

    assert_eq!(image.content_type, "image/png");
    assert_eq!(image.bytes, b"\x89PNG");
    // The signed URL never carries the App token.
    let requests = server.received_requests().await.unwrap();
    let download = requests
        .iter()
        .find(|request| request.url.path() == SIGNED_PATH)
        .unwrap();
    assert!(!download.headers.contains_key("authorization"));
}

#[tokio::test]
async fn reads_an_issue_comment_image_with_an_issues_read_token() {
    let server = MockServer::start().await;
    let reader = client(&server, serde_json::json!({ "issues": "read" })).await;
    Mock::given(method("GET"))
        .and(path("/repos/owner/repo/issues/comments/11"))
        .respond_with(rendered(signed_image_html()))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(SIGNED_PATH))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "image/jpeg")
                .set_body_bytes(b"jpeg".to_vec()),
        )
        .mount(&server)
        .await;

    let image = reader
        .read(
            &user(),
            &pull_request(),
            PullRequestBody::IssueComment(11),
            attachment(),
        )
        .await
        .unwrap();

    assert_eq!(image.content_type, "image/jpeg");
}

#[tokio::test]
async fn reads_a_review_comment_image_through_a_renamed_repository() {
    let server = MockServer::start().await;
    let reader = client(&server, serde_json::json!({ "pull_requests": "read" })).await;
    Mock::given(method("GET"))
        .and(path("/repos/owner/repo/pulls/comments/9"))
        .respond_with(ResponseTemplate::new(301).insert_header(
            "location",
            format!("{}/repos/owner/renamed/pulls/comments/9", server.uri()),
        ))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/repos/owner/renamed/pulls/comments/9"))
        .and(header("Authorization", "Bearer repository-read-token"))
        .and(header(
            "Accept",
            "application/vnd.github-commitcomment.html+json",
        ))
        .respond_with(rendered(signed_image_html()))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(SIGNED_PATH))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "image/png")
                .set_body_bytes(b"\x89PNG".to_vec()),
        )
        .expect(1)
        .mount(&server)
        .await;

    let image = reader
        .read(
            &user(),
            &pull_request(),
            PullRequestBody::ReviewComment(9),
            attachment(),
        )
        .await
        .unwrap();

    assert_eq!(image.bytes, b"\x89PNG");
}

#[tokio::test]
async fn an_attachment_github_renders_no_image_for_is_not_found() {
    let server = MockServer::start().await;
    let reader = client(&server, serde_json::json!({ "pull_requests": "read" })).await;
    Mock::given(method("GET"))
        .and(path("/repos/owner/repo/pulls/7/reviews/12"))
        .respond_with(rendered("<p>No picture</p>".to_owned()))
        .mount(&server)
        .await;

    let result = reader
        .read(
            &user(),
            &pull_request(),
            PullRequestBody::Review(12),
            attachment(),
        )
        .await;

    assert!(matches!(result, Err(GithubPullRequestImageError::NotFound)));
}

#[tokio::test]
async fn an_attachment_that_is_not_a_served_image_type_is_unsupported() {
    let server = MockServer::start().await;
    let reader = client(&server, serde_json::json!({ "pull_requests": "read" })).await;
    Mock::given(method("GET"))
        .and(path("/repos/owner/repo/pulls/comments/13"))
        .respond_with(rendered(signed_image_html()))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(SIGNED_PATH))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "image/svg+xml")
                .set_body_string("<svg onload=\"alert(1)\"/>"),
        )
        .mount(&server)
        .await;

    let result = reader
        .read(
            &user(),
            &pull_request(),
            PullRequestBody::ReviewComment(13),
            attachment(),
        )
        .await;

    assert!(matches!(
        result,
        Err(GithubPullRequestImageError::Unsupported)
    ));
}

#[test]
fn refusals_and_outages_map_to_their_own_errors() {
    let headers = reqwest::header::HeaderMap::new();
    assert!(matches!(
        status_error(StatusCode::NOT_FOUND, &headers, ""),
        GithubPullRequestImageError::NotFound
    ));
    assert!(matches!(
        status_error(StatusCode::FORBIDDEN, &headers, ""),
        GithubPullRequestImageError::Unavailable
    ));
    assert!(matches!(
        status_error(StatusCode::BAD_GATEWAY, &headers, ""),
        GithubPullRequestImageError::Upstream(_)
    ));
    let mut exhausted = reqwest::header::HeaderMap::new();
    exhausted.insert("x-ratelimit-remaining", "0".parse().unwrap());
    assert!(matches!(
        status_error(StatusCode::FORBIDDEN, &exhausted, ""),
        GithubPullRequestImageError::Upstream(UpstreamError {
            failure: UpstreamFailure::RateLimited { .. },
            ..
        })
    ));
}

#[tokio::test]
async fn github_throttling_or_failing_a_token_mint_is_upstream() {
    for (status, throttled) in [(429, true), (503, false)] {
        let server = MockServer::start().await;
        let reader = client_minting(
            &server,
            serde_json::json!({ "pull_requests": "read" }),
            ResponseTemplate::new(status).set_body_string("{}"),
        )
        .await;

        let error = reader
            .read(
                &user(),
                &pull_request(),
                PullRequestBody::Description,
                attachment(),
            )
            .await
            .unwrap_err();

        match error {
            GithubPullRequestImageError::Upstream(UpstreamError { failure, .. }) => assert_eq!(
                matches!(failure, UpstreamFailure::RateLimited { .. }),
                throttled,
                "status {status}"
            ),
            other => panic!("status {status} gave {other:?}"),
        }
    }
}

#[tokio::test]
async fn a_refused_token_mint_is_not_upstream() {
    let server = MockServer::start().await;
    let reader = client_minting(
        &server,
        serde_json::json!({ "pull_requests": "read" }),
        ResponseTemplate::new(422).set_body_string("{}"),
    )
    .await;

    let error = reader
        .read(
            &user(),
            &pull_request(),
            PullRequestBody::Description,
            attachment(),
        )
        .await
        .unwrap_err();

    assert!(
        matches!(error, GithubPullRequestImageError::Other(_)),
        "{error:?}"
    );
}

#[tokio::test]
async fn github_throttling_the_installation_lookup_is_upstream() {
    let server = MockServer::start().await;
    let mut installations = MockGithubSyncRepo::new();
    installations.expect_get_installation_sources().never();
    Mock::given(method("GET"))
        .and(path("/repos/owner/repo/installation"))
        .respond_with(ResponseTemplate::new(429).set_body_string("{}"))
        .mount(&server)
        .await;
    let tokens = InstallationTokenService::new(
        InstallationTokenConfig {
            client_id: "Iv1.testclient".to_owned(),
            private_key_pem: include_str!(
                "../../../core/src/service/installation_tokens/test_key.pem"
            )
            .to_owned(),
        },
        installations,
        GithubSyncClientImpl::with_api_base_url(server.uri()),
    );
    let reader = GithubPullRequestImageClient::with_origins(tokens, server.uri(), server.uri());

    let error = reader
        .read(
            &user(),
            &pull_request(),
            PullRequestBody::Description,
            attachment(),
        )
        .await
        .unwrap_err();

    assert!(
        matches!(
            error,
            GithubPullRequestImageError::Upstream(UpstreamError {
                failure: UpstreamFailure::RateLimited { .. },
                ..
            })
        ),
        "{error:?}"
    );
}

const FILE_SHA: &str = "30b01023e4660b9c7db0354069d722ebd16050fc";
const FILE_PATH: &str = "/repos/owner/repo/contents/7/desktop%20dark.png";

fn repository_file() -> GithubRepositoryFile {
    GithubRepositoryFile::parse(&format!(
        "https://github.com/owner/repo/raw/{FILE_SHA}/7/desktop%20dark.png"
    ))
    .unwrap()
}

#[tokio::test]
async fn reads_a_repository_file_from_the_contents_api_with_a_contents_read_token() {
    let server = MockServer::start().await;
    let reader = client(&server, serde_json::json!({ "contents": "read" })).await;
    Mock::given(method("GET"))
        .and(path(FILE_PATH))
        .and(wiremock::matchers::query_param("ref", FILE_SHA))
        .and(header("Authorization", "Bearer repository-read-token"))
        .and(header("Accept", "application/vnd.github.raw+json"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "application/vnd.github.raw; charset=utf-8")
                .set_body_bytes(b"\x89PNG".to_vec()),
        )
        .expect(1)
        .mount(&server)
        .await;

    let image = reader
        .read_repository_file(&user(), &repository_file(), "image/png")
        .await
        .unwrap();

    assert_eq!(image.content_type, "image/png");
    assert_eq!(image.bytes, b"\x89PNG");
}

#[tokio::test]
async fn a_repository_file_github_does_not_have_is_not_found() {
    let server = MockServer::start().await;
    let reader = client(&server, serde_json::json!({ "contents": "read" })).await;
    Mock::given(method("GET"))
        .and(path(FILE_PATH))
        .respond_with(ResponseTemplate::new(404).set_body_string("{}"))
        .mount(&server)
        .await;

    let result = reader
        .read_repository_file(&user(), &repository_file(), "image/png")
        .await;

    assert!(matches!(result, Err(GithubPullRequestImageError::NotFound)));
}

#[tokio::test]
async fn a_repository_file_larger_than_the_cap_is_unsupported() {
    let server = MockServer::start().await;
    let reader = client(&server, serde_json::json!({ "contents": "read" })).await;
    Mock::given(method("GET"))
        .and(path(FILE_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![0; MAX_IMAGE_BYTES + 1]))
        .mount(&server)
        .await;

    let result = reader
        .read_repository_file(&user(), &repository_file(), "image/png")
        .await;

    assert!(matches!(
        result,
        Err(GithubPullRequestImageError::Unsupported)
    ));
}

#[tokio::test]
async fn a_user_without_a_claim_to_the_installation_never_reads_a_repository_file() {
    let server = MockServer::start().await;
    let mut installations = MockGithubSyncRepo::new();
    installations
        .expect_get_installation_sources()
        .returning(|_| {
            Box::pin(async {
                Ok(vec![GithubAppInstallationSource::User(
                    "macro|someone-else@example.com".to_owned(),
                )])
            })
        });
    installations
        .expect_get_user_team_ids()
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));
    Mock::given(method("GET"))
        .and(path("/repos/owner/repo/installation"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "id": 42 })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/app/installations/42/access_tokens"))
        .respond_with(ResponseTemplate::new(201))
        .expect(0)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(FILE_PATH))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;
    let tokens = InstallationTokenService::new(
        InstallationTokenConfig {
            client_id: "Iv1.testclient".to_owned(),
            private_key_pem: include_str!(
                "../../../core/src/service/installation_tokens/test_key.pem"
            )
            .to_owned(),
        },
        installations,
        GithubSyncClientImpl::with_api_base_url(server.uri()),
    );
    let reader = GithubPullRequestImageClient::with_origins(tokens, server.uri(), server.uri());

    let result = reader
        .read_repository_file(&user(), &repository_file(), "image/png")
        .await;

    assert!(matches!(
        result,
        Err(GithubPullRequestImageError::Unavailable)
    ));
}
