use super::*;
use std::time::Duration;

#[test]
fn a_busy_inbox_answers_service_unavailable_with_a_retry_time() {
    let response = AttachmentApiError(AttachmentError::Contended).into_response();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(response.headers()[RETRY_AFTER], "5");
}

#[test]
fn a_stale_draft_keeps_its_conflict() {
    let response = AttachmentApiError(AttachmentError::DeliveryConflict).into_response();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert!(response.headers().get(RETRY_AFTER).is_none());
}

#[test]
fn a_rate_limit_says_when_to_retry_in_whole_seconds() {
    let response = AttachmentApiError(AttachmentError::RateLimited {
        retry_after: Some(Duration::from_millis(1_200)),
    })
    .into_response();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(response.headers()[RETRY_AFTER], "2");

    let unknown =
        AttachmentApiError(AttachmentError::RateLimited { retry_after: None }).into_response();
    assert_eq!(unknown.headers()[RETRY_AFTER], "1");
}
