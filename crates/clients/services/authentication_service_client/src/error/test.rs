use std::time::Duration;

use agent_attribution::scope::ArtifactScope;
use shared_types::authentication::artifact_credential::ArtifactCredentialRequest;
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::AuthServiceClient;

/// The details say why under reqwest's own message, which alone says only
/// that the request failed.
#[test]
fn a_failed_request_names_its_causes() {
    let error = reqwest::Client::new()
        .get("http://[::1")
        .build()
        .expect_err("not a URL");
    let own = error.to_string();

    let AuthServiceClientError::RequestBuildError { details } = send_failure(error) else {
        panic!("a request error");
    };

    assert!(details.starts_with(&own), "{details}");
    assert!(details.len() > own.len(), "{details}");
}

#[tokio::test]
async fn lifetime_bounds_are_checked_before_sending_whole_seconds() {
    let server = MockServer::start().await;
    let client = AuthServiceClient::new("test-key".to_owned(), server.uri());

    for lifetime in [Duration::from_secs(59), Duration::from_millis(900_500)] {
        assert!(matches!(
            client
                .issue_artifact_credential(
                    "macro|viewer@example.com",
                    uuid::Uuid::nil(),
                    ArtifactScope::View,
                    lifetime,
                )
                .await,
            Err(AuthServiceClientError::InvalidRequest { .. })
        ));
    }
    assert!(server.received_requests().await.unwrap().is_empty());

    for seconds in [60, 900] {
        Mock::given(method("POST"))
            .and(path("/internal/artifact_credential"))
            .and(body_json(ArtifactCredentialRequest {
                macro_user_id: "macro|viewer@example.com".to_owned(),
                artifact_id: uuid::Uuid::nil(),
                scope: ArtifactScope::View,
                lifetime_seconds: seconds,
            }))
            .respond_with(ResponseTemplate::new(404))
            .expect(1)
            .mount(&server)
            .await;

        assert!(matches!(
            client
                .issue_artifact_credential(
                    "macro|viewer@example.com",
                    uuid::Uuid::nil(),
                    ArtifactScope::View,
                    Duration::from_secs(seconds),
                )
                .await,
            Err(AuthServiceClientError::NotFound)
        ));
    }
}

#[tokio::test]
async fn issuer_rejection_is_distinct_from_issuer_failure() {
    let server = MockServer::start().await;
    let client = AuthServiceClient::new("test-key".to_owned(), server.uri());
    let request = || {
        client.issue_artifact_credential(
            "macro|viewer@example.com",
            uuid::Uuid::nil(),
            ArtifactScope::View,
            Duration::from_secs(60),
        )
    };

    let rejection = Mock::given(method("POST"))
        .and(path("/internal/artifact_credential"))
        .respond_with(ResponseTemplate::new(400).set_body_string("invalid macro user id"))
        .mount_as_scoped(&server)
        .await;
    assert!(matches!(
        request().await,
        Err(AuthServiceClientError::InvalidRequest { details }) if details == "invalid macro user id"
    ));
    drop(rejection);

    Mock::given(method("POST"))
        .and(path("/internal/artifact_credential"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    assert!(matches!(
        request().await,
        Err(AuthServiceClientError::InternalServerError { .. })
    ));
}
