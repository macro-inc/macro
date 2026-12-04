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
