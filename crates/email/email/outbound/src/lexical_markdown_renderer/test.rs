use super::*;

/// A one-request HTTP server that answers `status` with `body`.
fn answering(status: &'static str, body: &'static str) -> (String, std::thread::JoinHandle<()>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_millis(500)))
            .unwrap();
        let mut request = [0; 65536];
        let _ = stream.read(&mut request);
        let answer = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(answer.as_bytes()).unwrap();
    });
    (format!("http://{address}"), server)
}

fn renderer(url: String) -> LexicalMarkdownRenderer {
    LexicalMarkdownRenderer::new(LexicalClient::new("local-test-key".into(), url))
}

#[tokio::test(flavor = "current_thread")]
async fn returns_the_html_and_text_the_lexical_service_rendered() {
    let (url, server) = answering(
        "200 OK",
        r#"{"html":"<p><b><strong>Hi</strong></b></p>","text":"Hi"}"#,
    );
    let rendered = renderer(url).render("**Hi**").await.unwrap();
    server.join().unwrap();
    assert_eq!(rendered.html, "<p><b><strong>Hi</strong></b></p>");
    assert_eq!(rendered.text, "Hi");
}

/// The routes answer `BodyRenderFailed` with 502; any other error is a 500.
#[tokio::test(flavor = "current_thread")]
async fn a_failed_render_is_a_body_render_failure() {
    let (url, server) = answering("500 Internal Server Error", r#"{"message":"boom"}"#);
    let error = renderer(url).render("**Hi**").await.unwrap_err();
    server.join().unwrap();
    assert!(
        matches!(error, EmailErr::BodyRenderFailed(_)),
        "got: {error:?}"
    );
}
