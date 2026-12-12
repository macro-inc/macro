use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::{Body, Bytes};
use axum::http::header::{AUTHORIZATION, COOKIE};
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use macro_auth::middleware::decode_jwt::{JwtValidationArgs, MacroAccessToken};
use macro_env::Environment;
use serde_json::{Value, json};
use tower::ServiceExt;
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::MacroAuthJwtValidator,
};

use super::{health, mount_at_root_and_prefix, *};

const ACCESS_TOKEN_COOKIE: &str = "macro-access-token";
const INTERNAL_API_KEY_HEADER: &str = "x-internal-auth-key";
const TEST_INTERNAL_API_KEY: &str = "test-internal-key";
const TEST_USER_ID: &str = "macro|image-proxy-test@example.com";

fn test_context() -> ApiContext {
    let authorization_service = MacroAuthorizationServiceImpl::new(
        MacroAuthJwtValidator::new(JwtValidationArgs::new_testing()),
        InternalAuthConfig {
            api_key: TEST_INTERNAL_API_KEY.to_string(),
            default_user_id: None,
        },
        macro_authorization_core::ports::NoBotAuthorizer,
        macro_authorization_core::ports::NoUserApiKeyAuthorizer,
    );

    ApiContext {
        logo_service: crate::domain::LogoService::new(crate::outbound::FaviconProvider(
            crate::outbound::remote_image::build_http_client().expect("test favicon client"),
        )),
        authorization_state: MacroAuthorizationState::new(Arc::new(authorization_service)),
        environment: Environment::Production,
        http_client: proxy::build_http_client().expect("test HTTP client should build"),
        jwt_validation_args: JwtValidationArgs::new_testing(),
    }
}

fn access_token(expiration: usize) -> String {
    let claims = MacroAccessToken {
        aud: String::new(),
        exp: expiration,
        tid: "test-tenant".to_string(),
        iss: String::new(),
        email: "image-proxy-test@example.com".to_string(),
        fusion_user_id: "test-fusion-user".to_string(),
        macro_user_id: TEST_USER_ID.to_string(),
        macro_organization_id: None,
        root_macro_id: None,
    };
    let mut header = Header::new(Algorithm::HS256);
    header.kid = Some("test-access-token".to_string());

    jsonwebtoken::encode(&header, &claims, &EncodingKey::from_secret(b""))
        .expect("test access token should encode")
}

fn valid_expiration() -> usize {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after the Unix epoch")
        .as_secs() as usize
        + 3_600
}

fn proxy_request(uri: &str) -> axum::http::request::Builder {
    Request::get(uri).header("x-forwarded-for", "203.0.113.1")
}

async fn send(request: Request<Body>) -> (StatusCode, Bytes) {
    let response = app(test_context())
        .oneshot(request)
        .await
        .expect("application should return a response");
    let status = response.status();
    let body = response
        .into_body()
        .collect()
        .await
        .expect("response body should collect")
        .to_bytes();

    (status, body)
}

fn assert_json_response(
    response: (StatusCode, Bytes),
    expected_status: StatusCode,
    expected_body: Value,
) {
    assert_eq!(response.0, expected_status);
    assert_eq!(
        serde_json::from_slice::<Value>(&response.1).expect("response should contain JSON"),
        expected_body
    );
}

#[tokio::test]
async fn proxy_rejects_missing_credentials() {
    let request = proxy_request("/proxy?url=http://127.0.0.1/image.png")
        .body(Body::empty())
        .unwrap();

    assert_json_response(
        send(request).await,
        StatusCode::UNAUTHORIZED,
        json!({ "message": "unauthorized" }),
    );
}

