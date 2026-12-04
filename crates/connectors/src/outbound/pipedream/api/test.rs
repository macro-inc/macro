use super::*;
use std::sync::{Arc, Mutex};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::fmt::format::FmtSpan;
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Every trace line written while a test runs.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'writer> MakeWriter<'writer> for Captured {
    type Writer = Captured;

    fn make_writer(&'writer self) -> Self::Writer {
        self.clone()
    }
}

impl Captured {
    fn text(&self) -> String {
        String::from_utf8_lossy(
            &self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
        .into_owned()
    }
}

fn client(api_url: &str) -> PipedreamClient {
    PipedreamClient::new(PipedreamConfig {
        client_id: "client".into(),
        client_secret: "secret".into(),
        project_id: "proj_test".into(),
        environment: "development".into(),
        allowed_origins: Vec::new(),
        api_url: api_url.into(),
        mcp_url: "https://mcp.invalid".into(),
    })
    .unwrap()
}

fn connection() -> PipedreamConnection {
    PipedreamConnection {
        user_id: MacroUserIdStr::try_from_email("sensitive-owner@example.com").unwrap(),
        app_slug: "clickup".into(),
        server_name: "ClickUp".into(),
        account_id: "apn_test".into(),
        enabled: true,
    }
}

fn read() -> ApiRequest {
    ApiRequest {
        method: http::Method::GET,
        url: "https://api.clickup.com/api/v2/team".into(),
        headers: http::HeaderMap::new(),
        body: None,
    }
}

/// A proxy call, answered or failed, records the app and method on its span
/// and never the user (an email) nor the app's answer.
#[tokio::test]
async fn proxy_traces_never_carry_the_user_or_the_answer() {
    let captured = Captured::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(captured.clone())
        .with_max_level(tracing::Level::TRACE)
        .with_span_events(FmtSpan::CLOSE)
        .with_ansi(false)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/oauth/token"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"access_token": "token", "expires_in": 3600})),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex("^/v1/connect/proj_test/proxy/"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(r#"{"teams":[{"id":"1","name":"sensitive-workspace-name"}]}"#),
        )
        .mount(&server)
        .await;
    let answered = client(&server.uri())
        .proxy(&connection(), read())
        .await
        .unwrap();
    assert!(answered.body.contains("sensitive-workspace-name"));

    // A Pipedream that grants a token, then hangs up on the proxy call: the
    // transport error is about a URL whose query names the user.
    let hangs_up = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = hangs_up.local_addr().unwrap();
    tokio::spawn(async move {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        loop {
            let Ok((mut socket, _)) = hangs_up.accept().await else {
                return;
            };
            let mut request = vec![0; 8192];
            let read = socket.read(&mut request).await.unwrap_or(0);
            if String::from_utf8_lossy(&request[..read]).contains("/oauth/token") {
                let body = r#"{"access_token":"token","expires_in":3600}"#;
                let answer = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(answer.as_bytes()).await;
            }
        }
    });
    assert!(
        client(&format!("http://{address}"))
            .proxy(&connection(), read())
            .await
            .is_err()
    );

    let traces = captured.text();
    assert!(traces.contains("app=clickup"), "{traces}");
    assert!(
        traces.contains("calling the Pipedream Connect proxy"),
        "{traces}"
    );
    assert!(!traces.contains("sensitive-owner"), "{traces}");
    assert!(!traces.contains("sensitive-workspace-name"), "{traces}");
}

/// A refused token request fails the proxy call with only its status: the
/// refusal's body never reaches the error or the trace.
#[tokio::test]
async fn a_refused_token_request_leaves_its_body_out_of_traces() {
    let captured = Captured::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(captured.clone())
        .with_max_level(tracing::Level::TRACE)
        .with_span_events(FmtSpan::CLOSE)
        .with_ansi(false)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/oauth/token"))
        .respond_with(
            ResponseTemplate::new(401).set_body_string("sensitive-refusal for sensitive-owner"),
        )
        .mount(&server)
        .await;

    let error = client(&server.uri())
        .proxy(&connection(), read())
        .await
        .unwrap_err();

    assert_eq!(
        format!("{error:#}"),
        "Pipedream API returned 401 Unauthorized"
    );
    let traces = captured.text();
    assert!(traces.contains("Pipedream API returned 401"), "{traces}");
    assert!(!traces.contains("sensitive-refusal"), "{traces}");
    assert!(!traces.contains("sensitive-owner"), "{traces}");
}

