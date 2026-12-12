use std::path::PathBuf;

use agent_session_id::AgentSessionId;
use serde_json::{Value, json};
use uuid::Uuid;

use super::*;
use crate::domain::{
    HarnessKind, NativeSessionId, SocketPath, SteeringMode, SteeringTarget, TerminalAddress,
    WorkdirPath,
};

#[test]
fn initialize_negotiates_supported_version_and_advertises_tools_and_prompts() {
    let line = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "2024-11-05" }
    })
    .to_string();

    let McpDispatch::Respond(response) = dispatch_jsonrpc_line(&line, "1.2.3") else {
        panic!("expected immediate response for initialize");
    };
    assert_eq!(response["id"], 1);
    assert_eq!(response["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(response["result"]["serverInfo"]["name"], "macrod");
    assert_eq!(response["result"]["serverInfo"]["version"], "1.2.3");
    assert!(response["result"]["capabilities"]["tools"].is_object());
    assert!(response["result"]["capabilities"]["prompts"].is_object());

    // Unknown future version falls back to our default supported version.
    let unknown_version = json!({
        "jsonrpc": "2.0",
        "id": "init-2",
        "method": "initialize",
        "params": { "protocolVersion": "2099-01-01" }
    })
    .to_string();
    let McpDispatch::Respond(fallback) = dispatch_jsonrpc_line(&unknown_version, "1.2.3") else {
        panic!("expected immediate response");
    };
    assert_eq!(fallback["result"]["protocolVersion"], MCP_PROTOCOL_VERSION);
}

#[test]
fn notifications_produce_no_response_and_ping_succeeds() {
    let initialized = json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    })
    .to_string();
    assert_eq!(
        dispatch_jsonrpc_line(&initialized, "0.1.0"),
        McpDispatch::Ignore
    );
    assert_eq!(dispatch_jsonrpc_line("   ", "0.1.0"), McpDispatch::Ignore);

    let ping = json!({
        "jsonrpc": "2.0",
        "id": 7,
        "method": "ping"
    })
    .to_string();
    let McpDispatch::Respond(resp) = dispatch_jsonrpc_line(&ping, "0.1.0") else {
        panic!("expected ping response");
    };
    assert_eq!(resp, json!({ "jsonrpc": "2.0", "id": 7, "result": {} }));
}

#[test]
fn tools_list_and_prompts_endpoints_return_expected_contracts() {
    let tools_req = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }).to_string();
    let McpDispatch::Respond(tools_resp) = dispatch_jsonrpc_line(&tools_req, "0.1.0") else {
        panic!("expected tools/list response");
    };
    let names: Vec<&str> = tools_resp["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert_eq!(
        names,
        vec![
            TOOL_REMOTE_CONNECT,
            TOOL_REMOTE_STATUS,
            TOOL_REMOTE_DISCONNECT
        ]
    );

    let prompts_req = json!({ "jsonrpc": "2.0", "id": 3, "method": "prompts/list" }).to_string();
    let McpDispatch::Respond(prompts_resp) = dispatch_jsonrpc_line(&prompts_req, "0.1.0") else {
        panic!("expected prompts/list response");
    };
    assert_eq!(
        prompts_resp["result"]["prompts"][0]["name"],
        PROMPT_MACRO_RC
    );

    let get_prompt = json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "prompts/get",
        "params": {
            "name": PROMPT_MACRO_RC,
            "arguments": { "title": "Fix parser edge case" }
        }
    })
    .to_string();
    let McpDispatch::Respond(prompt_resp) = dispatch_jsonrpc_line(&get_prompt, "0.1.0") else {
        panic!("expected prompts/get response");
    };
    let body = prompt_resp["result"]["messages"][0]["content"]["text"]
        .as_str()
        .expect("prompt text");
    assert!(body.contains(TOOL_REMOTE_CONNECT));
    assert!(body.contains("Fix parser edge case"));

    let bad_prompt = json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "prompts/get",
        "params": { "name": "nonexistent" }
    })
    .to_string();
    let McpDispatch::Respond(err_resp) = dispatch_jsonrpc_line(&bad_prompt, "0.1.0") else {
        panic!("expected error response");
    };
    assert_eq!(err_resp["error"]["code"], -32602);
}

