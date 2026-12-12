//! Security and invariant unit tests for `macrod_core::domain`,
//! `macrod_core::transcript`, `macrod_core::adopted`, and `macrod_core::mux`.

use std::path::{Path, PathBuf};

use agent_client_protocol::schema::v1::{RequestId, SessionId, SessionInfo};
use agent_client_protocol::{Error, ErrorCode, RawJsonRpcMessage};
use serde_json::json;

use super::*;
use crate::adopted::{AdoptRegistration, AdoptedRecord, RECORD_VERSION, merge_registration};
use crate::mux::{
    InboundDecision, MuxRouter, PrimaryIntercept, ensure_initialize_capabilities,
    mcp_only_initialize_result, merge_session_list_values,
};
use crate::transcript::{ByteCursor, FrameError, decode_complete_lines};

#[test]
fn native_session_id_rejects_path_traversal_and_unsafe_inputs() {
    for bad in [
        "",
        ".",
        "..",
        "../secret",
        "..\\secret",
        "a/b",
        "a\\b",
        "/etc/passwd",
        "foo\0bar",
        "foo\nbar",
        "foo\rbar",
        "C:\\Windows\\System32",
        "C:secret",
        &"a".repeat(257),
    ] {
        assert!(
            NativeSessionId::try_new(bad).is_err(),
            "expected NativeSessionId to reject {bad:?}"
        );
        let quoted = serde_json::to_string(bad).unwrap();
        assert!(
            serde_json::from_str::<NativeSessionId>(&quoted).is_err(),
            "expected serde Deserialize to reject {bad:?}"
        );
    }

    for good in [
        "01955555-5555-7555-8555-555555555555",
        "session_abc-123.v2",
        &"a".repeat(256),
    ] {
        let parsed = NativeSessionId::try_new(good).expect("valid native session id");
        assert_eq!(parsed.as_str(), good);
    }
}

#[test]
fn adopted_session_id_rejects_traversal_and_malformed_uuids() {
    for bad in [
        "",
        "adopted:",
        "adopted:../../etc/passwd",
        "adopted:not-a-uuid",
        "not-adopted:01955555-5555-7555-8555-555555555555",
        "01955555-5555-7555-8555-555555555555",
        "adopted:01955555-5555-7555-8555-555555555555/extra",
    ] {
        assert!(
            AdoptedSessionId::parse(bad).is_err(),
            "expected AdoptedSessionId to reject {bad:?}"
        );
        let quoted = serde_json::to_string(bad).unwrap();
        assert!(serde_json::from_str::<AdoptedSessionId>(&quoted).is_err());
    }

    let id = AdoptedSessionId::new_v4();
    let wire = id.as_wire_string();
    assert!(wire.starts_with(ADOPTED_SESSION_PREFIX));
    assert_eq!(AdoptedSessionId::parse(&wire).unwrap(), id);
    assert!(id.filename().ends_with(".json"));
    assert!(!id.filename().contains(['/', '\\', '.']) || id.filename().matches('.').count() == 1);
}

#[test]
fn acp_session_id_separates_adopted_and_primary_strictly() {
    let adopted = AdoptedSessionId::new_v4();
    assert_eq!(
        AcpSessionId::parse(&adopted.as_wire_string()).unwrap(),
        AcpSessionId::Adopted(adopted)
    );
    // Malformed `adopted:` prefix must NEVER fall through to Primary.
    assert!(AcpSessionId::parse("adopted:../escape").is_err());
    assert!(AcpSessionId::parse("").is_err());
    assert!(AcpSessionId::parse("sess\n1").is_err());

    let primary = AcpSessionId::parse("primary-sess-1").unwrap();
    assert!(!primary.is_adopted());
    assert_eq!(primary.to_string(), "primary-sess-1");
}