/// A token answer of the wrong shape fails with a fixed diagnostic: the
/// decoder's message, which can quote the answer, reaches neither the error
/// nor the trace.
#[tokio::test]
async fn a_misshapen_token_answer_leaves_its_values_out_of_traces() {
    let captured = Captured::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(captured.clone())
        .with_max_level(tracing::Level::TRACE)
        .with_span_events(FmtSpan::CLOSE)
        .with_ansi(false)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/oauth/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"access_token": "dummy-access-token", "expires_in": "sensitive-token-value"}),
        ))
        .mount(&server)
        .await;

    let error = client(&server.uri())
        .proxy(&connection(), read())
        .await
        .unwrap_err();

    assert_eq!(
        format!("{error:#}"),
        "Pipedream's token response had an unexpected shape"
    );
    let traces = captured.text();
    assert!(traces.contains("unexpected shape"), "{traces}");
    assert!(!traces.contains("sensitive-token-value"), "{traces}");
    assert!(!traces.contains(&server.uri()), "{traces}");
}

/// A token Pipedream grants, for the calls after it.
async fn granting_tokens(server: &MockServer) {
    Mock::given(method("POST"))
        .and(path("/v1/oauth/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"access_token": "dummy-access-token", "expires_in": 3600}),
        ))
        .mount(server)
        .await;
}

/// The outage an error carries, as the service would answer it.
fn outage(error: anyhow::Error) -> UpstreamError {
    match crate::domain::models::ConnectorsError::from(crate::outbound::reported(error)) {
        crate::domain::models::ConnectorsError::Upstream { error, .. } => error,
        other => panic!("not an outage: {other}"),
    }
}

/// Pipedream answering 503 to the app lookup a connect starts with is its
/// outage, named as users know it, with the body left out.
#[tokio::test]
async fn a_503_on_the_app_lookup_is_an_outage() {
    let server = MockServer::start().await;
    granting_tokens(&server).await;
    Mock::given(method("GET"))
        .and(path("/v1/connect/apps/linear"))
        .respond_with(ResponseTemplate::new(503).set_body_string("sensitive-outage-page"))
        .mount(&server)
        .await;

    let error = client(&server.uri())
        .retrieve_app("linear")
        .await
        .unwrap_err();

    assert!(
        !format!("{error:#}").contains("sensitive-outage-page"),
        "{error:#}"
    );
    assert_eq!(
        outage(error),
        UpstreamError {
            service: UPSTREAM_SERVICE,
            failure: UpstreamFailure::Unavailable,
        }
    );
}

/// Every call starts with a token: Pipedream answering 503 there is its
/// outage too.
#[tokio::test]
async fn a_503_on_the_token_is_an_outage() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/oauth/token"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;

    let error = client(&server.uri())
        .retrieve_app("linear")
        .await
        .unwrap_err();

    assert_eq!(outage(error).failure, UpstreamFailure::Unavailable);
}

/// Pipedream throttling us is an outage that says how long to wait.
#[tokio::test]
async fn a_429_is_rate_limited_with_its_delay() {
    let server = MockServer::start().await;
    granting_tokens(&server).await;
    Mock::given(method("GET"))
        .and(path("/v1/connect/apps/linear"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "30"))
        .mount(&server)
        .await;

    let error = client(&server.uri())
        .retrieve_app("linear")
        .await
        .unwrap_err();

    assert_eq!(
        outage(error).failure,
        UpstreamFailure::RateLimited {
            retry_after: Some(std::time::Duration::from_secs(30))
        }
    );
}

/// Pipedream not answering at all is an outage.
#[tokio::test]
async fn an_unreachable_pipedream_is_an_outage() {
    // A port nothing listens on: bound, then let go.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let uri = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);

    let error = client(&uri).retrieve_app("linear").await.unwrap_err();

    assert_eq!(outage(error).failure, UpstreamFailure::Unavailable);
}

/// A refusal of ours (a 4xx) stays internal: retrying won't help.
#[tokio::test]
async fn a_refused_request_is_not_an_outage() {
    let server = MockServer::start().await;
    granting_tokens(&server).await;
    Mock::given(method("GET"))
        .and(path("/v1/connect/apps/linear"))
        .respond_with(ResponseTemplate::new(400))
        .mount(&server)
        .await;

    let error = client(&server.uri())
        .retrieve_app("linear")
        .await
        .unwrap_err();

    assert!(matches!(
        crate::domain::models::ConnectorsError::from(crate::outbound::reported(error)),
        crate::domain::models::ConnectorsError::Internal(_)
    ));
}

/// The byte proxy against a local Connect proxy fixture.
mod bytes {
    use super::*;
    use axum::{
        Json, Router,
        extract::{Path, Query},
        http::{HeaderMap, StatusCode, header},
        response::IntoResponse,
        routing::{any, post},
    };
    use macro_user_id::user_id::MacroUserIdStr;
    use serde_json::json;
    use std::collections::HashMap;