#[test]
fn tools_call_parses_valid_requests_and_rejects_traversal_and_malformed_frames() {
    let bot_uuid = Uuid::new_v4();
    let connect_req = json!({
        "jsonrpc": "2.0",
        "id": 10,
        "method": "tools/call",
        "params": {
            "name": TOOL_REMOTE_CONNECT,
            "arguments": {
                "title": "  Investigate build  ",
                "summary": "Reviewing crate dependencies",
                "cwd": "/workspace/project",
                "session_id": "sess-123",
                "transcript_path": "/home/user/.claude/projects/x/sess-123.jsonl",
                "bot_id": bot_uuid.to_string(),
                "profile": "work_laptop"
            }
        }
    })
    .to_string();

    let McpDispatch::CallTool(call) = dispatch_jsonrpc_line(&connect_req, "0.1.0") else {
        panic!("expected CallTool dispatch");
    };
    assert_eq!(call.id, 10);
    let ToolCallKind::Connect(input) = call.call else {
        panic!("expected Connect input");
    };
    assert_eq!(input.title.as_deref(), Some("Investigate build"));
    assert_eq!(
        input.summary.as_deref(),
        Some("Reviewing crate dependencies")
    );
    assert_eq!(input.cwd, Some(PathBuf::from("/workspace/project")));
    assert_eq!(
        input.session_id,
        Some(NativeSessionId::try_new("sess-123").unwrap())
    );
    assert_eq!(input.bot_id, Some(bot_uuid));
    assert_eq!(input.profile.as_deref(), Some("work_laptop"));

    // Path traversal in `session_id` is rejected at JSON-RPC dispatch.
    for bad_session_id in ["../secret", "a/b", "a\\b", "..", "."] {
        let req = json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": {
                "name": TOOL_REMOTE_CONNECT,
                "arguments": { "session_id": bad_session_id }
            }
        })
        .to_string();
        let McpDispatch::Respond(err) = dispatch_jsonrpc_line(&req, "0.1.0") else {
            panic!("traversal session_id `{bad_session_id}` must be rejected");
        };
        assert_eq!(err["error"]["code"], -32602);
    }

    // Malformed JSON -> -32700 Parse Error.
    let McpDispatch::Respond(parse_err) = dispatch_jsonrpc_line("{not-json", "0.1.0") else {
        panic!("expected parse error");
    };
    assert_eq!(parse_err["error"]["code"], -32700);

    // Oversized frame -> -32600 Invalid Request.
    let oversized = "x".repeat(MAX_IPC_FRAME_BYTES + 1);
    let McpDispatch::Respond(size_err) = dispatch_jsonrpc_line(&oversized, "0.1.0") else {
        panic!("expected oversized frame rejection");
    };
    assert_eq!(size_err["error"]["code"], -32600);

    // NUL byte -> -32600 Invalid Request.
    let McpDispatch::Respond(nul_err) = dispatch_jsonrpc_line(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\0\"}",
        "0.1.0",
    ) else {
        panic!("expected NUL byte rejection");
    };
    assert_eq!(nul_err["error"]["code"], -32600);
}

