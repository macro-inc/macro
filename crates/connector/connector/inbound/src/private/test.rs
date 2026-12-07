use axum::body::Body;
use connector_core::model::{
    ConnectTarget, ConnectionId, ERROR_HEADER, Error, ProviderId, SessionId,
};
use http::{Request, StatusCode, header};
use serde_json::{Value, json};

use crate::private::{NOT_JSON, WRONG_JSON};
use crate::private_router;
use crate::test::{
    BOB_TOKEN, OUTAGE_TOKEN, Seen, Stub, alice, assert_service_error, bob, body_bytes, edge, send,
};

const ALICE: &str = "Bearer alice-token";

fn authorized(builder: http::request::Builder) -> http::request::Builder {
    builder.header(header::AUTHORIZATION, ALICE)
}

async fn json_body(response: axum::response::Response) -> Value {
    serde_json::from_slice(&body_bytes(response).await).unwrap()
}

#[tokio::test]
async fn providers_lists_the_catalog() {
    let stub = std::sync::Arc::new(Stub::default());
    let response = send(
        private_router(edge(&stub)),
        authorized(Request::get("/providers"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body[0]["id"], "notion");
    assert_eq!(body[0]["kind"], "api");
    assert!(matches!(stub.seen()[..], [Seen::Providers]));
}

#[tokio::test]
async fn begin_starts_a_flow_for_a_catalog_provider() {
    let stub = std::sync::Arc::new(Stub::default());
    let response = send(
        private_router(edge(&stub)),
        authorized(Request::post("/connect/notion"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"scopes": ["read"], "callback_url": "https://macro.example/done"})
                    .to_string(),
            ))
            .unwrap(),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["id"], "s-1");
    assert_eq!(body["url"], "https://connect.example/connect/s-1");

    let [
        Seen::Begin {
            user,
            target,
            options,
        },
    ] = &stub.seen()[..]
    else {
        panic!("expected one begin");
    };
    assert_eq!(user, &alice());
    assert_eq!(
        target,
        &ConnectTarget::Provider(ProviderId("notion".into()))
    );
    assert_eq!(options.callback_url.as_str(), "https://macro.example/done");
    assert_eq!(options.scopes[0].0, "read");
}