    /// A PDF header, then bytes that are not UTF-8: `text()` would replace them.
    const FILE: &[u8] = b"%PDF-1.7\n\xff\xfe\x00\x80\xc3\x28 end";

    /// The Connect proxy as Macro calls it: the upstream URL base64url in the
    /// path, the user and account in the query, upstream headers prefixed.
    async fn proxy(
        Path((project, encoded)): Path<(String, String)>,
        Query(query): Query<HashMap<String, String>>,
        headers: HeaderMap,
    ) -> axum::response::Response {
        assert_eq!(project, "fixture");
        assert_eq!(query["external_user_id"], "macro|caller@example.com");
        assert_eq!(query["account_id"], "apn_fixture");
        assert_eq!(headers["x-pd-proxy-accept"], "*/*");
        let url = String::from_utf8(URL_SAFE_NO_PAD.decode(encoded).unwrap()).unwrap();
        match url.as_str() {
            "https://www.googleapis.com/drive/v3/files/f1?alt=media" => (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/pdf")],
                FILE,
            )
                .into_response(),
            "https://www.googleapis.com/drive/v3/files/gone?alt=media" => (
                StatusCode::NOT_FOUND,
                Json(json!({"error": {"code": 404, "message": "File not found"}})),
            )
                .into_response(),
            other => panic!("unexpected upstream URL {other}"),
        }
    }

    async fn serve() -> (PipedreamClient, tokio::task::JoinHandle<()>) {
        let app = Router::new()
            .route(
                "/v1/oauth/token",
                post(|| async { Json(json!({"access_token":"fixture","expires_in":3600})) }),
            )
            .route("/v1/connect/{project}/proxy/{encoded}", any(proxy));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let client = PipedreamClient::new(PipedreamConfig {
            client_id: "fixture".into(),
            client_secret: "fixture".into(),
            project_id: "fixture".into(),
            environment: "development".into(),
            allowed_origins: vec![],
            api_url: format!("http://{address}"),
            mcp_url: format!("http://{address}/mcp"),
        })
        .unwrap();
        (client, server)
    }

    fn connection() -> PipedreamConnection {
        PipedreamConnection {
            user_id: MacroUserIdStr::try_from_email("caller@example.com").unwrap(),
            app_slug: "google_drive".into(),
            server_name: "Google Drive".into(),
            account_id: "apn_fixture".into(),
            enabled: true,
        }
    }

    fn download(id: &str) -> ApiRequest {
        let mut headers = http::HeaderMap::new();
        headers.insert(http::header::ACCEPT, "*/*".parse().unwrap());
        ApiRequest {
            method: http::Method::GET,
            url: format!("https://www.googleapis.com/drive/v3/files/{id}?alt=media"),
            headers,
            body: None,
        }
    }

    #[tokio::test]
    async fn bytes_proxy_keeps_a_binary_body_byte_for_byte() {
        let (client, server) = serve().await;

        let response = client
            .proxy_bytes(&connection(), download("f1"), 1024)
            .await
            .unwrap();

        assert_eq!(response.status, http::StatusCode::OK);
        assert_eq!(response.headers["content-type"], "application/pdf");
        assert_eq!(response.body, FILE);
        server.abort();
    }

    #[tokio::test]
    async fn bytes_proxy_stops_reading_a_body_longer_than_its_limit() {
        let (client, server) = serve().await;

        let response = client
            .proxy_bytes(&connection(), download("f1"), FILE.len() as u64 - 1)
            .await
            .unwrap();

        assert_eq!(response.status, http::StatusCode::OK);
        assert!(response.over_limit);
        assert!(response.body.is_empty());
        server.abort();
    }

    #[tokio::test]
    async fn text_proxy_still_decodes_the_body_as_text() {
        let (client, server) = serve().await;

        let response = client.proxy(&connection(), download("f1")).await.unwrap();

        assert_eq!(response.status, http::StatusCode::OK);
        assert_eq!(response.body, String::from_utf8_lossy(FILE));
        assert_ne!(response.body.as_bytes(), FILE);
        server.abort();
    }

    #[tokio::test]
    async fn bytes_proxy_returns_an_app_error_as_a_response() {
        let (client, server) = serve().await;

        let response = client
            .proxy_bytes(&connection(), download("gone"), 1024)
            .await
            .unwrap();

        assert_eq!(response.status, http::StatusCode::NOT_FOUND);
        let body: serde_json::Value = serde_json::from_slice(&response.body).unwrap();
        assert_eq!(body["error"]["code"], 404);
        server.abort();
    }
}