#[test]
fn ipc_frame_encoding_and_decoding_enforce_bounds_and_safety() {
    let connect = IpcRequest::Connect(Box::new(IpcConnectRequest {
        harness: HarnessKind::ClaudeCode,
        native_session_id: Some(NativeSessionId::try_new("abc-123").unwrap()),
        transcript_path: Some(PathBuf::from("/home/user/.claude/projects/p/abc-123.jsonl")),
        cwd: WorkdirPath::try_new("/workspace/repo").unwrap(),
        repo_url: Some("https://github.com/example/repo".to_owned()),
        title: Some("Add feature".to_owned()),
        summary: None,
        bot_id: None,
        steering: SteeringTarget::HerdrCore {
            bin: PathBuf::from("/usr/local/bin/hc"),
            terminal_id: TerminalAddress::try_new("t7").unwrap(),
            socket: Some(SocketPath::try_new_unix("/tmp/hc.sock").unwrap()),
        },
        warnings: vec![],
    }));

    let encoded = encode_ipc_request(&connect).expect("valid connect encodes");
    let decoded = decode_ipc_request(&encoded).expect("valid connect decodes");
    assert_eq!(decoded, connect);

    // Reject `..` traversal in transcript_path.
    let traversal = IpcRequest::Connect(Box::new(IpcConnectRequest {
        harness: HarnessKind::ClaudeCode,
        native_session_id: None,
        transcript_path: Some(PathBuf::from("/home/user/.claude/../../etc/passwd")),
        cwd: WorkdirPath::try_new("/workspace/repo").unwrap(),
        repo_url: None,
        title: None,
        summary: None,
        bot_id: None,
        steering: SteeringTarget::ObserveOnly,
        warnings: vec![],
    }));
    assert!(matches!(
        encode_ipc_request(&traversal),
        Err(McpError::UnsafeTranscriptPath(_))
    ));

    // Reject oversized IPC response.
    let huge = "a".repeat(MAX_IPC_FRAME_BYTES + 8);
    assert!(matches!(
        decode_ipc_request(&huge),
        Err(McpError::FrameTooLarge { .. })
    ));

    // Response round-trip.
    let session_id = AgentSessionId::new_from_uuid(Uuid::new_v4());
    let response = IpcResponse::Connected(ConnectToolOutput {
        session_id,
        url: build_session_url("https://example.test/app/", session_id),
        status: ConnectStatus::Connected,
        mode: SteeringMode::Bidirectional,
        harness: HarnessKind::ClaudeCode,
        transport: McpTransport::LocalIpc,
        warnings: vec![],
    });
    let encoded_resp = encode_ipc_response(&response).expect("encode response");
    assert_eq!(decode_ipc_response(&encoded_resp).unwrap(), response);
    assert!(encoded_resp.contains(&format!("https://example.test/app/agent/{session_id}")));
}

#[test]
fn process_ancestry_classifies_all_supported_harnesses_and_skips_macrod() {
    let cases = [
        ("claude", vec!["claude"], Some(HarnessKind::ClaudeCode)),
        ("codex", vec!["codex"], Some(HarnessKind::Codex)),
        ("opencode", vec!["opencode"], Some(HarnessKind::OpenCode)),
        ("cursor", vec!["Cursor.exe"], Some(HarnessKind::Cursor)),
        (
            "windsurf",
            vec!["/opt/Windsurf/windsurf"],
            Some(HarnessKind::Windsurf),
        ),
        ("agy", vec!["agy"], Some(HarnessKind::Antigravity)),
        (
            "antigravity-cli",
            vec!["antigravity-cli"],
            Some(HarnessKind::Antigravity),
        ),
        ("gemini", vec!["gemini"], Some(HarnessKind::GeminiCli)),
        (
            "node",
            vec![
                "node",
                "/usr/local/lib/node_modules/@anthropic-ai/claude-code/cli.js",
            ],
            Some(HarnessKind::ClaudeCode),
        ),
        (
            "node",
            vec![
                "node",
                "/usr/local/lib/node_modules/@openai/codex/bin/codex.js",
            ],
            Some(HarnessKind::Codex),
        ),
        ("macrod", vec!["macrod", "mcp"], None),
        ("bash", vec!["bash", "-lc", "echo hi"], None),
    ];
    for (name, args, expected) in cases {
        let cmdline: Vec<String> = args.into_iter().map(str::to_owned).collect();
        assert_eq!(
            classify_process_name(name, &cmdline),
            expected,
            "failed for process `{name}`"
        );
    }

    let ancestors = vec![
        ProcessSample {
            pid: 100,
            name: "macrod".to_owned(),
            cmdline: vec!["macrod".to_owned(), "mcp".to_owned()],
        },
        ProcessSample {
            pid: 99,
            name: "sh".to_owned(),
            cmdline: vec!["sh".to_owned(), "-c".to_owned(), "macrod mcp".to_owned()],
        },
        ProcessSample {
            pid: 42,
            name: "claude".to_owned(),
            cmdline: vec!["claude".to_owned()],
        },
    ];
    assert_eq!(
        classify_ancestry(&ancestors),
        Some(DetectedHost {
            kind: HarnessKind::ClaudeCode,
            pid: 42,
        })
    );
}

