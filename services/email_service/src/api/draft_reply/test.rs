use super::*;
use axum::{body::Body, http::header::CONTENT_TYPE};

#[tokio::test]
async fn optional_json_null_body_uses_default_input() {
    let request = Request::builder()
        .method("POST")
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from("null"))
        .unwrap();
    let DraftReplyBody(input) = DraftReplyBody::from_request(request, &()).await.unwrap();
    assert!(input.instruction.is_none());
    assert!(input.current_draft.is_none());
}

#[tokio::test]
async fn legacy_web_request_accepts_empty_body_with_json_content_type() {
    let request = Request::builder()
        .method("POST")
        .header(CONTENT_TYPE, "application/json")
        .body(Body::empty())
        .unwrap();
    let DraftReplyBody(input) = DraftReplyBody::from_request(request, &()).await.unwrap();
    assert!(input.instruction.is_none());
    assert!(input.current_draft.is_none());
}

#[tokio::test]
async fn bodyless_internal_request_needs_no_content_type() {
    let request = Request::builder()
        .method("POST")
        .body(Body::empty())
        .unwrap();
    let DraftReplyBody(input) = DraftReplyBody::from_request(request, &()).await.unwrap();
    assert!(input.instruction.is_none());
    assert!(input.current_draft.is_none());
}

#[tokio::test]
async fn json_request_preserves_instruction_and_current_draft() {
    let request = Request::builder()
        .method("POST")
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(
            r#"{"instruction":"Make it shorter","current_draft":"My edited reply"}"#,
        ))
        .unwrap();
    let DraftReplyBody(input) = DraftReplyBody::from_request(request, &()).await.unwrap();
    assert_eq!(input.instruction.as_deref(), Some("Make it shorter"));
    assert_eq!(input.current_draft.as_deref(), Some("My edited reply"));
}

#[tokio::test]
async fn malformed_nonempty_body_is_rejected() {
    let request = Request::builder()
        .method("POST")
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from("{"))
        .unwrap();
    let response = DraftReplyBody::from_request(request, &())
        .await
        .err()
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn nonempty_body_still_requires_json_content_type() {
    let request = Request::builder()
        .method("POST")
        .header(CONTENT_TYPE, "text/plain")
        .body(Body::from("{}"))
        .unwrap();
    let response = DraftReplyBody::from_request(request, &())
        .await
        .err()
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
}
