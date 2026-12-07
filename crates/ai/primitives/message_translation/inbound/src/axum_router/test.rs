//! Status mapping for translation failures.
use axum::{http::StatusCode, response::IntoResponse};
use message_translation_core::TranslationError;

use super::TranslationFailure;

#[tokio::test]
async fn translation_turned_off_for_the_caller_is_not_found() {
    let response = TranslationFailure::from(TranslationError::Disabled).into_response();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let body = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .expect("body reads");
    assert_eq!(&body[..], br#"{"code":"not_found"}"#);
}
