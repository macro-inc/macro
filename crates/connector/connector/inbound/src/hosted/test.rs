use std::sync::Arc;

use axum::body::Body;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use connector_core::model::{ERROR_HEADER, Error, Field, Input, Screen, Secret, SessionId, Step};
use http::{Request, StatusCode, header};
use sha2::{Digest, Sha256};

use crate::public_router;
use crate::test::{PARTITION, Seen, Stub, assert_service_error, body_bytes, edge, send};

fn field(name: &str, label: &str, secret: bool, note: Option<&str>) -> Field {
    Field {
        name: name.into(),
        label: label.into(),
        secret,
        config: false,
        note: note.map(Into::into),
    }
}

fn redirect_to(url: &str) -> Screen {
    Screen::Step(Step::Redirect(url.parse().unwrap()))
}

fn assert_security_headers(response: &axum::response::Response) {
    let headers = response.headers();
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");
    assert_eq!(headers[header::X_FRAME_OPTIONS], "DENY");
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    let csp = headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
    for directive in [
        "default-src 'none'",
        "form-action 'self'",
        "frame-ancestors 'none'",
        "base-uri 'none'",
    ] {
        assert!(csp.contains(directive), "{csp} lacks {directive}");
    }
    assert!(!csp.contains("unsafe-inline"));
    assert_hsts(response);
}

fn assert_hsts(response: &axum::response::Response) {
    assert_eq!(
        response.headers()[header::STRICT_TRANSPORT_SECURITY],
        "max-age=31536000"
    );
}

/// Asserts `response` is a hosted error page: the service's status and
/// `connector-error` kind, as HTML with the page's heading.
async fn assert_hosted_error(response: axum::response::Response, status: StatusCode, kind: &str) {
    assert_eq!(response.status(), status);
    assert_eq!(response.headers()[ERROR_HEADER], kind);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/html; charset=utf-8"
    );
    let html = text(response).await;
    assert!(html.contains("<h1>"), "{html}");
}

async fn text(response: axum::response::Response) -> String {
    String::from_utf8(body_bytes(response).await.to_vec()).unwrap()
}

#[tokio::test]
async fn opening_the_page_starts_the_flow_and_redirects_with_303() {
    let stub = Stub::showing(redirect_to(
        "https://api.notion.com/v1/oauth/authorize?state=x",
    ));
    let response = send(
        public_router(edge(&stub)),
        Request::get("/connect/s-1").body(Body::empty()).unwrap(),
    )
    .await;

    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        response.headers()[header::LOCATION],
        "https://api.notion.com/v1/oauth/authorize?state=x"
    );
    assert_security_headers(&response);
    let [
        Seen::Page {
            session,
            input: Input::Start,
        },
    ] = &stub.seen()[..]
    else {
        panic!("expected one page start");
    };
    assert_eq!(session, &SessionId("s-1".into()));
}

#[tokio::test]
async fn a_form_step_renders_escaped_fields_with_secrets_as_passwords() {
    let stub = Stub::showing(Screen::Step(Step::Form(vec![
        field("shop", "Shop <b>name</b>", false, Some("e.g. acme & co")),
        field(
            "api_key\"><script>alert(1)</script>",
            "<script>alert('label')</script>",
            true,
            Some("<img src=x onerror=alert(1)>"),
        ),
    ])));
    let response = send(
        public_router(edge(&stub)),
        Request::get("/connect/s-1").body(Body::empty()).unwrap(),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/html; charset=utf-8"
    );
    assert_security_headers(&response);
    let html = text(response).await;

    assert!(!html.contains("<script"), "{html}");
    assert!(!html.contains("<img"), "{html}");
    assert!(!html.contains("<b>"), "{html}");
    assert!(
        html.contains("Shop &#60;b&#62;name&#60;/b&#62;")
            || html.contains("Shop &lt;b&gt;name&lt;/b&gt;"),
        "{html}"
    );
    assert!(
        html.contains("acme &#38; co") || html.contains("acme &amp; co"),
        "{html}"
    );
    assert!(html.contains("name=\"shop\" type=\"text\""), "{html}");
    assert!(html.contains("type=\"password\""), "{html}");
    assert_eq!(html.matches("type=\"password\"").count(), 1);
    assert!(html.contains("<form method=\"post\">"), "{html}");
}

