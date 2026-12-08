use super::*;
use axum::body::Body;
use connectors_core::models::ClientJwk;
use tower::ServiceExt as _;

fn key(kid: &str) -> ClientJwk {
    ClientJwk {
        kty: "EC".to_owned(),
        crv: "P-256".to_owned(),
        x: "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU".to_owned(),
        y: "x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0".to_owned(),
        kid: kid.to_owned(),
        key_use: "sig".to_owned(),
        alg: "ES256".to_owned(),
    }
}

async fn get_jwks(router: Router) -> (StatusCode, axum::http::HeaderMap, serde_json::Value) {
    let response = router
        .oneshot(
            axum::http::Request::get(CLIENT_JWKS_PATH)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, headers, body)
}

#[tokio::test]
async fn publishes_every_key_with_public_members_only() {
    let jwks = ClientJwks {
        keys: vec![key("current-key"), key("next-key")],
    };
    let (status, headers, body) = get_jwks(client_jwks_router(Some(jwks))).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CACHE_CONTROL], "public, max-age=300");
    let keys = body["keys"].as_array().unwrap();
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0]["kid"], "current-key");
    assert_eq!(keys[1]["kid"], "next-key");
    for key in keys {
        let mut members: Vec<&str> = key
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        members.sort_unstable();
        assert_eq!(members, ["alg", "crv", "kid", "kty", "use", "x", "y"]);
        assert_eq!(key["use"], "sig");
        assert_eq!(key["alg"], "ES256");
    }
}

#[tokio::test]
async fn without_keys_to_publish_it_is_not_found() {
    let (status, _, _) = get_jwks(client_jwks_router(None)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
