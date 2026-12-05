use axum::{body::to_bytes, http::StatusCode, response::IntoResponse};
use github_core::models::GithubError;

use super::GithubApiError;

#[tokio::test]
async fn installation_refusals_do_not_reveal_link_or_installation_state() {
    for error in [
        GithubError::Forbidden,
        GithubError::SetupUserNotLinked,
        GithubError::RepositoryUnavailable,
    ] {
        let response = GithubApiError::from(error).into_response();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let body = to_bytes(response.into_body(), 1024).await.unwrap();
        assert_eq!(body.as_ref(), br#"{"message":"forbidden"}"#);
    }
}

#[tokio::test]
async fn invalid_webhook_signatures_keep_the_unauthenticated_response() {
    let response = GithubApiError::from(GithubError::InvalidWebhookSignature).into_response();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(body.as_ref(), br#"{"message":"unauthenticated"}"#);
}