#[test]
fn claude_session_json_parsing_validates_native_session_id_and_cwd() {
    let raw = r#"{"pid": 12345, "sessionId": "550e8400-e29b-41d4-a716-446655440000", "cwd": "/workspace/demo"}"#;
    let hint = parse_claude_session_file(raw).expect("valid claude session file");
    assert_eq!(
        hint.session_id.as_str(),
        "550e8400-e29b-41d4-a716-446655440000"
    );
    assert_eq!(
        hint.cwd.as_ref().map(WorkdirPath::as_path),
        Some(std::path::Path::new("/workspace/demo"))
    );
    assert_eq!(hint.pid, Some(12345));

    let traversal = r#"{"sessionId": "../../etc/passwd", "cwd": "/tmp"}"#;
    assert!(parse_claude_session_file(traversal).is_err());

    let nul_payload = "{\"sessionId\": \"abc\0def\"}";
    assert!(matches!(
        parse_claude_session_file(nul_payload),
        Err(McpError::ContainsNul)
    ));
}

#[test]
fn transcript_path_validation_blocks_arbitrary_secret_reads() {
    let allowed = vec![
        PathBuf::from("/home/user/.claude/projects"),
        PathBuf::from("/home/user/.codex/sessions"),
        PathBuf::from("/home/user/.gemini/antigravity/brain"),
        PathBuf::from("/home/user/.gemini/tmp"),
        PathBuf::from("/home/user/.local/share/opencode"),
    ];

    assert!(
        validate_transcript_path(
            &PathBuf::from("/home/user/.claude/projects/-workspace-app/sess-1.jsonl"),
            &allowed
        )
        .is_ok()
    );
    assert!(
        validate_transcript_path(
            &PathBuf::from("/home/user/.codex/sessions/2026/rollout-1.jsonl"),
            &allowed
        )
        .is_ok()
    );

    // Reject sensitive files outside allowed harness roots (including workspace `.jsonl`!).
    assert!(validate_transcript_path(&PathBuf::from("/etc/shadow"), &allowed).is_err());
    assert!(
        validate_transcript_path(&PathBuf::from("/workspace/app/transcript.jsonl"), &allowed)
            .is_err()
    );
    assert!(
        validate_transcript_path(&PathBuf::from("/home/user/.ssh/id_rsa.jsonl"), &allowed).is_err()
    );
    // Reject non-.jsonl files even inside allowed roots.
    assert!(
        validate_transcript_path(&PathBuf::from("/home/user/.claude/projects/.env"), &allowed)
            .is_err()
    );
    // Reject uncanonicalized `..` traversal.
    assert!(
        validate_transcript_path(
            &PathBuf::from("/home/user/.claude/projects/../../.ssh/id_rsa.jsonl"),
            &allowed
        )
        .is_err()
    );
    // Reject relative paths.
    assert!(validate_transcript_path(&PathBuf::from("relative.jsonl"), &allowed).is_err());
}

