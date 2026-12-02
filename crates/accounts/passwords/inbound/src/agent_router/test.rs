use super::*;
use crate::router::test::Authorization;
use crate::test_support::agent_vault::vault;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use passwords_core::agent::DirectoryAgent;
use std::sync::atomic::Ordering;
use tower::ServiceExt;

const PATH: &str = "/teams/00000000-0000-0000-0000-00000000007e/items/00000000-0000-0000-0000-000000000001/disclose";
/// The fake authorization's user for every non-agent token, including "key".
const KEY_USER: &str = "macro|synthetic@example.test";

/// The directory's record of the key's user as an agent of `team`.
fn key_user_agent(team: u128) -> DirectoryAgent {
    let user = macro_user_id::user_id::MacroUserIdStr::parse_from_str(KEY_USER)
        .unwrap()
        .into_owned();
    DirectoryAgent {
        agent_user_id: user.clone(),
        team_id: TeamId(Uuid::from_u128(team)),
        owner_user_id: user,
        enabled: true,
        computer_live: true,
    }
}

async fn send(
    app: Router,
    token: &str,
    wake: Option<&str>,
    body: &'static str,
) -> (StatusCode, serde_json::Value, Option<String>) {
    let mut request = Request::post(PATH)
        .header("authorization", format!("Bearer {token}"))
        .header("x-macro-passwords", "1")
        .header("content-type", "application/json");
    if let Some(wake) = wake {
        request = request.header(WAKE_HEADER, wake);
    }
    let response = app
        .oneshot(request.body(Body::from(body)).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let cache = response
        .headers()
        .get(CACHE_CONTROL)
        .map(|value| value.to_str().unwrap().to_owned());
    let bytes = to_bytes(response.into_body(), 1 << 16).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap(), cache)
}

fn app(vault: crate::test_support::agent_vault::Vault) -> Router {
    agent_router(AgentRouterState {
        service: Arc::new(vault.service),
        authorization: MacroAuthorizationState::new(Arc::new(Authorization)),
    })
}

#[tokio::test]
async fn flags_off_masks_malformed_bodies_and_wake_as_not_found() {
    let vault = vault();
    *vault.directory.agent.lock().unwrap() = Some(key_user_agent(0x7e));
    vault.availability.enabled.store(false, Ordering::SeqCst);
    let (status, body, cache) = send(app(vault), "key", None, "{not json").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, serde_json::json!({"code": "not_found"}));
    assert_eq!(cache.as_deref(), Some("private, no-store"));
}

#[tokio::test]
async fn only_user_api_keys_reach_agent_routes() {
    for token in ["session", "api", "agent", "internal"] {
        let (status, body, _) = send(app(vault()), token, None, "{}").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{token}");
        assert_eq!(body, serde_json::json!({"code": "unauthorized"}));
    }
}

#[tokio::test]
async fn typed_failures_keep_their_codes() {
    // An unknown caller has no rollout to evaluate: the same 404 as flags off.
    let (status, body, _) = send(app(vault()), "key", None, "{}").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, serde_json::json!({"code": "not_found"}));

    // An agent of another team, under its owner's rollout, is not admitted.
    let other_team = vault();
    *other_team.directory.agent.lock().unwrap() = Some(key_user_agent(0x99));
    let (status, body, _) = send(app(other_team), "key", None, "{}").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, serde_json::json!({"code": "invalid_agent"}));

    // An admitted key with a bad wake keeps its specific 400 code.
    let admitted = vault();
    *admitted.directory.agent.lock().unwrap() = Some(key_user_agent(0x7e));
    let (status, body, _) = send(app(admitted), "key", Some("not-a-uuid"), "{}").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body,
        serde_json::json!({"code": "invalid_session_attribution"})
    );
}

