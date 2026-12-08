use bytes::Bytes;
use http::{HeaderValue, Method, StatusCode, header};
use http_body_util::BodyExt as _;

use super::*;
use crate::client::test::{Mock, answer};

fn request(method: Method, uri: &str, body: &'static str) -> http::Request<Bytes> {
    http::Request::builder()
        .method(method)
        .uri(uri)
        .header(header::AUTHORIZATION, "Bearer user-token")
        .header("x-app", "1")
        .body(Bytes::from_static(body.as_bytes()))
        .expect("a request")
}

#[tokio::test]
async fn api_paths_go_byte_for_byte_under_the_providers_api() {
    let mock = Mock::start(Vec::new()).await;
    for (path, want) in [
        (
            "/v1/users?q=a%20b&x=1",
            "/proxy/linear/api/v1/users?q=a%20b&x=1",
        ),
        ("/", "/proxy/linear/api/"),
        ("/a%2Fb", "/proxy/linear/api/a%2Fb"),
        (
            "https://api.example.com/v2/x?y=1",
            "/proxy/linear/api/v2/x?y=1",
        ),
    ] {
        let uri: http::Uri = path.parse().expect("a uri");
        let url = mock.client.api_url("linear", &uri).expect("a url");
        assert_eq!(&url[url::Position::BeforePath..], want, "{path}");
    }
}

#[tokio::test]
async fn mcp_servers_are_reached_under_the_providers_mcp() {
    let mock = Mock::start(Vec::new()).await;
    let url = mock.client.mcp_url("google-drive", "drive").expect("a url");
    assert_eq!(
        &url[url::Position::BeforePath..],
        "/proxy/google-drive/mcp/drive"
    );
}

/// A provider id or server name is one path segment, never a way to name
/// another route.
#[tokio::test]
async fn provider_ids_and_server_names_that_are_not_one_segment_are_refused() {
    let mock = Mock::start(Vec::new()).await;
    let root: http::Uri = "/".parse().expect("a uri");
    for bad in ["", ".", "..", "a/b", "a?b", "a%2Fb", "a b"] {
        assert!(
            matches!(mock.client.api_url(bad, &root), Err(Error::Invalid(_))),
            "{bad}"
        );
        assert!(
            matches!(mock.client.mcp_url(bad, "drive"), Err(Error::Invalid(_))),
            "{bad}"
        );
        assert!(
            matches!(mock.client.mcp_url("drive", bad), Err(Error::Invalid(_))),
            "{bad}"
        );
    }
}

/// The URL type would resolve these, and the result could name another
/// route: refused, never sent.
#[tokio::test]
async fn proxy_paths_a_url_would_rewrite_are_refused() {
    let mock = Mock::start(Vec::new()).await;
    for path in [
        "/v1/../admin",
        "/..",
        "/../../grants/g2",
        "/v1/./x",
        "/v1/%2e%2e/admin",
        "/v1/%2E/x",
        "/v1/.%2e/admin",
        "/a?q=\"x\"",
        "/a{b}",
    ] {
        let Ok(uri) = path.parse::<http::Uri>() else {
            continue;
        };
        assert!(
            matches!(mock.client.api_url("linear", &uri), Err(Error::Invalid(_))),
            "{path}"
        );
    }
}

/// The grant's token replaces the caller's, the proof binds the token and
/// names the actor, a nonce demand is retried with the same body, and the
/// provider's answer streams back without hop-by-hop headers.
#[tokio::test]
async fn a_proxied_call_carries_the_grant_token_and_a_fresh_proof() {
    let mock = Mock::start(vec![
        answer(
            401,
            &[
                ("www-authenticate", r#"DPoP error="use_dpop_nonce""#),
                ("dpop-nonce", "rs-1"),
            ],
            "",
        ),
        answer(
            201,
            &[("x-vendor", "yes"), ("keep-alive", "timeout=5")],
            "made",
        ),
    ])
    .await;
    let actor = Actor {
        agent_id: Some("a1".into()),
        session_id: Some("s1".into()),
        routine_id: Some("r1".into()),
    };
    let response = mock
        .client
        .proxy(
            &Secret::new("grant-token"),
            &actor,
            "linear",
            request(Method::POST, "https://api.example.com/v1/items?x=%2F", "{}"),
        )
        .await
        .expect("an answer");
    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(
        response.headers().get("x-vendor"),
        Some(&HeaderValue::from_static("yes"))
    );
    assert_eq!(response.headers().get("keep-alive"), None);
    let body = response
        .into_body()
        .collect()
        .await
        .expect("a body")
        .to_bytes();
    assert_eq!(body, Bytes::from_static(b"made"));

    let seen = mock.seen();
    assert_eq!(seen.len(), 2);
    let sent = &seen[1];
    assert_eq!(sent.path_and_query, "/proxy/linear/api/v1/items?x=%2F");
    assert_eq!(sent.body, b"{}");
    assert_eq!(
        sent.headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok()),
        Some("DPoP grant-token")
    );
    // Refused by the proxy on these paths: never sent.
    assert_eq!(sent.headers.get(BASE_URL_OVERRIDE), None);
    assert_eq!(
        sent.headers.get("x-app"),
        Some(&HeaderValue::from_static("1"))
    );
    let (_, proof) = sent.proof();
    assert_eq!(proof["htm"], "POST");
    let url = mock.client.metadata().connector_proxy_endpoint.as_str();
    assert_eq!(proof["htu"], format!("{url}/linear/api/v1/items"));
    assert_eq!(proof["ath"], crate::jose::sha256_b64(b"grant-token"));
    assert_eq!(proof["nonce"], "rs-1");
    assert_eq!(proof["act"]["sub"], "agent:a1");
    assert_eq!(proof["session_id"], "s1");
    assert_eq!(proof["routine_id"], "r1");
}

#[tokio::test]
async fn the_connectors_errors_and_the_providers_401_are_told_apart() {
    let mock = Mock::start(vec![
        answer(
            409,
            &[("connector-error", "needs_reauth")],
            r#"{"NeedsReauth":"g1"}"#,
        ),
        answer(
            401,
            &[("www-authenticate", r#"DPoP error="invalid_token""#)],
            "",
        ),
        answer(
            401,
            &[("www-authenticate", r#"Bearer realm="vendor""#)],
            "nope",
        ),
        answer(
            429,
            &[("connector-error", "rate_limited")],
            r#"{"RateLimited":{"retry_after_secs":7}}"#,
        ),
    ])
    .await;
    let token = Secret::new("t");
    let actor = Actor::default();
    let call = || {
        mock.client
            .proxy(&token, &actor, "linear", request(Method::GET, "/me", ""))
    };
    assert_eq!(call().await.map(|_| ()), Err(Error::NeedsReauth));
    assert_eq!(call().await.map(|_| ()), Err(Error::InvalidToken));
    let vendor = call().await.expect("the provider's answer");
    assert_eq!(vendor.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        call().await.map(|_| ()),
        Err(Error::RateLimited {
            retry_after_secs: 7
        })
    );
}