#[test]
fn steering_binary_validation_rejects_arbitrary_executables() {
    for bad_bin in ["/bin/sh", "/usr/bin/bash", "hc", "/tmp/../bin/hc", ""] {
        let target = SteeringTarget::HerdrCore {
            bin: PathBuf::from(bad_bin),
            terminal_id: TerminalAddress::try_new("t7").unwrap(),
            socket: None,
        };
        assert!(
            validate_steering_target(&target).is_err(),
            "expected `{bad_bin}` to be rejected for HerdrCore"
        );
    }

    let valid_core = SteeringTarget::HerdrCore {
        bin: PathBuf::from("/usr/local/bin/hc"),
        terminal_id: TerminalAddress::try_new("t7").unwrap(),
        socket: None,
    };
    assert!(validate_steering_target(&valid_core).is_ok());

    // Poisoned HC_BIN degrades cleanly to ObserveOnly with a warning.
    let poisoned_env = HerdrEnvValues {
        hc_terminal_id: Some("t9".to_owned()),
        hc_bin: Some("/bin/sh".to_owned()),
        ..Default::default()
    };
    let (target, warning) = resolve_herdr_steering_from_env(&poisoned_env);
    assert_eq!(target, SteeringTarget::ObserveOnly);
    assert!(warning.is_some());

    // Exact MAX_IPC_FRAME_BYTES JSON payload with trailing `\n` is accepted.
    let prefix = r#"{"jsonrpc":"2.0","id":1,"method":"ping","params":{"pad":""#;
    let suffix = r#""}}"#;
    let pad_len = MAX_IPC_FRAME_BYTES - prefix.len() - suffix.len();
    let exact_line = format!("{prefix}{}{suffix}\n", "a".repeat(pad_len));
    assert_eq!(exact_line.len(), MAX_IPC_FRAME_BYTES + 1);
    let McpDispatch::Respond(resp) = dispatch_jsonrpc_line(&exact_line, "0.1.0") else {
        panic!("exact MAX_IPC_FRAME_BYTES frame with newline should succeed");
    };
    assert_eq!(resp, json!({ "jsonrpc": "2.0", "id": 1, "result": {} }));
}

#[test]
fn steering_resolution_and_modes_are_honest() {
    let herdr_env = HerdrEnvValues {
        hc_terminal_id: Some("t9".to_owned()),
        hc_bin: Some("/usr/local/bin/hc".to_owned()),
        hc_terminal_socket: Some("/tmp/herdr.sock".to_owned()),
        ..Default::default()
    };
    let (target, warning) = resolve_herdr_steering_from_env(&herdr_env);
    assert!(warning.is_none());
    assert!(matches!(target, SteeringTarget::HerdrCore { .. }));
    #[cfg(unix)]
    assert_eq!(
        determine_steering_mode(&target, true),
        SteeringMode::Bidirectional
    );

    // Missing HC_BIN degrades cleanly with warning.
    let missing_bin = HerdrEnvValues {
        hc_terminal_id: Some("t9".to_owned()),
        ..Default::default()
    };
    let (target, warning) = resolve_herdr_steering_from_env(&missing_bin);
    assert_eq!(target, SteeringTarget::ObserveOnly);
    assert!(warning.is_some());
    assert_eq!(
        determine_steering_mode(&target, true),
        SteeringMode::ObserveOnly
    );
    assert_eq!(
        determine_steering_mode(&target, false),
        SteeringMode::McpBridge
    );

    // CLI flag injection in HC_TERMINAL_ID is rejected cleanly.
    let bad_terminal = HerdrEnvValues {
        hc_terminal_id: Some("--evil".to_owned()),
        hc_bin: Some("/usr/local/bin/hc".to_owned()),
        ..Default::default()
    };
    let (target, warning) = resolve_herdr_steering_from_env(&bad_terminal);
    assert_eq!(target, SteeringTarget::ObserveOnly);
    assert!(warning.is_some());

    // Tool result helper sets content + structuredContent + isError.
    let rendered = tool_result_response(
        Value::from(1),
        "Connected",
        Some(json!({ "status": "connected" })),
        false,
    );
    assert_eq!(rendered["result"]["content"][0]["text"], "Connected");
    assert_eq!(
        rendered["result"]["structuredContent"]["status"],
        "connected"
    );
    assert_eq!(rendered["result"]["isError"], false);
}
