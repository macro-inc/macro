use super::*;

use std::collections::HashMap;
use std::path::PathBuf;

const ACP_READY: &str = r#"{"ts":"2026-09-03T16:31:52.342Z","direction":"to_server","content":{"type":"event","event":"acp_ready"}}"#;
const INITIALIZE_REQ: &str = r#"{"direction":"to_runtime","content":{"id":"req-0","type":"acp","method":"initialize","params":{"protocolVersion":1,"clientCapabilities":{"fs":{"readTextFile":false,"writeTextFile":false},"terminal":false}},"jsonrpc":"2.0"}}"#;
const INITIALIZE_RES: &str = r#"{"direction":"to_server","content":{"id":"req-0","type":"acp","result":{"agentInfo":{"name":"macro-inmem","version":"0.1.0"},"authMethods":[],"protocolVersion":1,"agentCapabilities":{"auth":{},"loadSession":false,"mcpCapabilities":{"sse":false,"http":false},"promptCapabilities":{"audio":false,"image":false,"embeddedContext":false},"sessionCapabilities":{}}},"jsonrpc":"2.0"}}"#;
const SESSION_NEW_REQ: &str = r#"{"direction":"to_runtime","content":{"id":"req-1","type":"acp","method":"session/new","params":{"cwd":"/workspace","mcpServers":[]},"jsonrpc":"2.0"}}"#;
const SESSION_NEW_RES: &str = r#"{"direction":"to_server","content":{"id":"req-1","type":"acp","result":{"sessionId":"sess-1"},"jsonrpc":"2.0"}}"#;
const PROMPT_REQ: &str = r#"{"direction":"to_runtime","content":{"id":"req-2","type":"acp","method":"session/prompt","params":{"prompt":[{"text":"hello","type":"text"}],"sessionId":"sess-1"},"jsonrpc":"2.0"}}"#;
const AGENT_CHUNK: &str = r#"{"direction":"to_server","content":{"type":"acp","method":"session/update","params":{"update":{"content":{"text":"world","type":"text"},"sessionUpdate":"agent_message_chunk"},"sessionId":"sess-1"},"jsonrpc":"2.0"}}"#;
const PROMPT_RES: &str = r#"{"direction":"to_server","content":{"id":"req-2","type":"acp","result":{"stopReason":"end_turn"},"jsonrpc":"2.0"}}"#;
const NOTIFICATION_FRAME: &str = r#"{"direction":"notification","content":{"id":"notif-1","type":"acp","method":"session/prompt","params":{"prompt":[{"text":"background update","type":"text"}],"sessionId":"sess-1"},"jsonrpc":"2.0"}}"#;

struct FakeReader {
    files: HashMap<PathBuf, String>,
}

impl FakeReader {
    fn with_file(path: impl Into<PathBuf>, contents: impl Into<String>) -> Self {
        let mut files = HashMap::new();
        files.insert(path.into(), contents.into());
        Self { files }
    }
}

impl RecordingReader for FakeReader {
    fn read_to_string(&self, path: &Path) -> Result<String, io::Error> {
        self.files.get(path).cloned().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("missing fixture: {}", path.display()),
            )
        })
    }
}

#[tokio::test]
async fn parse_skips_blank_lines_and_counts_acp_messages() {
    let jsonl = format!("\n{ACP_READY}\n   \n{INITIALIZE_REQ}\n{NOTIFICATION_FRAME}\n\t\n");
    let recording = JsonlRecording::parse(&jsonl).expect("valid recording");

    // acp_ready is a lifecycle event (excluded); to_runtime + notification count.
    assert_eq!(recording.acp_messages(), 2);

    let entries = recording
        .list_by_session(recording.session())
        .await
        .expect("matching session entries");
    assert_eq!(entries.len(), 3);
    assert!(matches!(entries[0].content, Message::ToServer(_)));
    assert!(matches!(entries[1].content, Message::ToRuntime(_)));
    assert!(matches!(entries[2].content, Message::Notification(_)));

    let other_entries = recording
        .list_by_session(AgentSessionId::new())
        .await
        .expect("unknown session returns empty queue");
    assert!(other_entries.is_empty());
}

#[test]
fn parse_reports_one_based_line_number_across_blank_lines() {
    let jsonl = format!("{ACP_READY}\n\n   \nnot-json\n");
    let error = JsonlRecording::parse(&jsonl).expect_err("malformed line must fail");

    match error {
        RecordingError::Frame { line, .. } => assert_eq!(line, 4),
        other => panic!("expected frame error on line 4, got: {other:?}"),
    }
}

#[test]
fn parse_rejects_unknown_direction_and_invalid_frame_payloads() {
    let bad_direction = r#"{"direction":"sideways","content":{}}"#;
    match JsonlRecording::parse(bad_direction) {
        Err(RecordingError::Frame { line: 1, .. }) => {}
        other => panic!("expected frame error on line 1, got: {other:?}"),
    }

    for (line_idx, bad_line) in [
        (2, r#"{"direction":"to_server","content":{"type":"bogus"}}"#),
        (2, r#"{"direction":"to_runtime","content":"not-an-object"}"#),
        (
            2,
            r#"{"direction":"notification","content":"not-an-object"}"#,
        ),
    ] {
        let jsonl = format!("{ACP_READY}\n{bad_line}\n");
        match JsonlRecording::parse(&jsonl) {
            Err(RecordingError::Frame { line, .. }) => assert_eq!(line, line_idx),
            other => panic!("expected frame error on line {line_idx}, got: {other:?}"),
        }
    }
}

#[tokio::test]
async fn load_and_fold_folds_single_turn_through_reader_port() {
    let jsonl = [
        ACP_READY,
        INITIALIZE_REQ,
        INITIALIZE_RES,
        SESSION_NEW_REQ,
        SESSION_NEW_RES,
        PROMPT_REQ,
        AGENT_CHUNK,
        PROMPT_RES,
    ]
    .join("\n");
    let path = Path::new("virtual/session.jsonl");
    let reader = FakeReader::with_file(path, jsonl);

    let folded = load_and_fold(&reader, path)
        .await
        .expect("folding valid recording succeeds");

    assert_eq!(folded.stats.acp_messages, 7);
    assert_eq!(folded.stats.folded_messages, 2);
    assert_eq!(folded.messages.len(), 2);
    assert_eq!(
        folded.metadata.harness,
        agent_fold_core::model::Harness::Macro
    );
    assert_eq!(folded.messages[0].last_text().as_deref(), Some("hello"));
    assert_eq!(folded.messages[1].last_text().as_deref(), Some("world"));
}

#[tokio::test]
async fn load_and_fold_propagates_reader_io_errors() {
    let reader = FakeReader {
        files: HashMap::new(),
    };
    let error = load_and_fold(&reader, Path::new("missing.jsonl"))
        .await
        .expect_err("missing file must error");

    match error {
        RecordingError::Io(io_error) => assert_eq!(io_error.kind(), io::ErrorKind::NotFound),
        other => panic!("expected io error, got: {other:?}"),
    }
}
