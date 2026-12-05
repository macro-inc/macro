use super::*;

use crate::github_sync_client::GithubSyncClientImpl;
use github_core::models::GithubAppInstallationSource;
use github_core::ports::MockGithubSyncRepo;
use github_core::service::InstallationTokenConfig;
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn reads_diff_with_repository_scoped_contents_and_pull_request_permissions() {
    let server = MockServer::start().await;
    let user = MacroUserIdStr::try_from_email("user@example.com").unwrap();
    let mut installations = MockGithubSyncRepo::new();
    installations
        .expect_get_installation_sources()
        .with(mockall::predicate::eq("42"))
        .times(1)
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
        .expect(1)
        .mount(&server)
        .await;

    // Metadata alone accepts pull_requests:read, but GitHub's diff representation
    // also needs contents:read. Keep both grants read-only and limited to this repo.
    Mock::given(method("POST"))
        .and(path("/app/installations/42/access_tokens"))
        .and(body_json(serde_json::json!({
            "repositories": ["repo"],
            "permissions": { "contents": "read", "pull_requests": "read" }
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
            "token": "repository-read-token",
            "expires_at": "2030-01-01T00:00:00Z"
        })))
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/repos/owner/repo/pulls/7"))
        .and(header("Authorization", "Bearer repository-read-token"))
        .and(header("Accept", "application/vnd.github+json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "base": { "ref": "main", "sha": "base-sha" },
            "head": { "ref": "fix", "sha": "head-sha" }
        })))
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/repos/owner/repo/pulls/7"))
        .and(header("Authorization", "Bearer repository-read-token"))
        .and(header("Accept", "application/vnd.github.diff"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string("diff --git a/file.txt b/file.txt\n"),
        )
        .expect(1)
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
    let reader = GithubPullRequestDiffClient::with_api_base_url(tokens, server.uri());
    let pull_request = PullRequestRef::parse("https://github.com/owner/repo/pull/7").unwrap();

    let diff = reader.read(&user, &pull_request).await.unwrap();

    assert_eq!(diff.patch, "diff --git a/file.txt b/file.txt\n");
    assert_eq!(diff.range.base.sha.as_deref(), Some("base-sha"));
    assert_eq!(diff.range.head.sha.as_deref(), Some("head-sha"));
}

#[test]
fn metadata_uses_the_prs_actual_base_and_head_including_a_fork() {
    let metadata: PullRequestMetadata = serde_json::from_value(serde_json::json!({
        "base": { "ref": "release/v2", "sha": "base-sha", "repo": { "full_name": "upstream/repo" } },
        "head": { "ref": "fix", "sha": "head-sha", "repo": { "full_name": "contributor/repo" } }
    })).unwrap();
    let base: GitRef = metadata.base.into();
    let head: GitRef = metadata.head.into();
    assert_eq!(base.name.as_deref(), Some("release/v2"));
    assert_eq!(base.sha.as_deref(), Some("base-sha"));
    assert_eq!(head.name.as_deref(), Some("fix"));
    assert_eq!(head.sha.as_deref(), Some("head-sha"));
}

#[test]
fn inaccessible_or_oversized_diffs_map_to_unavailable_states() {
    assert!(matches!(
        status_error(StatusCode::NOT_FOUND, ""),
        GithubPullRequestDiffError::NotFound
    ));
    assert!(matches!(
        status_error(StatusCode::FORBIDDEN, ""),
        GithubPullRequestDiffError::Unavailable
    ));
    assert!(matches!(
        status_error(StatusCode::UNAUTHORIZED, ""),
        GithubPullRequestDiffError::Unavailable
    ));
    assert!(matches!(
        status_error(StatusCode::NOT_ACCEPTABLE, ""),
        GithubPullRequestDiffError::TooLarge
    ));
    assert!(matches!(
        status_error(StatusCode::BAD_GATEWAY, ""),
        GithubPullRequestDiffError::Other(_)
    ));
}