#[test]
fn socket_path_enforces_absolute_nul_free_and_unix_sun_path_bounds() {
    assert!(SocketPath::try_new_unix("").is_err());
    assert!(SocketPath::try_new_unix("relative/run.sock").is_err());
    assert!(SocketPath::try_new_unix("/tmp/bad\0.sock").is_err());
    assert!(SocketPath::try_new_unix("/tmp/run/../../etc/evil.sock").is_err());
    assert!(SocketPath::try_new_unix("/tmp/..").is_err());
    assert!(
        serde_json::from_str::<SocketPath>(r#""/tmp/run/../../etc/evil.sock""#).is_err(),
        "serde deserialization must reject parent-dir traversal in SocketPath"
    );

    // Exactly 103 bytes succeeds; 104 bytes fails (macOS sun_path limit).
    let exact_103 = format!("/{}", "a".repeat(MAX_UNIX_SUN_PATH_BYTES - 1));
    assert_eq!(exact_103.len(), MAX_UNIX_SUN_PATH_BYTES);
    assert!(SocketPath::try_new_unix(&exact_103).is_ok());

    let too_long_104 = format!("/{}", "a".repeat(MAX_UNIX_SUN_PATH_BYTES));
    assert_eq!(too_long_104.len(), MAX_UNIX_SUN_PATH_BYTES + 1);
    assert!(SocketPath::try_new_unix(&too_long_104).is_err());

    // Windows named pipe validation.
    assert!(SocketPath::try_new_windows_pipe(r"\\.\pipe\macrod-mcp-default").is_ok());
    assert!(SocketPath::try_new_windows_pipe(r"\\.\pipe\").is_err());
    assert!(SocketPath::try_new_windows_pipe(r"\\.\pipe\.").is_err());
    assert!(SocketPath::try_new_windows_pipe(r"\\.\pipe\..").is_err());
    assert!(SocketPath::try_new_windows_pipe(r"\\.\pipe\bad\sub").is_err());
    assert!(SocketPath::try_new_windows_pipe(r"C:\tmp\sock").is_err());

    // Deterministic profile path builder rejects traversal in profile name.
    assert!(SocketPath::for_profile(Path::new("/tmp/macrod"), "../evil").is_err());
    assert!(SocketPath::for_profile(Path::new("/tmp/macrod"), "default").is_ok());
}

#[test]
fn terminal_address_and_model_slug_and_batch_limit_invariants() {
    assert!(TerminalAddress::try_new("").is_err());
    assert!(TerminalAddress::try_new("has space").is_err());
    for flag in ["-f", "--help", "--socket=/evil", "-"] {
        assert!(
            TerminalAddress::try_new(flag).is_err(),
            "TerminalAddress must reject CLI flag-like value {flag:?}"
        );
        let quoted = serde_json::to_string(flag).unwrap();
        assert!(
            serde_json::from_str::<TerminalAddress>(&quoted).is_err(),
            "serde deserialization must reject CLI flag-like TerminalAddress {flag:?}"
        );
    }
    assert!(TerminalAddress::try_new("line\nbreak").is_err());
    assert!(TerminalAddress::try_new("t7").is_ok());
    assert!(TerminalAddress::try_new("w1:p2").is_ok());
    assert_eq!(
        TerminalAddress::for_session("AB-cd_1234567890").as_str(),
        "macro-abcd12345678"
    );

    assert!(ModelSlug::try_new("").is_err());
    assert!(ModelSlug::try_new("/model").is_err());
    assert!(ModelSlug::try_new("gpt 5").is_err());
    assert!(ModelSlug::try_new("gpt-5.6").is_ok());

    assert!(TranscriptBatchLimit::try_new(0).is_err());
    assert!(TranscriptBatchLimit::try_new(DEFAULT_BATCH_LIMIT_BYTES + 1).is_err());
    assert!(TranscriptBatchLimit::try_new(DEFAULT_BATCH_LIMIT_BYTES).is_ok());
}

#[test]
fn dialog_identity_rejects_screen_change_seq_advance_or_non_blocked_status() {
    let screen = ScreenSnapshot::new("Do you want to proceed?\r\n1. Yes\r\n");
    assert_eq!(screen.as_str(), "Do you want to proceed?\n1. Yes\n");

    let id = DialogIdentity::new(StateChangeSeq::new(7), screen.clone());
    assert!(id.matches(StateChangeSeq::new(7), &screen, AgentStatus::Blocked));
    assert!(!id.matches(StateChangeSeq::new(8), &screen, AgentStatus::Blocked));
    assert!(!id.matches(
        StateChangeSeq::new(7),
        &ScreenSnapshot::new("different"),
        AgentStatus::Blocked
    ));
    assert!(!id.matches(StateChangeSeq::new(7), &screen, AgentStatus::Working));
    assert!(!id.matches(StateChangeSeq::new(7), &screen, AgentStatus::Idle));
}

#[test]
fn pure_transcript_framing_handles_partial_lines_truncation_and_limits() {
    let limit = TranscriptBatchLimit::try_new(16).unwrap();
    let batch = decode_complete_lines(b"{\"a\":1}\n{\"b\":", limit).unwrap();
    assert_eq!(batch.lines, vec!["{\"a\":1}"]);
    assert_eq!(batch.bytes_consumed, 8);

    // Undersized incomplete chunk waits cleanly.
    let partial = decode_complete_lines(b"{\"partial\":1", limit).unwrap();
    assert!(partial.lines.is_empty());
    assert_eq!(partial.bytes_consumed, 0);

    // Oversized line without newline fails cleanly.
    let oversized = decode_complete_lines(&[b'x'; 16], limit);
    assert_eq!(oversized, Err(FrameError::RecordExceedsLimit { limit }));

    // Truncation and inode replacement are caught by ByteCursor.
    let mut cursor = ByteCursor::default();
    cursor.check_file_state(100, Some((1, 42))).unwrap();
    cursor
        .consume_chunk(b"line1\n", TranscriptBatchLimit::MAX)
        .unwrap();
    assert_eq!(cursor.offset, 6);
    assert_eq!(
        cursor.check_file_state(4, Some((1, 42))),
        Err(FrameError::ReplacedOrTruncated)
    );
    assert_eq!(
        cursor.check_file_state(100, Some((1, 99))),
        Err(FrameError::ReplacedOrTruncated)
    );
}

#[test]
fn merge_registration_upgrades_steering_without_clobbering_metadata() {
    let mut record = AdoptedRecord {
        version: RECORD_VERSION,
        acp_session_id: AdoptedSessionId::new_v4(),
        macro_session_id: None,
        harness_kind: HarnessKind::ClaudeCode,
        native_session_id: Some(NativeSessionId::try_new("sess-1").unwrap()),
        transcript_path: None,
        cwd: PathBuf::from("/work/repo"),
        title: None,
        steering: SteeringTarget::ObserveOnly,
        started_at: 100,
    };

    let upgraded = AdoptRegistration {
        harness_kind: HarnessKind::ClaudeCode,
        native_session_id: Some(NativeSessionId::try_new("sess-1").unwrap()),
        transcript_path: Some(PathBuf::from("/tmp/t.jsonl")),
        cwd: PathBuf::from("/work/repo"),
        title: Some("Fix tests".to_owned()),
        steering: SteeringTarget::HerdrCore {
            bin: PathBuf::from("/usr/bin/hc"),
            terminal_id: TerminalAddress::try_new("t7").unwrap(),
            socket: None,
        },
    };
    assert!(merge_registration(&mut record, upgraded));
    assert_eq!(record.transcript_path, Some(PathBuf::from("/tmp/t.jsonl")));
    assert_eq!(record.title.as_deref(), Some("Fix tests"));
    assert!(matches!(record.steering, SteeringTarget::HerdrCore { .. }));

    // Subsequent ObserveOnly registration never downgrades steering or title.
    let downgrade = AdoptRegistration {
        harness_kind: HarnessKind::ClaudeCode,
        native_session_id: Some(NativeSessionId::try_new("sess-1").unwrap()),
        transcript_path: Some(PathBuf::from("/tmp/other.jsonl")),
        cwd: PathBuf::from("/work/repo"),
        title: Some("Other".to_owned()),
        steering: SteeringTarget::ObserveOnly,
    };
    assert!(!merge_registration(&mut record, downgrade));
    assert_eq!(record.title.as_deref(), Some("Fix tests"));
}

#[test]
fn mux_router_pure_routing_capabilities_and_list_merge() {
    // Initialize capability injection with primary harness.
    let mut result = json!({"protocolVersion": 1, "agentCapabilities": {}});
    ensure_initialize_capabilities(&mut result);
    assert_eq!(result["agentCapabilities"]["loadSession"], json!(true));
    assert_eq!(
        result["agentCapabilities"]["sessionCapabilities"]["list"],
        json!({})
    );

    // MCP-only initialize result advertises macrod-adopted + list/load.
    let mcp_init = mcp_only_initialize_result("0.1.0");
    assert_eq!(mcp_init["agentInfo"]["name"], json!("macrod-adopted"));
    assert_eq!(mcp_init["agentCapabilities"]["loadSession"], json!(true));

    // Merge session lists preserving primary and deduplicating.
    let adopted_id = AdoptedSessionId::new_v4();
    let merged = merge_session_list_values(
        json!({"sessions": [{"sessionId": "primary-1", "cwd": "/repo"}]}),
        vec![
            SessionInfo::new(SessionId::new("primary-1"), PathBuf::from("/repo")),
            SessionInfo::new(adopted_id.to_acp_session_id(), PathBuf::from("/repo")),
        ],
    );
    let ids: Vec<&str> = merged["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["sessionId"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["primary-1", adopted_id.as_wire_string().as_str()]);

    // Pure MuxRouter in MCP-only mode refuses session/new and serves initialize.
    let mut mcp_mux = MuxRouter::new(false, "v-test");
    let init_req: RawJsonRpcMessage = serde_json::from_value(json!({
        "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": 1}
    }))
    .unwrap();
    match mcp_mux.route_from_service(init_req, |_| false) {
        InboundDecision::RespondImmediately(RawJsonRpcMessage::Response(
            agent_client_protocol::schema::v1::Response::Result { result, .. },
        )) => assert_eq!(
            serde_json::to_value(result).unwrap()["agentInfo"]["version"],
            "v-test",
            "macrod's own initialize answer reports the version it was given"
        ),
        other => panic!("expected an immediate initialize result, got {other:?}"),
    }
    let new_req: RawJsonRpcMessage = serde_json::from_value(json!({
        "jsonrpc": "2.0", "id": 1, "method": "session/new", "params": {"cwd": "/repo", "mcpServers": []}
    }))
    .unwrap();
    match mcp_mux.route_from_service(new_req, |_| false) {
        InboundDecision::RespondImmediately(RawJsonRpcMessage::Response(
            agent_client_protocol::schema::v1::Response::Error { error, .. },
        )) => assert_eq!(error.code, ErrorCode::MethodNotFound),
        other => panic!("expected immediate MethodNotFound, got {other:?}"),
    }

    // Adopted request ID response correlation.
    let req_id = AdoptedRequestId::new(42).to_request_id();
    let resp: RawJsonRpcMessage = serde_json::from_value(json!({
        "jsonrpc": "2.0", "id": req_id, "result": {"outcome": {"outcome": "selected", "optionId": "allow"}}
    }))
    .unwrap();
    assert!(matches!(
        mcp_mux.route_from_service(resp, |_| false),
        InboundDecision::DeliverAdoptedResponse { .. }
    ));

    // Primary error on session/list triggers adopted fallback intercept.
    let mut primary_mux = MuxRouter::new(true, "v-test");
    let list_req: RawJsonRpcMessage = serde_json::from_value(json!({
        "jsonrpc": "2.0", "id": 9, "method": "session/list", "params": {}
    }))
    .unwrap();
    assert!(matches!(
        primary_mux.route_from_service(list_req, |_| false),
        InboundDecision::ForwardToPrimary(_)
    ));
    let err_frame = RawJsonRpcMessage::response(
        RequestId::Number(9),
        Err(Error::new(ErrorCode::MethodNotFound.into(), "unsupported")),
    );
    assert!(matches!(
        primary_mux.intercept_primary_frame(err_frame),
        PrimaryIntercept::FallbackSessionListOnError { .. }
    ));
}
