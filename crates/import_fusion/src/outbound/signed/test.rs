//! The signed-URL fetch against a local server.

use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const LIMIT: u64 = 8;

fn signed(server: &str, part: &str) -> SignedUrl {
    SignedUrl::unchecked_for_tests(url::Url::parse(&format!("{server}{part}")).unwrap())
}

fn client() -> HttpSignedDownload {
    HttpSignedDownload::new().unwrap()
}

#[tokio::test]
async fn a_body_within_the_limit_is_fetched_with_no_credentials() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/signed/part"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"abcdefgh".to_vec()))
        .expect(1)
        .mount(&server)
        .await;

    let body = client()
        .fetch(
            &signed(&server.uri(), "/signed/part?X-Amz-Signature=s"),
            LIMIT,
        )
        .await
        .unwrap();

    assert_eq!(body, b"abcdefgh");
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert!(
        !requests[0]
            .headers
            .contains_key(http::header::AUTHORIZATION)
    );
    assert!(!requests[0].headers.contains_key(http::header::COOKIE));
}

#[tokio::test]
async fn a_content_length_over_the_limit_is_too_large() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"abcdefghi".to_vec()))
        .mount(&server)
        .await;

    let error = client()
        .fetch(&signed(&server.uri(), "/signed/part"), LIMIT)
        .await
        .unwrap_err();

    assert_eq!(error, FusionError::TooLarge);
}

/// Serve one request with a chunked body of `chunks` (no Content-Length),
/// on a raw socket so the length is never announced.
async fn chunked_server(chunks: Vec<&'static [u8]>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        let mut buffer = [0_u8; 1024];
        while !request.windows(4).any(|window| window == b"\r\n\r\n") {
            let read = socket.read(&mut buffer).await.unwrap();
            if read == 0 {
                return;
            }
            request.extend_from_slice(&buffer[..read]);
        }
        let mut response = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
        for chunk in chunks {
            response.extend_from_slice(format!("{:x}\r\n", chunk.len()).as_bytes());
            response.extend_from_slice(chunk);
            response.extend_from_slice(b"\r\n");
        }
        response.extend_from_slice(b"0\r\n\r\n");
        // The client may hang up once it has seen too much.
        let _ = socket.write_all(&response).await;
    });
    format!("http://{address}")
}

#[tokio::test]
async fn a_streamed_body_is_cut_off_once_over_the_limit() {
    let server = chunked_server(vec![b"abcd", b"efgh", b"ijkl"]).await;

    let error = client()
        .fetch(&signed(&server, "/signed/part"), LIMIT)
        .await
        .unwrap_err();

    assert_eq!(error, FusionError::TooLarge);
}

#[tokio::test]
async fn a_streamed_body_within_the_limit_is_joined() {
    let server = chunked_server(vec![b"abcd", b"efgh"]).await;

    let body = client()
        .fetch(&signed(&server, "/signed/part"), LIMIT)
        .await
        .unwrap();

    assert_eq!(body, b"abcdefgh");
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/signed/part"))
        .respond_with(
            ResponseTemplate::new(302)
                .insert_header("location", format!("{}/elsewhere", server.uri()).as_str()),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/elsewhere"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"x".to_vec()))
        .expect(0)
        .mount(&server)
        .await;

    let error = client()
        .fetch(&signed(&server.uri(), "/signed/part"), LIMIT)
        .await
        .unwrap_err();

    assert_eq!(error, FusionError::Upstream { status: 302 });
}

#[tokio::test]
async fn a_refusal_or_server_error_keeps_only_its_status() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/forbidden"))
        .respond_with(ResponseTemplate::new(403).set_body_string("sentinel body"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/down"))
        .respond_with(ResponseTemplate::new(503).set_body_string("sentinel body"))
        .mount(&server)
        .await;

    let forbidden = client()
        .fetch(&signed(&server.uri(), "/forbidden"), LIMIT)
        .await
        .unwrap_err();
    let down = client()
        .fetch(&signed(&server.uri(), "/down"), LIMIT)
        .await
        .unwrap_err();

    assert_eq!(forbidden, FusionError::Upstream { status: 403 });
    assert_eq!(down, FusionError::Unavailable { status: 503 });
}

#[tokio::test]
async fn a_slow_server_times_out_as_transport_without_its_url() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(b"late".to_vec())
                .set_delay(Duration::from_secs(10)),
        )
        .mount(&server)
        .await;

    let error = HttpSignedDownload::with_timeout(Duration::from_millis(100))
        .unwrap()
        .fetch(
            &signed(&server.uri(), "/signed/part?X-Amz-Signature=sentinel"),
            LIMIT,
        )
        .await
        .unwrap_err();

    assert_eq!(error, FusionError::Transport);
    for shown in [error.to_string(), format!("{error:?}")] {
        assert!(!shown.contains("sentinel"), "{shown}");
    }
}

#[tokio::test]
async fn a_server_that_is_not_there_is_transport() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);

    let error = client()
        .fetch(&signed(&format!("http://{address}"), "/signed/part"), LIMIT)
        .await
        .unwrap_err();

    assert_eq!(error, FusionError::Transport);
}
