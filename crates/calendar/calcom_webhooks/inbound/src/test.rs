use super::*;

#[tokio::test]
async fn webhook_rejections_keep_the_public_status_and_body_contract() {
    for (error, expected_status, expected_body) in [
        (
            CalError::InvalidWebhookSignature,
            StatusCode::UNAUTHORIZED,
            r#"{"message":"unauthenticated"}"#,
        ),
        (
            CalError::InvalidPayload,
            StatusCode::BAD_REQUEST,
            r#"{"message":"invalid webhook payload"}"#,
        ),
        (
            CalError::UnsupportedEvent("not-handled".to_string()),
            StatusCode::NO_CONTENT,
            "",
        ),
        (
            CalError::Internal(rootcause::report!("private adapter detail")),
            StatusCode::INTERNAL_SERVER_ERROR,
            r#"{"message":"internal server error occurred"}"#,
        ),
    ] {
        let response = CalApiError(error).into_response();
        assert_eq!(response.status(), expected_status);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("response body");
        assert_eq!(body.as_ref(), expected_body.as_bytes());
    }
}