#[tokio::test]
async fn the_inline_style_matches_the_csp_hash() {
    let stub = Stub::showing(Screen::Step(Step::Form(vec![field(
        "key", "Key", true, None,
    )])));
    let response = send(
        public_router(edge(&stub)),
        Request::get("/connect/s-1").body(Body::empty()).unwrap(),
    )
    .await;
    let csp = response.headers()[header::CONTENT_SECURITY_POLICY]
        .to_str()
        .unwrap()
        .to_owned();
    let html = text(response).await;

    let style = html
        .split("<style>")
        .nth(1)
        .and_then(|rest| rest.split("</style>").next())
        .unwrap();
    let hash = STANDARD.encode(Sha256::digest(style.as_bytes()));
    assert!(csp.contains(&format!("style-src 'sha256-{hash}'")), "{csp}");
}

#[tokio::test]
async fn submitting_the_form_passes_every_value_as_a_secret() {
    let stub = Stub::showing(Screen::Step(Step::Form(vec![field(
        "api_key",
        "API key",
        true,
        Some("That key was refused"),
    )])));
    let response = send(
        public_router(edge(&stub)),
        Request::post("/connect/s-1")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("api_key=sk%2Dlive%26x&shop=acme"))
            .unwrap(),
    )
    .await;

    // The step came back with a note: the form again.
    assert_eq!(response.status(), StatusCode::OK);
    assert_security_headers(&response);
    assert!(text(response).await.contains("That key was refused"));

    let [
        Seen::Page {
            session,
            input: Input::Form(values),
        },
    ] = &stub.seen()[..]
    else {
        panic!("expected one form submission");
    };
    assert_eq!(session, &SessionId("s-1".into()));
    assert_eq!(values["api_key"], Secret("sk-live&x".into()));
    assert_eq!(values["shop"], Secret("acme".into()));
}

#[tokio::test]
async fn a_redirect_after_a_form_post_is_a_page_that_navigates() {
    let screens = [
        redirect_to("https://acme.myshopify.com/admin/oauth/authorize?a=1&b=2"),
        Screen::Done {
            redirect: "https://acme.myshopify.com/admin/oauth/authorize?a=1&b=2"
                .parse()
                .unwrap(),
        },
    ];
    for screen in screens {
        let stub = Stub::showing(screen);
        let response = send(
            public_router(edge(&stub)),
            Request::post("/connect/s-1")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("shop=acme"))
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        assert!(!response.headers().contains_key(header::LOCATION));
        assert_security_headers(&response);
        let html = text(response).await;
        let escaped = "https://acme.myshopify.com/admin/oauth/authorize?a=1&#38;b=2";
        let escaped_named = "https://acme.myshopify.com/admin/oauth/authorize?a=1&amp;b=2";
        assert!(
            html.contains(&format!("content=\"0;url={escaped}\""))
                || html.contains(&format!("content=\"0;url={escaped_named}\"")),
            "{html}"
        );
    }
}

#[tokio::test]
async fn a_form_post_that_is_not_urlencoded_is_invalid() {
    let stub = Arc::new(Stub::default());
    let response = send(
        public_router(edge(&stub)),
        Request::post("/connect/s-1")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .unwrap(),
    )
    .await;

    assert_security_headers(&response);
    assert_hosted_error(response, StatusCode::BAD_REQUEST, "invalid").await;
    assert!(stub.seen().is_empty());
}

#[tokio::test]
async fn done_redirects_to_macro_with_303() {
    let stub = Arc::new(Stub::default());
    let response = send(
        public_router(edge(&stub)),
        Request::get("/connect/s-1").body(Body::empty()).unwrap(),
    )
    .await;

    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        response.headers()[header::LOCATION],
        "https://macro.example/connected"
    );
}

#[tokio::test]
async fn the_callback_passes_its_query_and_redirects() {
    let stub = Arc::new(Stub::default());
    let response = send(
        public_router(edge(&stub)),
        Request::get("/v1/oauth/callback?code=abc%2B1&state=s-1.nonce")
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        response.headers()[header::LOCATION],
        "https://macro.example/connected"
    );
    assert_security_headers(&response);
    let [Seen::Callback { query }] = &stub.seen()[..] else {
        panic!("expected one callback");
    };
    assert_eq!(query["code"], "abc+1");
    assert_eq!(query["state"], "s-1.nonce");
    assert_eq!(query.len(), 2);
}

