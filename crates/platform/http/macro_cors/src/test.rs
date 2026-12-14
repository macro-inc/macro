use super::*;

#[test]
fn allows_localhost_and_subdomain_localhost_dev_ports() {
    for origin in [
        "http://localhost:3000",
        "http://localhost:3999",
        "http://localhost:20000",
        "http://alice.localhost:3000",
        "http://carol.localhost:3005",
    ] {
        assert!(is_allowed_origin(origin), "{origin}");
    }
}

#[test]
fn rejects_non_local_and_out_of_range_origins() {
    for origin in [
        "http://localhost:2999",
        "http://localhost:9000",
        "http://alice.localhost:9000",
        "https://alice.localhost:3000",
        "http://evil-localhost:3000",
        "http://alice.localhost.evil.com:3000",
        "http://example.com:3000",
    ] {
        assert!(!is_allowed_origin(origin), "{origin}");
    }
}

#[test]
fn allows_static_origins() {
    assert!(is_allowed_origin("https://macro.com"));
    assert!(is_allowed_origin("tauri://localhost"));
}

#[tokio::test]
async fn preflight_is_cacheable_for_two_hours() {
    use axum::{
        Router,
        body::Body,
        http::{Request, header},
        routing::post,
    };
    use tower::ServiceExt;

    let app = Router::new()
        .route("/items/soup/graphql", post(|| async {}))
        .layer(cors_layer());
    let preflight = Request::builder()
        .method(Method::OPTIONS)
        .uri("/items/soup/graphql")
        .header(header::ORIGIN, "https://macro.com")
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
        .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "content-type")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(preflight).await.unwrap();

    assert_eq!(response.headers()[header::ACCESS_CONTROL_MAX_AGE], "7200");
}

#[tokio::test]
async fn browsers_can_read_how_long_a_rate_limit_asks_to_wait() {
    use axum::{
        Router,
        body::Body,
        http::{Request, StatusCode, header},
        routing::get,
    };
    use tower::ServiceExt;

    let app = Router::new()
        .route(
            "/busy",
            get(|| async { (StatusCode::TOO_MANY_REQUESTS, [(header::RETRY_AFTER, "30")]) }),
        )
        .layer(cors_layer());
    let request = Request::get("/busy")
        .header(header::ORIGIN, "https://macro.com")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();

    let exposed = response
        .headers()
        .get(header::ACCESS_CONTROL_EXPOSE_HEADERS)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    assert!(
        exposed.split(',').any(|name| name.trim() == "retry-after"),
        "{exposed}"
    );
}

#[test]
fn app_origins_are_the_web_origins_and_every_native_webview() {
    for origin in [
        "https://macro.com",
        "https://dev.macro.com",
        "http://localhost:3000",
        "tauri://localhost",
        "http://tauri.localhost",
        "https://tauri.localhost",
    ] {
        assert!(is_app_origin(origin), "{origin}");
    }
    for origin in [
        "https://location.macro.com",
        "https://email-attachments.macro.com",
        "https://evil.example",
        "null",
        "https://tauri.localhost.evil.example",
    ] {
        assert!(!is_app_origin(origin), "{origin}");
    }
}

#[test]
fn same_host_origin_matches_the_host_header_or_the_http2_authority() {
    let mut headers = HeaderMap::new();
    headers.insert(HOST, HeaderValue::from_static("stack.example:8443"));
    let uri = Uri::from_static("/ws");
    assert!(is_same_host_origin(
        "https://stack.example:8443",
        &headers,
        &uri
    ));
    assert!(is_same_host_origin(
        "https://STACK.example:8443",
        &headers,
        &uri
    ));
    // A plain-http page there could be any network attacker's.
    assert!(!is_same_host_origin(
        "http://stack.example:8443",
        &headers,
        &uri
    ));
    assert!(!is_same_host_origin(
        "https://stack.example",
        &headers,
        &uri
    ));
    assert!(!is_same_host_origin(
        "https://other.example:8443",
        &headers,
        &uri
    ));
    assert!(!is_same_host_origin("null", &headers, &uri));

    let http2 = Uri::from_static("https://stack.example/ws");
    assert!(is_same_host_origin(
        "https://stack.example",
        &HeaderMap::new(),
        &http2
    ));
    assert!(!is_same_host_origin(
        "https://stack.example",
        &HeaderMap::new(),
        &uri
    ));
}

#[test]
fn plain_http_is_same_host_only_on_loopback() {
    let uri = Uri::from_static("/ws");
    for host in [
        "localhost:8090",
        "alice.localhost:8090",
        "127.0.0.1:8090",
        "[::1]:8090",
    ] {
        let mut headers = HeaderMap::new();
        headers.insert(HOST, HeaderValue::from_str(host).unwrap());
        assert!(
            is_same_host_origin(&format!("http://{host}"), &headers, &uri),
            "{host}"
        );
    }
    for host in [
        "connect.macro.com",
        "localhost.evil.example:80",
        "127.0.0.1.evil.example",
    ] {
        let mut headers = HeaderMap::new();
        headers.insert(HOST, HeaderValue::from_str(host).unwrap());
        assert!(
            !is_same_host_origin(&format!("http://{host}"), &headers, &uri),
            "{host}"
        );
    }
}

#[test]
fn previews_need_their_own_label() {
    assert!(is_allowed_origin("https://pr-1.preview.macro.com"));
    for origin in [
        "https://agentpreview.macro.com",
        "https://x-preview.macro.com",
        "http://pr-1.preview.macro.com",
    ] {
        assert!(!is_allowed_origin(origin), "{origin}");
    }
}
