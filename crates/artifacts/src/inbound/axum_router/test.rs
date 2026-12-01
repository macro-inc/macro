use axum::body::to_bytes;

use super::*;

async fn body(response: Response) -> serde_json::Value {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn a_link_only_refusal_carries_a_code_the_app_acts_on() {
    let response = ArtifactError::LinkOnly.into_response();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(body(response).await["code"], "link_only");

    // Any other refusal keeps the plain message, so the app shows no access.
    let response = ArtifactError::NoActingUser.into_response();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(body(response).await.get("code").is_none());
}