#[tokio::test]
async fn a_callback_cannot_show_a_form() {
    let stub = Stub::showing(Screen::Step(Step::Form(vec![field(
        "key", "Key", true, None,
    )])));
    let response = send(
        public_router(edge(&stub)),
        Request::get("/v1/oauth/callback?state=s-1")
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    assert_security_headers(&response);
    assert_hosted_error(response, StatusCode::SERVICE_UNAVAILABLE, "unavailable").await;
}

#[tokio::test]
async fn a_redirect_that_is_not_http_is_refused() {
    let stub = Stub::showing(redirect_to("javascript:alert(1)"));
    let response = send(
        public_router(edge(&stub)),
        Request::get("/connect/s-1").body(Body::empty()).unwrap(),
    )
    .await;

    assert!(!response.headers().contains_key(header::LOCATION));
    assert_hosted_error(response, StatusCode::SERVICE_UNAVAILABLE, "unavailable").await;
}

#[tokio::test]
async fn hosted_errors_carry_the_security_headers_and_the_error() {
    let stub = Stub::failing(Error::NotFound);
    let router = public_router(edge(&stub));

    let page = send(
        router.clone(),
        Request::get("/connect/expired")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_security_headers(&page);
    assert_hosted_error(page, StatusCode::NOT_FOUND, "not_found").await;

    let callback = send(
        router,
        Request::get("/v1/oauth/callback?state=gone")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_security_headers(&callback);
    assert_hosted_error(callback, StatusCode::NOT_FOUND, "not_found").await;
}

#[tokio::test]
async fn the_client_metadata_document_is_served_by_host_byte_for_byte() {
    let stub = Arc::new(Stub::default());
    let router = public_router(edge(&stub));

    for host in ["connect.example", "connect-legacy.example"] {
        let response = send(
            router.clone(),
            Request::get("/v1/oauth/client-metadata.json")
                .header(header::HOST, host)
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        assert!(!response.headers().contains_key(ERROR_HEADER));
        let expected = format!(
            "{{\"client_id\":\"https://{host}/v1/oauth/client-metadata.json\",\n  \"redirect_uris\":[\"https://{host}/v1/oauth/callback\"]}}"
        );
        assert_eq!(body_bytes(response).await, expected.as_bytes());
    }

    // HTTP/2 carries the host as the URI's authority.
    let response = send(
        router.clone(),
        Request::get("https://connect.example/v1/oauth/client-metadata.json")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        body_bytes(response)
            .await
            .starts_with(b"{\"client_id\":\"https://connect.example/")
    );

    let unknown = send(
        router.clone(),
        Request::get("/v1/oauth/client-metadata.json")
            .header(header::HOST, "evil.example")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_service_error(unknown, StatusCode::NOT_FOUND, &Error::NotFound).await;

    let hostless = send(
        router,
        Request::get("/v1/oauth/client-metadata.json")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(hostless.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_partitioned_client_metadata_document_is_served_byte_for_byte() {
    let stub = Arc::new(Stub::default());
    let router = public_router(edge(&stub));

    let response = send(
        router.clone(),
        Request::get(format!(
            "/v1/oauth/clients/{PARTITION}/client-metadata.json"
        ))
        .header(header::HOST, "connect.example")
        .body(Body::empty())
        .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
    let expected = format!(
        "{{\"client_id\":\"https://connect.example/v1/oauth/clients/{PARTITION}/client-metadata.json\"}}"
    );
    assert_eq!(body_bytes(response).await, expected.as_bytes());

    for (host, partition) in [
        ("connect.example", "ffffffffffffffffffffffffffffffff"),
        ("connect-legacy.example", PARTITION),
    ] {
        let response = send(
            router.clone(),
            Request::get(format!(
                "/v1/oauth/clients/{partition}/client-metadata.json"
            ))
            .header(header::HOST, host)
            .body(Body::empty())
            .unwrap(),
        )
        .await;
        assert_service_error(response, StatusCode::NOT_FOUND, &Error::NotFound).await;
    }
}

#[tokio::test]
async fn the_installed_page_is_static_html_with_the_hosted_headers() {
    let stub = Arc::new(Stub::default());
    let response = send(
        public_router(edge(&stub)),
        Request::get("/installed").body(Body::empty()).unwrap(),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/html; charset=utf-8"
    );
    assert_security_headers(&response);
    let csp = response.headers()[header::CONTENT_SECURITY_POLICY]
        .to_str()
        .unwrap()
        .to_owned();
    let html = text(response).await;
    assert!(html.contains("<h1>Installed</h1>"), "{html}");
    assert!(
        html.contains("You can close this tab and return to Macro."),
        "{html}"
    );
    let style = html
        .split("<style>")
        .nth(1)
        .and_then(|rest| rest.split("</style>").next())
        .unwrap();
    let hash = STANDARD.encode(Sha256::digest(style.as_bytes()));
    assert!(csp.contains(&format!("style-src 'sha256-{hash}'")), "{csp}");
    assert!(stub.seen().is_empty(), "no port is called");
}

#[tokio::test]
async fn the_public_router_serves_none_of_the_private_api() {
    let stub = Arc::new(Stub::default());
    let router = public_router(edge(&stub));
    for path in ["/providers", "/connections", "/connections/c-1/proxy/v1"] {
        let response = send(
            router.clone(),
            Request::get(path)
                .header(header::AUTHORIZATION, "Bearer alice-token")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
    }
    assert!(stub.seen().is_empty());
}

/// The page's text is fixed per kind: an error's own message (which can quote
/// the request) never reaches the browser.
#[tokio::test]
async fn a_hosted_error_page_never_shows_the_error_message() {
    let stub = Stub::failing(Error::Invalid(
        "state mismatch for <script>sess_secret".into(),
    ));
    let response = send(
        public_router(edge(&stub)),
        Request::get("/v1/oauth/callback?state=x")
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let html = text(response).await;
    assert!(html.contains("Something didn"), "{html}");
    assert!(
        !html.contains("sess_secret") && !html.contains("<script>"),
        "{html}"
    );
}

#[tokio::test]
async fn a_rate_limited_hosted_error_keeps_retry_after() {
    let stub = Stub::failing(Error::RateLimited {
        retry_after_secs: 30,
    });
    let response = send(
        public_router(edge(&stub)),
        Request::get("/connect/s-1").body(Body::empty()).unwrap(),
    )
    .await;

    assert_eq!(response.headers()[header::RETRY_AFTER], "30");
    assert_hosted_error(response, StatusCode::TOO_MANY_REQUESTS, "rate_limited").await;
}

#[tokio::test]
async fn every_public_response_carries_hsts() {
    let stub = Arc::new(Stub::default());
    let router = public_router(edge(&stub));
    for path in [
        "/v1/oauth/client-metadata.json",
        &format!("/v1/oauth/clients/{PARTITION}/client-metadata.json"),
        "/v1/oauth/clients/nope/client-metadata.json",
        "/no-such-route",
    ] {
        let response = send(
            router.clone(),
            Request::get(path)
                .header(header::HOST, "connect.example.com")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_hsts(&response);
    }
}

fn form_post(headers: &[(&str, &str)]) -> Request<Body> {
    let mut request = Request::post("/connect/s-1")
        .header(header::HOST, "connector.example.com")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    request.body(Body::from("api_key=k")).unwrap()
}

/// A form post from another site is refused before the port sees it: by
/// `Sec-Fetch-Site`, or without it by an `Origin` naming another host.
#[tokio::test]
async fn a_cross_site_form_post_is_refused() {
    let refused: &[&[(&str, &str)]] = &[
        &[("sec-fetch-site", "cross-site")],
        &[("sec-fetch-site", "same-site")],
        // Sec-Fetch-Site wins over a matching Origin.
        &[
            ("sec-fetch-site", "cross-site"),
            ("origin", "https://connector.example.com"),
        ],
        &[("origin", "https://evil.example.com")],
        &[("origin", "https://connector.example.com.evil.example.com")],
        &[("origin", "https://connector.example.com:8443")],
        &[("origin", "not a url")],
    ];
    for headers in refused {
        let stub = Stub::showing(Screen::Step(Step::Form(vec![])));
        let response = send(public_router(edge(&stub)), form_post(headers)).await;
        assert_security_headers(&response);
        assert_hosted_error(response, StatusCode::BAD_REQUEST, "invalid").await;
        assert!(stub.seen().is_empty(), "{headers:?} reached the port");
    }
}

/// The page's own posts pass: `Sec-Fetch-Site: same-origin` (or `none`), or
/// without it a same-host `Origin`, `Origin: null` (what browsers send under
/// `Referrer-Policy: no-referrer`) or no `Origin` at all (not a browser).
#[tokio::test]
async fn a_same_origin_form_post_is_taken() {
    let allowed: &[&[(&str, &str)]] = &[
        &[("sec-fetch-site", "same-origin"), ("origin", "null")],
        &[("sec-fetch-site", "none")],
        &[("origin", "https://connector.example.com")],
        &[("origin", "https://CONNECTOR.example.com")],
        &[("origin", "null")],
        &[],
    ];
    for headers in allowed {
        let stub = Stub::showing(Screen::Step(Step::Form(vec![])));
        let response = send(public_router(edge(&stub)), form_post(headers)).await;
        assert_eq!(response.status(), StatusCode::OK, "{headers:?}");
        assert_eq!(stub.seen().len(), 1, "{headers:?}");
    }
}