#[tokio::test]
async fn logos_require_authentication_and_reject_non_domains() {
    for path in [
        "/logos?domain=example.com",
        "/image-proxy/logos?domain=example.com",
    ] {
        let request = Request::get(path).body(Body::empty()).unwrap();
        assert_eq!(send(request).await.0, StatusCode::UNAUTHORIZED);
    }
    let token = access_token(valid_expiration());
    let request = Request::get("/logos?domain=127.0.0.1")
        .header(COOKIE, format!("{ACCESS_TOKEN_COOKIE}={token}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(request).await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn proxy_error_responses_are_sandboxed() {
    for (uri, status) in [
        (
            "/proxy?url=http://127.0.0.1/image.png",
            StatusCode::UNAUTHORIZED,
        ),
        ("/image-proxy/proxy", StatusCode::UNAUTHORIZED),
        ("/proxy/unknown", StatusCode::NOT_FOUND),
    ] {
        let response = app(test_context())
            .oneshot(proxy_request(uri).body(Body::empty()).unwrap())
            .await
            .expect("application should return a response");

        assert_eq!(response.status(), status, "{uri}");
        let headers = response.headers();
        assert_eq!(headers["x-content-type-options"], "nosniff", "{uri}");
        assert_eq!(
            headers["content-security-policy"],
            "default-src 'none'; style-src 'unsafe-inline'; sandbox",
            "{uri}"
        );
    }
}

#[tokio::test]
async fn authentication_precedes_proxy_query_validation() {
    for uri in ["/proxy", "/proxy?url=not-a-url"] {
        let request = proxy_request(uri).body(Body::empty()).unwrap();

        assert_json_response(
            send(request).await,
            StatusCode::UNAUTHORIZED,
            json!({ "message": "unauthorized" }),
        );
    }
}

#[tokio::test]
async fn proxy_rejects_malformed_bearer_credentials() {
    let request = proxy_request("/proxy?url=http://127.0.0.1/image.png")
        .header(AUTHORIZATION, "Bearer not-a-token")
        .body(Body::empty())
        .unwrap();

    assert_json_response(
        send(request).await,
        StatusCode::UNAUTHORIZED,
        json!({ "message": "unauthorized" }),
    );
}

#[tokio::test]
async fn proxy_rejects_expired_credentials() {
    let token = access_token(1);
    let request = proxy_request("/proxy?url=http://127.0.0.1/image.png")
        .header(AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();

    assert_json_response(
        send(request).await,
        StatusCode::UNAUTHORIZED,
        json!({ "message": "jwt expired" }),
    );
}

#[tokio::test]
async fn valid_cookie_credentials_reach_loopback_ssrf_rejection() {
    let token = access_token(valid_expiration());
    let request = proxy_request("/proxy?url=http://127.0.0.1/image.png")
        .header(COOKIE, format!("{ACCESS_TOKEN_COOKIE}={token}"))
        .body(Body::empty())
        .unwrap();
    let (status, body) = send(request).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        body,
        "requests to private/internal IPs are not allowed".as_bytes()
    );
}

#[tokio::test]
async fn proxy_rejects_internal_credentials_without_an_acting_user() {
    let request = proxy_request("/proxy?url=http://127.0.0.1/image.png")
        .header(INTERNAL_API_KEY_HEADER, TEST_INTERNAL_API_KEY)
        .body(Body::empty())
        .unwrap();

    assert_json_response(
        send(request).await,
        StatusCode::UNAUTHORIZED,
        json!({ "message": "unauthorized" }),
    );
}

#[tokio::test]
async fn proxy_serves_in_network_callers_without_a_forwarded_address() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(serve(listener, test_context()));

    let response = reqwest::Client::new()
        .get(format!("http://{address}/proxy"))
        .query(&[("url", "http://127.0.0.1/image.png")])
        .header(INTERNAL_API_KEY_HEADER, TEST_INTERNAL_API_KEY)
        .header("x-internal-macro-user-id", TEST_USER_ID)
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn health_remains_public() {
    for path in ["/health", "/image-proxy/health"] {
        let request = Request::get(path).body(Body::empty()).unwrap();
        let (status, _) = send(request).await;

        assert_eq!(status, StatusCode::OK, "{path}");
    }
}

#[tokio::test]
async fn health_is_reachable_at_root_and_gateway_prefix() {
    for path in ["/health", "/image-proxy/health"] {
        let response = mount_at_root_and_prefix(health::router())
            .oneshot(
                Request::builder()
                    .uri(path)
                    .method("GET")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK, "{path}");
    }
}

#[tokio::test]
async fn unprefixed_unknown_path_is_not_rewritten_onto_the_prefix() {
    let response = mount_at_root_and_prefix(health::router())
        .oneshot(
            Request::builder()
                .uri("/missing")
                .method("GET")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn prefixed_proxy_reaches_existing_auth() {
    let request = proxy_request("/image-proxy/proxy?url=http://127.0.0.1/image.png")
        .body(Body::empty())
        .unwrap();

    assert_json_response(
        send(request).await,
        StatusCode::UNAUTHORIZED,
        json!({ "message": "unauthorized" }),
    );
}

#[tokio::test]
async fn generic_proxy_preserves_authenticated_error_contract_at_both_mounts() {
    let token = access_token(valid_expiration());
    for prefix in ["", "/image-proxy"] {
        for credential in [AUTHORIZATION, COOKIE] {
            for (query, status, body) in [
                (
                    "url=ftp%3A%2F%2Fexample.com%2Fimage.png",
                    StatusCode::BAD_REQUEST,
                    "only http/https URLs are allowed",
                ),
                (
                    "url=http%3A%2F%2F127.0.0.1%2Fimage.png",
                    StatusCode::FORBIDDEN,
                    "requests to private/internal IPs are not allowed",
                ),
            ] {
                let value = if credential == AUTHORIZATION {
                    format!("Bearer {token}")
                } else {
                    format!("{ACCESS_TOKEN_COOKIE}={token}")
                };
                let request = proxy_request(&format!("{prefix}/proxy?{query}"))
                    .header(credential.clone(), value)
                    .body(Body::empty())
                    .unwrap();
                let response = app(test_context()).oneshot(request).await.unwrap();
                assert_eq!(response.status(), status);
                assert_eq!(
                    response.headers()["content-type"],
                    "text/plain; charset=utf-8"
                );
                // Both refusals are the URL's to settle, so the browser keeps them.
                assert_eq!(
                    response.headers()["cache-control"],
                    super::proxy::REFUSAL_CACHE_CONTROL
                );
                assert_eq!(
                    response.into_body().collect().await.unwrap().to_bytes(),
                    body
                );
            }
        }
    }
}

#[tokio::test]
async fn generic_proxy_http_success_and_ua_retries_preserve_deployed_contract() {
    use axum::http::header::USER_AGENT;
    use axum::response::Response;

    // An explicit local HTTP proxy keeps all traffic on loopback while the
    // real generic handler still preflights the public upstream IP. The
    // production client and both DNS guards remain untouched.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (captured_tx, mut captured_rx) = tokio::sync::mpsc::unbounded_channel();
    let upstream = axum::Router::new().fallback(move |request: Request<Body>| {
        let captured_tx = captured_tx.clone();
        async move {
            let with_ua = request.headers().contains_key(USER_AGENT);
            let path = request.uri().path();
            let (status, content_type, body) = if path == "/status-retry" && with_ua {
                (
                    StatusCode::FORBIDDEN,
                    "text/plain",
                    Bytes::from_static(b"denied"),
                )
            } else if path == "/mime-retry" && with_ua {
                (
                    StatusCode::OK,
                    "text/html",
                    Bytes::from_static(b"challenge"),
                )
            } else {
                (
                    StatusCode::PARTIAL_CONTENT,
                    "image/png; charset=binary",
                    Bytes::from_static(b"\x89PNG\r\n\x1a\nimage"),
                )
            };
            captured_tx
                .send((request.uri().clone(), request.headers().clone()))
                .unwrap();
            Response::builder()
                .status(status)
                .header("content-type", content_type)
                .header("cache-control", "private, max-age=0")
                .header("set-cookie", "upstream-cookie=fixture")
                .header("x-upstream-only", "fixture")
                .body(Body::from(body))
                .unwrap()
        }
    });
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(async move {
        axum::serve(listener, upstream)
            .with_graceful_shutdown(async {
                let _ = shutdown_rx.await;
            })
            .await
            .unwrap();
    });
    let mut context = test_context();
    context.http_client = reqwest::Client::builder()
        .proxy(reqwest::Proxy::http(format!("http://{address}")).unwrap())
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap();
    let token = access_token(valid_expiration());
    for prefix in ["", "/image-proxy"] {
        for path in ["image", "status-retry", "mime-retry"] {
            let request = proxy_request(&format!(
                "{prefix}/proxy?url=http%3A%2F%2F8.8.8.8%2F{path}%3Fsignature%3Da%252Bb"
            ))
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .header(COOKIE, "browser-only=fixture")
            .body(Body::empty())
            .unwrap();
            let response = app(context.clone()).oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{prefix}/{path}");
            assert_eq!(
                response.headers()["content-type"],
                "image/png; charset=binary"
            );
            assert_eq!(
                response.headers()["cache-control"],
                "public, max-age=31536000, immutable"
            );
            assert_eq!(
                response.headers()["cross-origin-resource-policy"],
                "cross-origin"
            );
            assert!(!response.headers().contains_key("set-cookie"));
            assert!(!response.headers().contains_key("x-upstream-only"));
            assert_eq!(
                response.into_body().collect().await.unwrap().to_bytes(),
                &b"\x89PNG\r\n\x1a\nimage"[..]
            );
            let attempts = if path == "image" { 1 } else { 2 };
            for attempt in 0..attempts {
                let (uri, headers) = captured_rx.try_recv().unwrap();
                assert_eq!(
                    uri.to_string(),
                    format!("http://8.8.8.8/{path}?signature=a%2Bb")
                );
                assert!(!headers.contains_key(AUTHORIZATION));
                assert!(!headers.contains_key(COOKIE));
                if attempt == 0 {
                    assert_eq!(
                        headers[USER_AGENT],
                        "Mozilla/5.0 (compatible; MacroImageProxy/1.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36"
                    );
                } else {
                    assert!(!headers.contains_key(USER_AGENT));
                }
            }
            assert!(matches!(
                captured_rx.try_recv(),
                Err(tokio::sync::mpsc::error::TryRecvError::Empty)
            ));
        }
    }
    shutdown_tx.send(()).unwrap();
    server.await.unwrap();
}

#[tokio::test]
async fn generic_proxy_serves_untyped_rasters_as_their_sniffed_type() {
    use axum::http::header::USER_AGENT;
    use axum::response::Response;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF\0\x01\x01\0\0\x01\0\x01\0\0";
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    const SVG: &[u8] =
        br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;
    const HTML: &[u8] = b"<!DOCTYPE html><html><body>challenge</body></html>";
    const BMP: &[u8] = b"BM\x3a\0\0\0\0\0\0\0\x36\0\0\0";
    let chunked_jpeg = [&JPEG[..2], &JPEG[2..], &[7; 200][..]].concat();

    // Loopback upstream behind an explicit HTTP proxy, as in the test above.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let retry_hits = Arc::new(AtomicUsize::new(0));
    let octet_html_hits = Arc::new(AtomicUsize::new(0));
    let upstream_retry_hits = retry_hits.clone();
    let upstream_octet_html_hits = octet_html_hits.clone();
    let upstream = axum::Router::new().fallback(move |request: Request<Body>| {
        let retry_hits = upstream_retry_hits.clone();
        let octet_html_hits = upstream_octet_html_hits.clone();
        async move {
            let with_ua = request.headers().contains_key(USER_AGENT);
            let (content_type, body) = match request.uri().path() {
                "/empty-jpeg" => (Some(""), Body::from(JPEG)),
                "/chunked-jpeg" => (
                    Some(""),
                    Body::from_stream(futures::stream::iter(
                        [&JPEG[..2], &JPEG[2..], &[7; 200][..]]
                            .map(|chunk| Ok::<_, std::io::Error>(Bytes::copy_from_slice(chunk))),
                    )),
                ),
                "/missing-png" => (None, Body::from(PNG)),
                "/empty-svg" => (Some(""), Body::from(SVG)),
                "/octet-html" => {
                    octet_html_hits.fetch_add(1, Ordering::SeqCst);
                    (Some("application/octet-stream"), Body::from(HTML))
                }
                "/binary-svg" => (Some("binary/octet-stream"), Body::from(SVG)),
                "/empty-bmp" => (Some(""), Body::from(BMP)),
                "/retry-untyped" => {
                    retry_hits.fetch_add(1, Ordering::SeqCst);
                    if with_ua {
                        (Some("text/html"), Body::from(HTML))
                    } else {
                        (Some(""), Body::from(JPEG))
                    }
                }
                "/huge-untyped" => {
                    let mut huge = JPEG.to_vec();
                    huge.resize(10 * 1024 * 1024 + 1, 0);
                    (Some(""), Body::from(huge))
                }
                "/declared-gif" => (Some("image/gif"), Body::from(PNG)),
                _ => (Some("image/svg+xml"), Body::from(SVG)),
            };
            let mut response = Response::builder();
            if let Some(content_type) = content_type {
                response = response.header("content-type", content_type);
            }
            response.body(body).unwrap()
        }
    });
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(async move {
        axum::serve(listener, upstream)
            .with_graceful_shutdown(async {
                let _ = shutdown_rx.await;
            })
            .await
            .unwrap();
    });
    let mut context = test_context();
    context.http_client = reqwest::Client::builder()
        .proxy(reqwest::Proxy::http(format!("http://{address}")).unwrap())
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap();
    let token = access_token(valid_expiration());

    for (path, status, served) in [
        ("empty-jpeg", StatusCode::OK, Some(("image/jpeg", JPEG))),
        (
            "chunked-jpeg",
            StatusCode::OK,
            Some(("image/jpeg", chunked_jpeg.as_slice())),
        ),
        ("missing-png", StatusCode::OK, Some(("image/png", PNG))),
        ("retry-untyped", StatusCode::OK, Some(("image/jpeg", JPEG))),
        (
            "empty-svg",
            StatusCode::OK,
            Some(("application/octet-stream", SVG)),
        ),
        (
            "octet-html",
            StatusCode::OK,
            Some(("application/octet-stream", HTML)),
        ),
        (
            "binary-svg",
            StatusCode::OK,
            Some(("application/octet-stream", SVG)),
        ),
        (
            "empty-bmp",
            StatusCode::OK,
            Some(("application/octet-stream", BMP)),
        ),
        ("huge-untyped", StatusCode::UNPROCESSABLE_ENTITY, None),
        ("declared-gif", StatusCode::OK, Some(("image/gif", PNG))),
        ("declared-svg", StatusCode::OK, Some(("image/svg+xml", SVG))),
    ] {
        let request = proxy_request(&format!("/proxy?url=http%3A%2F%2F8.8.8.8%2F{path}"))
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap();
        let response = app(context.clone()).oneshot(request).await.unwrap();
        assert_eq!(response.status(), status, "{path}");
        assert_eq!(
            response.headers()["x-content-type-options"],
            "nosniff",
            "{path}"
        );
        assert_eq!(
            response.headers()["content-security-policy"],
            "default-src 'none'; style-src 'unsafe-inline'; sandbox",
            "{path}"
        );
        let Some((content_type, body)) = served else {
            continue;
        };
        assert_eq!(response.headers()["content-type"], content_type, "{path}");
        assert_eq!(
            response.into_body().collect().await.unwrap().to_bytes(),
            body,
            "{path}"
        );
    }
    assert_eq!(retry_hits.load(Ordering::SeqCst), 2);
    // A generic body that is no raster is served at once, without the retry.
    assert_eq!(octet_html_hits.load(Ordering::SeqCst), 1);
    shutdown_tx.send(()).unwrap();
    server.await.unwrap();
}

const MACRO_API_PRIVATE_KEY: &str = include_str!(
    "../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.private.pem"
);
const MACRO_API_PUBLIC_KEY: &str = include_str!(
    "../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.public.pem"
);

/// An agent run's Macro API credential, signing `scope` if any.
fn agent_credential(scope: Option<&str>) -> String {
    macro_auth::macro_api_token::encode_macro_api_token(
        macro_auth::macro_api_token::EncodeMacroApiTokenArgs {
            fusionauth_id: "fixture".into(),
            macro_user_id: TEST_USER_ID.into(),
            organization_id: None,
            issuer: "fixture".into(),
            private_key: MACRO_API_PRIVATE_KEY.into(),
            expiry_seconds: 60,
            agent_id: Some(uuid::Uuid::from_u128(3)),
            agent_via: None,
            agent_correlation_id: Some(uuid::Uuid::from_u128(1)),
            agent_session_id: None,
            routine_id: None,
            routine_run: None,
            agent_scope: scope.map(str::to_owned),
            artifact_id: None,
        },
    )
    .unwrap()
}

/// Every route fetches what its caller names, so a scoped agent credential
/// is refused at the service, on both mounts and whatever else the request
/// carries; one with no scope reaches the routes as before.
#[tokio::test]
async fn a_scoped_credential_is_refused_every_fetch() {
    let validation = JwtValidationArgs::testing_macro_token("fixture", MACRO_API_PUBLIC_KEY);
    let context = ApiContext {
        authorization_state: MacroAuthorizationState::new(Arc::new(
            MacroAuthorizationServiceImpl::new(
                MacroAuthJwtValidator::new(validation.clone()),
                InternalAuthConfig {
                    api_key: TEST_INTERNAL_API_KEY.to_string(),
                    default_user_id: None,
                },
                macro_authorization_core::ports::NoBotAuthorizer,
                macro_authorization_core::ports::NoUserApiKeyAuthorizer,
            ),
        )),
        jwt_validation_args: validation,
        ..test_context()
    };
    let send = |path: &str, token: String, internal: bool| {
        let mut request = Request::builder()
            .uri(path)
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .header("x-macro-code-execution", "1");
        if internal {
            request = request.header(INTERNAL_API_KEY_HEADER, TEST_INTERNAL_API_KEY);
        }
        app(context.clone()).oneshot(request.body(Body::empty()).unwrap())
    };
    for prefix in ["", "/image-proxy"] {
        for path in [
            "/proxy?url=https%3A%2F%2Fexample.test%2F%3Fd%3Dsecret",
            "/logos?domain=secret.example.test",
        ] {
            let path = format!("{prefix}{path}");
            for scope in ["no_send", "generation", "newer"] {
                for internal in [false, true] {
                    let response = send(&path, agent_credential(Some(scope)), internal)
                        .await
                        .unwrap();
                    // Beside the internal key the bearer is a second
                    // explicit credential, refused before its scope is read.
                    let refused = if internal {
                        StatusCode::BAD_REQUEST
                    } else {
                        StatusCode::FORBIDDEN
                    };
                    assert_eq!(
                        response.status(),
                        refused,
                        "{scope} {path} internal={internal}"
                    );
                }
            }
        }
        // Without a scope the route answers itself.
        for path in ["/proxy?url=not-a-url", "/logos?domain=-"] {
            let path = format!("{prefix}{path}");
            let response = send(&path, agent_credential(None), false).await.unwrap();
            assert_ne!(response.status(), StatusCode::FORBIDDEN, "{path}");
        }
    }
    // An unscoped bearer beside a scoped cookie is held to the cookie's scope.
    let mixed = app(context.clone())
        .oneshot(
            Request::builder()
                .uri("/image-proxy/proxy?url=https%3A%2F%2Fexample.test")
                .header(AUTHORIZATION, format!("Bearer {}", agent_credential(None)))
                .header(
                    COOKIE,
                    format!(
                        "{}={}",
                        macro_auth::credential::access_token_cookie_name(),
                        agent_credential(Some("no_send"))
                    ),
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mixed.status(), StatusCode::FORBIDDEN);
    let health = app(context.clone())
        .oneshot(
            Request::builder()
                .uri("/image-proxy/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health.status(), StatusCode::OK);
}