async fn json(app: Router, request: Request<Body>) -> (StatusCode, serde_json::Value) {
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1 << 16).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn flags_off_masks_an_oversized_body_as_not_found() {
    let vault = vault();
    *vault.directory.agent.lock().unwrap() = Some(key_user_agent(0x7e));
    vault.availability.enabled.store(false, Ordering::SeqCst);
    let request = Request::post(PATH)
        .header("authorization", "Bearer key")
        .header("x-macro-passwords", "1")
        .header("content-type", "application/json")
        .body(Body::from(vec![b' '; BODY_LIMIT + 1]))
        .unwrap();
    let (status, body) = json(app(vault), request).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, serde_json::json!({"code": "not_found"}));
}

#[tokio::test]
async fn a_missing_csrf_header_is_a_typed_forbidden() {
    let request = Request::post(PATH)
        .header("authorization", "Bearer key")
        .header("content-type", "application/json")
        .body(Body::from("{}"))
        .unwrap();
    let (status, body) = json(app(vault()), request).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, serde_json::json!({"code": "forbidden"}));
}

#[tokio::test]
async fn an_unprovisioned_team_vault_has_its_own_code() {
    let response = AgentApiError(AgentError::from(
        passwords_core::models::Error::NotProvisioned,
    ))
    .into_response();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1 << 16).await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
        serde_json::json!({"code": "vault_not_provisioned"})
    );
}

const FETCH: &str = "/teams/00000000-0000-0000-0000-00000000007e/items/00000000-0000-0000-0000-000000000001/credential";

#[tokio::test]
async fn a_fetch_without_the_delivery_header_is_not_found_before_admission() {
    let vault = vault();
    let directory = vault.directory.clone();
    let availability = vault.availability.clone();
    let request = Request::post(FETCH)
        .header("authorization", "Bearer key")
        .header("x-macro-passwords", "1")
        .header(WAKE_HEADER, Uuid::now_v7().to_string())
        .header("content-type", "application/json")
        .body(Body::from(r#"{"field":{"kind":"api","field":"secret"}}"#))
        .unwrap();
    let response = app(vault).oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        response.headers().get(CACHE_CONTROL).unwrap(),
        "private, no-store"
    );
    let bytes = to_bytes(response.into_body(), 1 << 16).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
        serde_json::json!({"code": "not_found"})
    );
    assert!(availability.evaluated.lock().unwrap().is_empty());
    assert_eq!(directory.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_fetch_with_the_delivery_header_reaches_admission() {
    // An agent of another team, under its owner's rollout, is not admitted.
    let other_team = vault();
    *other_team.directory.agent.lock().unwrap() = Some(key_user_agent(0x99));
    let request = Request::post(FETCH)
        .header("authorization", "Bearer key")
        .header("x-macro-passwords", "1")
        .header(CREDENTIAL_DELIVERY_HEADER, "1")
        .header(RUN_HEADER, Uuid::now_v7().to_string())
        .header("content-type", "application/json")
        .body(Body::from(r#"{"field":{"kind":"api","field":"secret"}}"#))
        .unwrap();
    let (status, body) = json(app(other_team), request).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, serde_json::json!({"code": "invalid_agent"}));
}

#[tokio::test]
async fn a_malformed_use_is_an_invalid_request_after_admission() {
    let admitted = vault();
    *admitted.directory.agent.lock().unwrap() = Some(key_user_agent(0x7e));
    let request = Request::post(FETCH)
        .header("authorization", "Bearer key")
        .header("x-macro-passwords", "1")
        .header(CREDENTIAL_DELIVERY_HEADER, "1")
        .header(WAKE_HEADER, Uuid::now_v7().to_string())
        .header("content-type", "application/json")
        .body(Body::from(
            r#"{"field":{"kind":"api","field":"secret"},"use":{"hosts":["http://api.example.com"],"scheme":"bearer"}}"#,
        ))
        .unwrap();
    let (status, body) = json(app(admitted), request).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body, serde_json::json!({"code": "invalid_request"}));
}
