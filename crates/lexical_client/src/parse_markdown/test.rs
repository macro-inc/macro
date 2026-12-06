use super::*;

#[test]
fn connection_prompt_matches_the_lexical_service_request() {
    let prompt = AgentConnectionPrompt {
        agent_tag: "@codex".into(),
        message: "Connect Codex, then mention me again.".into(),
        chip: AgentConnectionChip {
            app_slug: "codex-cloud".into(),
            name: "Codex".into(),
            target: "harness".into(),
        },
    };
    let wire = serde_json::to_value(AgentConnectionPromptRequest {
        connection_prompt: &prompt,
    })
    .unwrap();
    assert_eq!(
        wire,
        serde_json::json!({
            "connectionPrompt": {
                "agentTag": "@codex",
                "message": "Connect Codex, then mention me again.",
                "chip": { "appSlug": "codex-cloud", "name": "Codex", "target": "harness" }
            }
        })
    );
}

#[test]
fn markdown_snapshot_options_preserve_omitted_and_empty_pins() {
    let omitted = serde_json::to_value(MarkdownSnapshotRequest {
        markdown: "",
        initial_pins: MarkdownSnapshotOptions::default().initial_pins.as_deref(),
    })
    .unwrap();
    assert_eq!(omitted, serde_json::json!({ "markdown": "" }));

    let explicit = MarkdownSnapshotOptions {
        initial_pins: Some(vec![]),
    };
    let empty = serde_json::to_value(MarkdownSnapshotRequest {
        markdown: "",
        initial_pins: explicit.initial_pins.as_deref(),
    })
    .unwrap();
    assert_eq!(
        empty,
        serde_json::json!({ "markdown": "", "initialPins": [] })
    );

    let populated = MarkdownSnapshotOptions {
        initial_pins: Some(vec!["field".into()]),
    };
    let pinned = serde_json::to_value(MarkdownSnapshotRequest {
        markdown: "# Task body",
        initial_pins: populated.initial_pins.as_deref(),
    })
    .unwrap();
    assert_eq!(
        pinned,
        serde_json::json!({ "markdown": "# Task body", "initialPins": ["field"] })
    );
}

/// A refusal keeps its status and whether the document was missing, never
/// the body, which can quote document content.
#[test]
fn an_unexpected_response_keeps_no_body() {
    let missing = UnexpectedResponse::new(
        reqwest::StatusCode::NOT_FOUND,
        r#"{"message":"Document not found"}"#,
    );
    assert!(missing.is_document_not_found());
    let refused = UnexpectedResponse::new(
        reqwest::StatusCode::BAD_REQUEST,
        r#"{"message":"SENTINEL ada@example.com wrote this"}"#,
    );
    assert!(!refused.is_document_not_found());
    let text = format!("{refused} {refused:?}");
    assert!(!text.contains("SENTINEL"), "{text}");
    assert!(text.contains("400"), "{text}");
}

/// A failed render names the class of error the service failed with, so the
/// caller's span says why without the body.
#[test]
fn an_unexpected_response_names_the_error_kind() {
    let failed = UnexpectedResponse::new(
        reqwest::StatusCode::INTERNAL_SERVER_ERROR,
        r#"{"error":true,"message":"Internal server error","kind":"ReferenceError"}"#,
    );
    assert_eq!(
        failed.to_string(),
        "the lexical service answered 500 Internal Server Error (ReferenceError)"
    );
    let unnamed = UnexpectedResponse::new(reqwest::StatusCode::BAD_GATEWAY, "upstream down");
    assert_eq!(
        unnamed.to_string(),
        "the lexical service answered 502 Bad Gateway"
    );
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

/// A refused snapshot conversion leaves the answer's body out of the error
/// and of every trace line.
#[tokio::test(flavor = "current_thread")]
async fn a_refused_conversion_keeps_its_body_out_of_errors_and_traces() {
    let captured = Captured::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(captured.clone())
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let (url, server) = answering(
        "400 Bad Request",
        r#"{"message":"SENTINEL ada@example.com wrote this"}"#,
    );
    let client = crate::LexicalClient::new("local-test-key".into(), url);
    let error = client
        .markdown_to_loro_snapshot("Body", MarkdownSnapshotOptions::default())
        .await
        .unwrap_err();
    server.join().unwrap();
    let traced = String::from_utf8_lossy(&captured.0.lock().unwrap()).to_string();
    assert!(
        traced.contains("unexpected response from lexical service"),
        "{traced}"
    );
    let text = format!("{error} {error:?} {error:#} {traced}");
    assert!(!text.contains("SENTINEL"), "{text}");
}
