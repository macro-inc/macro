use std::io::{Read, Write};

use super::{SnapshotAlreadyExists, SyncServiceClient, encode_initialize_from_snapshot_request};

#[test]
fn test_encode_initialize_from_snapshot_request() {
    let encoded = encode_initialize_from_snapshot_request(&[1, 2, 3]).unwrap();
    assert_eq!(encoded, vec![3, 0, 0, 0, 1, 2, 3]);
}

#[tokio::test]
async fn existing_snapshot_is_a_typed_conflict() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let mut request = Vec::new();
        let mut byte = [0];
        while !request.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
        }
        let mut body = [0; 7];
        stream.read_exact(&mut body).unwrap();
        assert_eq!(body, [3, 0, 0, 0, 1, 2, 3]);
        stream
            .write_all(b"HTTP/1.1 409 Conflict\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .unwrap();
    });
    let client = SyncServiceClient::new("local-test-key".to_string(), format!("http://{address}"));
    let error = client
        .initialize_from_snapshot("form-layout", &[1, 2, 3])
        .await
        .unwrap_err();
    server.join().unwrap();
    assert!(error.is::<SnapshotAlreadyExists>());
}

/// Every trace line written while a test runs.
#[derive(Clone, Default)]
struct Captured(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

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

impl<'writer> tracing_subscriber::fmt::MakeWriter<'writer> for Captured {
    type Writer = Captured;

    fn make_writer(&'writer self) -> Self::Writer {
        self.clone()
    }
}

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

/// A refused initialization leaves the answer's body out of the error and of
/// every trace line.
#[tokio::test(flavor = "current_thread")]
async fn a_refused_initialization_keeps_its_body_out_of_errors_and_traces() {
    let captured = Captured::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(captured.clone())
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let (url, server) = answering(
        "500 Internal Server Error",
        r#"{"message":"SENTINEL ada@example.com wrote this"}"#,
    );
    let client = SyncServiceClient::new("local-test-key".to_string(), url);
    let error = client
        .initialize_from_snapshot("document", &[1, 2, 3])
        .await
        .unwrap_err();
    server.join().unwrap();
    let traced = String::from_utf8_lossy(&captured.0.lock().unwrap()).to_string();
    assert!(
        traced.contains("unexpected response from sync service"),
        "{traced}"
    );
    let text = format!("{error} {error:?} {error:#} {traced}");
    assert!(!text.contains("SENTINEL"), "{text}");
}
