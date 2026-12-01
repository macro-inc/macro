use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A Pipedream stand-in on a local port: the token endpoint answers
/// `token_status` with `token_body`; any other request is cut off without
/// an answer, so the client's send fails.
async fn pipedream(token_status: u16, token_body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let mut request = vec![0; 8192];
            let read = socket.read(&mut request).await.unwrap_or(0);
            let head = String::from_utf8_lossy(&request[..read]).to_string();
            if head.starts_with("POST /v1/oauth/token") {
                let answer = format!(
                    "HTTP/1.1 {token_status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{token_body}",
                    token_body.len()
                );
                let _ = socket.write_all(answer.as_bytes()).await;
            }
            // Anything else: drop the connection unanswered.
        }
    });
    format!("http://{address}")
}

fn client(api_url: String) -> PipedreamClient {
    PipedreamClient::new(PipedreamConfig {
        client_id: "local-pipedream-client".into(),
        client_secret: "local-pipedream-secret".into(),
        project_id: "proj_local".into(),
        environment: "development".into(),
        allowed_origins: Vec::new(),
        api_url,
        mcp_url: "http://127.0.0.1:9/mcp".into(),
    })
    .unwrap()
}

fn connection() -> PipedreamConnection {
    PipedreamConnection {
        user_id: MacroUserIdStr::try_from_email("sentinel-person@example.com").unwrap(),
        app_slug: "asana".into(),
        server_name: "Asana".into(),
        account_id: "apn_sentinel".into(),
        enabled: true,
    }
}

fn request() -> ApiRequest {
    ApiRequest {
        method: http::Method::GET,
        url: "https://app.asana.com/api/1.0/workspaces".into(),
        headers: http::HeaderMap::new(),
        body: None,
    }
}

/// A proxy call that fails in flight names no user: the request URL carries
/// the user id, which is an email, and the error is logged and traced.
#[tokio::test]
async fn a_failed_proxy_call_keeps_the_user_out_of_its_error() {
    let api = pipedream(200, r#"{"access_token":"t","expires_in":3600}"#).await;
    let error = client(api)
        .proxy(&connection(), request())
        .await
        .unwrap_err();
    let text = format!("{error:#} {error:?}");
    assert!(!text.contains("sentinel-person"), "{text}");
}

/// A refused token request keeps Pipedream's status, never its body.
#[tokio::test]
async fn a_refused_token_request_keeps_only_its_status() {
    let api = pipedream(401, r#"{"error":"SENTINEL-provider-text"}"#).await;
    let error = client(api)
        .proxy(&connection(), request())
        .await
        .unwrap_err();
    let text = format!("{error:#} {error:?}");
    assert!(text.contains("401"), "{text}");
    assert!(!text.contains("SENTINEL"), "{text}");
}