#[tokio::test]
async fn begin_starts_a_flow_for_an_mcp_server_named_by_url() {
    let stub = std::sync::Arc::new(Stub::default());
    let response = send(
        private_router(edge(&stub)),
        authorized(Request::post("/connect"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({
                    "mcp_server": "https://mcp.example.com/mcp",
                    "scopes": [],
                    "callback_url": "https://macro.example/done",
                })
                .to_string(),
            ))
            .unwrap(),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let [Seen::Begin { target, .. }] = &stub.seen()[..] else {
        panic!("expected one begin");
    };
    assert_eq!(
        target,
        &ConnectTarget::McpServer("https://mcp.example.com/mcp".parse().unwrap())
    );
}

#[tokio::test]
async fn a_bad_body_is_invalid_with_the_error_header() {
    let stub = std::sync::Arc::new(Stub::default());
    let response = send(
        private_router(edge(&stub)),
        authorized(Request::post("/connect/notion"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{\"scopes\": 7}"))
            .unwrap(),
    )
    .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(response.headers().contains_key(ERROR_HEADER));
    let body: Error = serde_json::from_slice(&body_bytes(response).await).unwrap();
    assert!(matches!(body, Error::Invalid(_)));
    assert!(stub.seen().is_empty());
}

#[tokio::test]
async fn session_reports_how_a_flow_ended() {
    let stub = std::sync::Arc::new(Stub::default());
    let response = send(
        private_router(edge(&stub)),
        authorized(Request::get("/sessions/s-1"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["Connected"]["id"], "c-1");

    let [Seen::Session { user, id }] = &stub.seen()[..] else {
        panic!("expected one session");
    };
    assert_eq!(user, &alice());
    assert_eq!(id, &SessionId("s-1".into()));
}

#[tokio::test]
async fn connections_list_get_and_disconnect() {
    let stub = std::sync::Arc::new(Stub::default());
    let router = private_router(edge(&stub));

    let listed = send(
        router.clone(),
        authorized(Request::get("/connections"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(listed.status(), StatusCode::OK);
    assert_eq!(json_body(listed).await[0]["id"], "c-1");

    let got = send(
        router.clone(),
        authorized(Request::get("/connections/c-7"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(got.status(), StatusCode::OK);
    assert_eq!(json_body(got).await["account"]["label"], "Acme workspace");

    let removed = send(
        router,
        authorized(Request::delete("/connections/c-7"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(removed.status(), StatusCode::OK);
    assert_eq!(
        json_body(removed).await,
        serde_json::json!({ "revoke": "not_revocable" })
    );

    let seen = stub.seen();
    assert!(matches!(&seen[0], Seen::List { user } if user == &alice()));
    assert!(
        matches!(&seen[1], Seen::Get { user, id } if user == &alice() && id == &ConnectionId("c-7".into()))
    );
    assert!(
        matches!(&seen[2], Seen::Disconnect { user, id } if user == &alice() && id == &ConnectionId("c-7".into()))
    );
}

#[tokio::test]
async fn every_private_route_refuses_a_missing_or_refused_token() {
    let routes = [
        ("GET", "/providers"),
        ("POST", "/connect/notion"),
        ("POST", "/connect"),
        ("GET", "/sessions/s-1"),
        ("GET", "/connections"),
        ("GET", "/connections/c-1"),
        ("DELETE", "/connections/c-1"),
        ("GET", "/connections/c-1/proxy/v1/search"),
        ("POST", "/connections/c-1/proxy"),
    ];
    let authorizations = [None, Some("Bearer wrong-token"), Some("Basic YWxpY2U6cHc=")];

    for (method, path) in routes {
        for authorization in authorizations {
            let stub = std::sync::Arc::new(Stub::default());
            let mut request = Request::builder().method(method).uri(path);
            if let Some(value) = authorization {
                request = request.header(header::AUTHORIZATION, value);
            }
            let response = send(
                private_router(edge(&stub)),
                request
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await;

            assert_eq!(response.headers()[header::WWW_AUTHENTICATE], "Bearer");
            let body: Error =
                serde_json::from_slice(&body_bytes_of(response, method, path).await).unwrap();
            assert!(matches!(body, Error::Invalid(_)));
            assert!(stub.seen().is_empty(), "{method} {path} reached a port");
        }
    }
}

/// The body of a 401, after checking its status and header.
async fn body_bytes_of(
    response: axum::response::Response,
    method: &str,
    path: &str,
) -> bytes::Bytes {
    assert_eq!(
        response.status(),
        StatusCode::UNAUTHORIZED,
        "{method} {path}"
    );
    assert!(response.headers().contains_key(ERROR_HEADER));
    body_bytes(response).await
}

#[tokio::test]
async fn an_auth_outage_is_unavailable_not_unauthorized() {
    let stub = std::sync::Arc::new(Stub::default());
    let response = send(
        private_router(edge(&stub)),
        Request::get("/connections")
            .header(header::AUTHORIZATION, format!("Bearer {OUTAGE_TOKEN}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    assert_service_error(
        response,
        StatusCode::SERVICE_UNAVAILABLE,
        &Error::Unavailable,
    )
    .await;
    assert!(stub.seen().is_empty());
}

#[tokio::test]
async fn the_user_comes_only_from_the_token() {
    let stub = std::sync::Arc::new(Stub::default());
    let router = private_router(edge(&stub));
    let alice_id = alice().to_string();

    // Bob's token, with Alice named everywhere else a caller could put her.
    let begun = send(
        router.clone(),
        Request::post(format!("/connect/notion?user={alice_id}"))
            .header(header::AUTHORIZATION, format!("Bearer {BOB_TOKEN}"))
            .header("x-macro-user", alice_id.as_str())
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"user": alice_id, "scopes": [], "callback_url": "https://macro.example/done"})
                    .to_string(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(begun.status(), StatusCode::OK);

    let listed = send(
        router,
        Request::get(format!("/connections?user={alice_id}"))
            .header(header::AUTHORIZATION, format!("Bearer {BOB_TOKEN}"))
            .header("x-macro-user", alice_id.as_str())
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(listed.status(), StatusCode::OK);
    assert_eq!(json_body(listed).await[0]["user"], bob().to_string());

    let seen = stub.seen();
    assert!(matches!(&seen[0], Seen::Begin { user, .. } if user == &bob()));
    assert!(matches!(&seen[1], Seen::List { user } if user == &bob()));
}

#[tokio::test]
async fn confirm_passes_the_token_user_and_code_and_answers_the_connection() {
    let stub = std::sync::Arc::new(Stub::default());
    let response = send(
        private_router(edge(&stub)),
        Request::post("/sessions/s-1/confirm")
            .header(header::AUTHORIZATION, format!("Bearer {BOB_TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({"code": "one-time-code"}).to_string()))
            .unwrap(),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["id"], "c-1");
    let [Seen::Confirm { user, id, code }] = &stub.seen()[..] else {
        panic!("expected one confirm");
    };
    assert_eq!(user, &bob());
    assert_eq!(id, &SessionId("s-1".into()));
    assert_eq!(code, "one-time-code");
}

#[tokio::test]
async fn confirm_without_a_token_is_401_and_calls_nothing() {
    let stub = std::sync::Arc::new(Stub::default());
    let response = send(
        private_router(edge(&stub)),
        Request::post("/sessions/s-1/confirm")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({"code": "one-time-code"}).to_string()))
            .unwrap(),
    )
    .await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(response.headers()[header::WWW_AUTHENTICATE], "Bearer");
    assert!(stub.seen().is_empty());
}

#[tokio::test]
async fn confirm_maps_a_wrong_code_and_a_foreign_session_as_usual() {
    for (error, status) in [
        (Error::Invalid("wrong code".into()), StatusCode::BAD_REQUEST),
        (Error::NotFound, StatusCode::NOT_FOUND),
    ] {
        let stub = Stub::failing(error.clone());
        let response = send(
            private_router(edge(&stub)),
            authorized(Request::post("/sessions/s-1/confirm"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({"code": "c"}).to_string()))
                .unwrap(),
        )
        .await;
        assert_service_error(response, status, &error).await;
    }
}

/// A body that isn't the route's JSON is a fixed `Invalid`: serde's text
/// could quote the body (here, a code) back.
#[tokio::test]
async fn a_rejected_body_is_a_fixed_message_that_quotes_nothing() {
    let cases = [
        (
            "application/json",
            "{\"cod\": \"leaked-secret-value\"}",
            WRONG_JSON,
        ),
        (
            "application/json",
            "{\"code\": leaked-secret-value",
            WRONG_JSON,
        ),
        ("text/plain", "leaked-secret-value", NOT_JSON),
    ];
    for (content_type, body, message) in cases {
        let stub = std::sync::Arc::new(Stub::default());
        let response = send(
            private_router(edge(&stub)),
            authorized(Request::post("/sessions/s-1/confirm"))
                .header(header::CONTENT_TYPE, content_type)
                .body(Body::from(body))
                .unwrap(),
        )
        .await;

        let text = String::from_utf8(body_bytes(response).await.to_vec()).unwrap();
        assert!(!text.contains("leaked"), "{text}");
        let error: Error = serde_json::from_str(&text).unwrap();
        assert_eq!(error, Error::Invalid(message.into()));
        assert!(stub.seen().is_empty());
    }
}
