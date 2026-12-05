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

const REQUESTS: &str = "/teams/00000000-0000-0000-0000-00000000007e/credential-requests";
const CHANNEL: &str = "00000000-0000-0000-0000-000000000c4a";

fn review_app(vault: crate::test_support::agent_vault::Vault) -> Router {
    review_router(AgentRouterState {
        service: Arc::new(vault.service),
        authorization: MacroAuthorizationState::new(Arc::new(Authorization)),
    })
}

fn ask_request(csrf: bool) -> Request<Body> {
    let mut request = Request::post(REQUESTS)
        .header("authorization", "Bearer key")
        .header(WAKE_HEADER, Uuid::now_v7().to_string())
        .header("content-type", "application/json");
    if csrf {
        request = request.header("x-macro-passwords", "1");
    }
    request
        .body(Body::from(format!(
            r#"{{"channelId":"{CHANNEL}","need":"login","host":"example.test","purpose":"Sign in"}}"#
        )))
        .unwrap()
}

/// An admitted key user in the channel, with one open request of its own.
async fn asked() -> (crate::test_support::agent_vault::Vault, Uuid) {
    let vault = vault();
    *vault.directory.agent.lock().unwrap() = Some(key_user_agent(0x7e));
    vault
        .channels
        .participants
        .lock()
        .unwrap()
        .insert(Uuid::parse_str(CHANNEL).unwrap(), vec![KEY_USER.into()]);
    let request = vault
        .service
        .request_credential(
            passwords_core::agent::service::AgentCall {
                key_user: macro_user_id::user_id::MacroUserIdStr::parse_from_str(KEY_USER)
                    .unwrap()
                    .into_owned(),
                team: TeamId(Uuid::from_u128(0x7e)),
                wake: Some(Uuid::now_v7().to_string()),
                run: None,
            },
            serde_json::from_str(&format!(
                r#"{{"channelId":"{CHANNEL}","need":"api_key","purpose":"Call the API"}}"#
            ))
            .map_err(|_| AgentError::Invalid),
        )
        .await
        .unwrap();
    let id = match request {
        CredentialRequested::Created(state) | CredentialRequested::Existing(state) => {
            state.request_id
        }
    };
    (vault, id)
}

#[tokio::test]
async fn an_agent_asks_with_csrf_and_reads_only_its_own_request() {
    let (vault, own) = asked().await;
    let foreign = Uuid::now_v7();
    {
        let mut requests = vault.agents.credential_requests.lock().unwrap();
        let mut other = requests[&own].clone();
        other.id = foreign;
        other.agent =
            macro_user_id::user_id::MacroUserIdStr::parse_from_str("macro|agent@example.test")
                .unwrap()
                .into_owned();
        requests.insert(foreign, other);
    }
    let app = app(vault);
    let (status, body) = json(app.clone(), ask_request(false)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, serde_json::json!({"code": "forbidden"}));

    let (status, body) = json(app.clone(), ask_request(true)).await;
    assert_eq!(status, StatusCode::CREATED);
    let mut keys: Vec<_> = body.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["expiresAt", "item", "requestId", "status"]);
    assert_eq!(body["status"], "open");
    assert_eq!(body["item"], serde_json::Value::Null);
    let (status, again) = json(app.clone(), ask_request(true)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again["requestId"], body["requestId"]);

    let read = |id: Uuid| {
        Request::get(format!("{REQUESTS}/{id}"))
            .header("authorization", "Bearer key")
            .header(WAKE_HEADER, Uuid::now_v7().to_string())
            .body(Body::empty())
            .unwrap()
    };
    let (status, mine) = json(app.clone(), read(own)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mine["requestId"], own.to_string());
    let (status, body) = json(app, read(foreign)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, serde_json::json!({"code": "not_found"}));
}

#[tokio::test]
async fn people_read_cards_as_members_and_answer_with_csrf() {
    let (vault, request) = asked().await;
    let path = format!("{REQUESTS}/{request}");
    let read = |token: &str| {
        Request::get(&path)
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap()
    };
    // A person outside the team sees nothing.
    let (status, body) = json(review_app(vault), read("session")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, serde_json::json!({"code": "not_found"}));

    // A member reads the card; an API key is no person.
    let (vault, request) = asked().await;
    vault
        .items
        .memberships
        .lock()
        .unwrap()
        .insert(KEY_USER.into(), vec![TeamId(Uuid::from_u128(0x7e))]);
    let app = review_app(vault);
    let path = format!("{REQUESTS}/{request}");
    let (status, body) = json(
        app.clone(),
        Request::get(&path)
            .header("authorization", "Bearer session")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let mut keys: Vec<_> = body.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "agentUserId",
            "answeredAt",
            "answeredBy",
            "canAnswer",
            "channelId",
            "expiresAt",
            "host",
            "itemId",
            "kind",
            "need",
            "purpose",
            "requestId",
            "status"
        ]
    );
    assert_eq!(body["kind"], "credential");
    assert_eq!(body["need"], "api_key");
    assert_eq!(body["canAnswer"], true);
    let (status, body) = json(
        app.clone(),
        Request::get(&path)
            .header("authorization", "Bearer key")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, serde_json::json!({"code": "forbidden"}));

    let (status, body) = json(
        app.clone(),
        Request::post(format!("{path}/decline"))
            .header("authorization", "Bearer session")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, serde_json::json!({"code": "forbidden"}));
    let (status, body) = json(
        app,
        Request::post(format!("{path}/decline"))
            .header("authorization", "Bearer session")
            .header("x-macro-passwords", "1")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "declined");
    assert_eq!(body["canAnswer"], false);
}
