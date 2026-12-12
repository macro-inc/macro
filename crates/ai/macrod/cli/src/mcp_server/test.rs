use std::sync::Arc;
use std::time::Duration;

use agent_session_core::model::AgentSessionId;
use macrod_core::domain::{
    HarnessKind, NativeSessionId, SocketPath, SteeringMode, SteeringTarget, TerminalAddress,
    WorkdirPath,
};
use macrod_core::mcp::{
    ConnectStatus, DaemonStatus, IpcConnectRequest, IpcErrorCode, IpcRequest, IpcResponse,
    IpcSessionLookup, MAX_IPC_FRAME_BYTES, McpTransport, PROMPT_MACRO_RC, TOOL_REMOTE_CONNECT,
    TOOL_REMOTE_DISCONNECT, TOOL_REMOTE_STATUS,
};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use uuid::Uuid;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::ipc::{
    DaemonIpcState, IpcClient, IpcServer, validate_daemon_steering_target, windows_pipe_name_for,
};
use super::ipc_endpoint_for_config;
use super::lifecycle::{
    McpSessionState, ProfileResolution, TargetProfile, claim_pairing_until_done,
    execute_tool_call_in_home, open_private_log, reap_detached_child, resolve_daemon_executable,
    resolve_target_profile,
};
use super::probe::{
    ProbeResult, read_bounded_regular_file, validate_existing_transcript_path,
    validate_existing_transcript_path_with_roots,
};
use super::stdio::serve_stdio;
use crate::adopted::{AdoptedSessionManager, FsAdoptedStore};
use crate::clients::agent_session::HarnessApi;
use crate::config::{Config, HarnessCredentials, MacroApi};
use crate::daemon::Daemon;
use crate::profiles::MacrodHome;

fn test_credentials() -> HarnessCredentials {
    HarnessCredentials {
        harness_id: harness_id::HarnessId::TEST_A,
        token: "mhns_test_token".to_owned(),
        pairing_id: None,
    }
}

fn test_socket_path(dir: &std::path::Path, name: &str) -> SocketPath {
    #[cfg(unix)]
    {
        SocketPath::try_new_unix(dir.join("run").join(format!("{name}.sock"))).unwrap()
    }
    #[cfg(windows)]
    {
        windows_pipe_name_for(Some("S-1-5-21-test"), dir, name).unwrap()
    }
}

fn fake_session_response(session_id: AgentSessionId, acp_session_id: &str, name: &str) -> Value {
    use agent_session_core::model::SandboxSize;
    use agent_session_inbound::axum_router::{
        AgentSessionResponse, CreateAgentSessionResponse, SessionStatusDto,
    };

    let now = chrono::Utc::now();
    serde_json::to_value(CreateAgentSessionResponse {
        session: AgentSessionResponse {
            id: session_id.as_uuid(),
            name: name.to_owned(),
            archived_by: None,
            archived_at: None,
            owner_id: "macro|owner@example.com".to_owned(),
            can_edit: true,
            thread_id: None,
            thread_parent: None,
            thread_channel_id: None,
            originating_message_id: None,
            bot_id: Uuid::new_v4(),
            model: "default".to_owned(),
            harness: "external".to_owned(),
            repo_url: None,
            pull_request_url: None,
            task_id: None,
            workspace: "/tmp".to_owned(),
            sandbox_size: SandboxSize::Small,
            instructions: None,
            acp_session_id: Some(acp_session_id.to_owned()),
            status: SessionStatusDto::NoMessages,
            origin: trigger_context::TriggerOrigin::Unknown,
            external: None,
            runtime_credential_stale: false,
            created_at: now,
            modified_at: now,
        },
    })
    .unwrap()
}

#[cfg(unix)]
#[tokio::test]
async fn unix_ipc_enforces_permissions_stale_cleanup_live_preservation_and_drop_cleanup() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let socket = test_socket_path(dir.path(), "perm");
    let run_dir = socket.as_path().parent().unwrap();
    std::fs::create_dir_all(run_dir).unwrap();

    // 1. Refuse to clobber a non-socket regular file.
    std::fs::write(socket.as_path(), b"not-a-socket").unwrap();
    let manager = AdoptedSessionManager::new(FsAdoptedStore(dir.path().join("adopted")), None);
    let api = HarnessApi::new(&MacroApi::default(), &test_credentials());
    let state = DaemonIpcState::new(
        "perm".to_owned(),
        Arc::clone(&manager),
        api.clone(),
        MacroApi::default(),
    );
    let err = IpcServer::bind(socket.clone(), Arc::clone(&state))
        .err()
        .expect("must refuse to remove non-socket file");
    assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
    std::fs::remove_file(socket.as_path()).unwrap();

    // 2. Clean up a genuinely stale socket (`ECONNREFUSED`) before binding.
    {
        let stale = std::os::unix::net::UnixListener::bind(socket.as_path()).unwrap();
        drop(stale);
    }
    assert!(socket.as_path().exists());

    let server = IpcServer::bind(socket.clone(), Arc::clone(&state)).expect("replaces stale sock");

    // Verify 0700 run directory and 0600 socket permissions.
    let dir_mode = std::fs::symlink_metadata(run_dir)
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    let sock_mode = std::fs::symlink_metadata(socket.as_path())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(dir_mode, 0o700);
    assert_eq!(sock_mode, 0o600);

    // 3. Live socket must NEVER be clobbered by a second bind.
    let live_err = IpcServer::bind(socket.clone(), Arc::clone(&state))
        .err()
        .expect("second bind on live socket must fail");
    assert_eq!(live_err.kind(), std::io::ErrorKind::AddrInUse);

    // 4. Same-UID client passes peer_cred check and receives Pong.
    let pong = IpcClient::call(&socket, &IpcRequest::Ping)
        .await
        .expect("ping succeeds");
    assert_eq!(
        pong,
        IpcResponse::Pong {
            gateway_connected: false,
            profile: "perm".to_owned(),
        }
    );

    // 5. Oversized raw frame (>256 KiB) is rejected cleanly without crashing server.
    {
        use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
        let mut stream = tokio::net::UnixStream::connect(socket.as_path())
            .await
            .unwrap();
        let huge = format!("{}\n", "a".repeat(MAX_IPC_FRAME_BYTES + 128));
        stream.write_all(huge.as_bytes()).await.unwrap();
        stream.flush().await.unwrap();
        let mut reader = BufReader::new(stream);
        let mut reply = String::new();
        reader.read_line(&mut reply).await.unwrap();
        let parsed: IpcResponse = serde_json::from_str(reply.trim()).unwrap();
        assert!(matches!(
            parsed,
            IpcResponse::Error {
                code: IpcErrorCode::InvalidRequest,
                ..
            }
        ));
    }

    // Server still responds cleanly after rejecting the oversized frame.
    assert!(matches!(
        IpcClient::call(&socket, &IpcRequest::Ping).await,
        Ok(IpcResponse::Pong { .. })
    ));

    // 6. Drop cleanly removes the bound socket file.
    drop(server);
    assert!(!socket.as_path().exists());
}

#[tokio::test]
async fn connect_is_idempotent_status_and_disconnect_work_and_offline_gateway_fails_fast() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("repo");
    std::fs::create_dir_all(&workspace).unwrap();
    let harness_root = dir.path().join("claude-projects");
    std::fs::create_dir_all(&harness_root).unwrap();
    let transcript = harness_root.join("sess-1.jsonl");
    std::fs::write(&transcript, "{\"type\":\"user\"}\n").unwrap();

    let api_server = MockServer::start().await;
    let session_id = AgentSessionId::new_from_uuid(Uuid::new_v4());
    Mock::given(method("POST"))
        .and(path("/agent-sessions"))
        .and(header("x-macro-harness-token", "mhns_test_token"))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(fake_session_response(
                session_id,
                "adopted:test",
                "Demo",
            )),
        )
        .expect(1)
        .mount(&api_server)
        .await;

    let macro_api = MacroApi {
        egress_url: None,
        api_url: api_server.uri(),
        storage_url: api_server.uri(),
        web_url: "https://example.test/app".to_owned(),
    };
    let manager = AdoptedSessionManager::new(FsAdoptedStore(dir.path().join("adopted")), None);
    let state = DaemonIpcState::new(
        "default".to_owned(),
        Arc::clone(&manager),
        HarnessApi::new(&macro_api, &test_credentials()),
        macro_api,
    );
    state.add_test_transcript_root(harness_root.clone());
    let socket = test_socket_path(dir.path(), "idemp");
    let _server = IpcServer::bind(socket.clone(), state).unwrap();

    let connect_req = IpcRequest::Connect(Box::new(IpcConnectRequest {
        harness: HarnessKind::ClaudeCode,
        native_session_id: Some(NativeSessionId::try_new("sess-1").unwrap()),
        transcript_path: Some(transcript.clone()),
        cwd: WorkdirPath::try_new(&workspace).unwrap(),
        repo_url: None,
        title: Some("Demo".to_owned()),
        summary: None,
        bot_id: None,
        steering: SteeringTarget::ObserveOnly,
        warnings: vec![],
    }));

    // 1. Offline gateway fails fast with retryable GatewayOffline error.
    let offline = IpcClient::call(&socket, &connect_req).await.unwrap();
    assert!(matches!(
        offline,
        IpcResponse::Error {
            code: IpcErrorCode::GatewayOffline,
            retryable: true,
            ..
        }
    ));

    // Attach fake outbound gateway channel.
    let (tx, _rx) = mpsc::unbounded_channel();
    let _attached = manager.attach_outbound(tx);

    // 2. First connect calls POST /agent-sessions once and returns `connected`.
    let first = IpcClient::call(&socket, &connect_req).await.unwrap();
    let IpcResponse::Connected(first_out) = first else {
        panic!("expected Connected, got {first:?}");
    };
    assert_eq!(first_out.session_id, session_id);
    assert_eq!(first_out.status, ConnectStatus::Connected);
    assert_eq!(first_out.mode, SteeringMode::ObserveOnly);
    assert_eq!(first_out.transport, McpTransport::LocalIpc);
    assert_eq!(
        first_out.url,
        format!("https://example.test/app/agent/{session_id}")
    );

    // 3. Second connect is idempotent: returns `already_connected` with the SAME
    //    session_id and URL, and does NOT call POST /agent-sessions again (expect(1)).
    let second = IpcClient::call(&socket, &connect_req).await.unwrap();
    let IpcResponse::Connected(second_out) = second else {
        panic!("expected Connected, got {second:?}");
    };
    assert_eq!(second_out.session_id, session_id);
    assert_eq!(second_out.url, first_out.url);
    assert_eq!(second_out.status, ConnectStatus::AlreadyConnected);

    // 4. Status reports connected with URL and mode.
    let lookup = IpcSessionLookup {
        harness: HarnessKind::ClaudeCode,
        native_session_id: Some(NativeSessionId::try_new("sess-1").unwrap()),
        terminal: None,
    };
    let status = IpcClient::call(&socket, &IpcRequest::Status(lookup.clone()))
        .await
        .unwrap();
    let IpcResponse::Status(status_out) = status else {
        panic!("expected Status, got {status:?}");
    };
    assert!(status_out.connected);
    assert_eq!(status_out.session_id, Some(session_id));
    assert_eq!(status_out.url.as_deref(), Some(first_out.url.as_str()));
    assert_eq!(status_out.mode, Some(SteeringMode::ObserveOnly));
    assert_eq!(status_out.daemon_status, DaemonStatus::Running);

    // 5. Disconnect detaches the adopted session cleanly.
    let disconnected = IpcClient::call(&socket, &IpcRequest::Disconnect(lookup.clone()))
        .await
        .unwrap();
    let IpcResponse::Disconnected(disc_out) = disconnected else {
        panic!("expected Disconnected, got {disconnected:?}");
    };
    assert!(disc_out.disconnected);
    assert_eq!(disc_out.session_id, Some(session_id));

    // 6. Status now reports disconnected.
    let after = IpcClient::call(&socket, &IpcRequest::Status(lookup))
        .await
        .unwrap();
    let IpcResponse::Status(after_out) = after else {
        panic!("expected Status, got {after:?}");
    };
    assert!(!after_out.connected);
    assert_eq!(after_out.session_id, None);
}

#[tokio::test]
async fn cwd_root_cannot_bypass_transcript_containment_and_arbitrary_steering_bin_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let outside_jsonl = dir.path().join("outside-secret.jsonl");
    std::fs::write(&outside_jsonl, "{\"secret\":true}\n").unwrap();

    // Production validator MUST reject files outside `$HOME` harness roots,
    // regardless of what `cwd` the caller passes.
    assert!(validate_existing_transcript_path(&outside_jsonl).is_err());

    let api_server = MockServer::start().await;
    let macro_api = MacroApi {
        egress_url: None,
        api_url: api_server.uri(),
        storage_url: api_server.uri(),
        web_url: "https://example.test/app".to_owned(),
    };
    let manager = AdoptedSessionManager::new(FsAdoptedStore(dir.path().join("adopted")), None);
    let (tx, _rx) = mpsc::unbounded_channel();
    let _attached = manager.attach_outbound(tx);
    let state = DaemonIpcState::new(
        "default".to_owned(),
        Arc::clone(&manager),
        HarnessApi::new(&macro_api, &test_credentials()),
        macro_api,
    );

    // Caller supplies `cwd: "/"` + arbitrary `.jsonl` outside `$HOME` harness dirs -> REJECTED!
    let bypass_attempt = IpcRequest::Connect(Box::new(IpcConnectRequest {
        harness: HarnessKind::ClaudeCode,
        native_session_id: Some(NativeSessionId::try_new("bypass-1").unwrap()),
        transcript_path: Some(outside_jsonl.clone()),
        cwd: WorkdirPath::try_new("/").unwrap(),
        repo_url: None,
        title: None,
        summary: None,
        bot_id: None,
        steering: SteeringTarget::ObserveOnly,
        warnings: vec![],
    }));
    let resp = state.handle(bypass_attempt).await;
    assert!(matches!(
        resp,
        IpcResponse::Error {
            code: IpcErrorCode::InvalidRequest,
            ..
        }
    ));

    // Symlink inside an allowed harness root pointing outside MUST be rejected.
    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let harness_root = dir.path().join("allowed-claude");
        std::fs::create_dir_all(&harness_root).unwrap();
        let symlink_escape = harness_root.join("escape.jsonl");
        symlink(&outside_jsonl, &symlink_escape).unwrap();
        let canon_roots = vec![std::fs::canonicalize(&harness_root).unwrap()];
        assert!(
            validate_existing_transcript_path_with_roots(&symlink_escape, &canon_roots).is_err()
        );

        // Symlink named `hc` pointing to `/bin/sh` MUST be rejected by daemon steering check!
        let fake_hc_link = dir.path().join("hc");
        symlink("/bin/sh", &fake_hc_link).unwrap();
        let bad_target = SteeringTarget::HerdrCore {
            bin: fake_hc_link,
            terminal_id: TerminalAddress::try_new("t1").unwrap(),
            socket: None,
        };
        assert!(validate_daemon_steering_target(&bad_target).is_err());

        // Real executable regular file named `hc` is accepted and canonicalized.
        let bin_dir = dir.path().join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        let real_hc = bin_dir.join("hc");
        std::fs::write(&real_hc, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&real_hc, std::fs::Permissions::from_mode(0o755)).unwrap();
        let good_target = SteeringTarget::HerdrCore {
            bin: real_hc,
            terminal_id: TerminalAddress::try_new("t1").unwrap(),
            socket: None,
        };
        assert!(validate_daemon_steering_target(&good_target).is_ok());
    }
}

#[tokio::test]
async fn cancelled_connect_cleans_up_orphan_adopted_record() {
    let dir = tempfile::tempdir().unwrap();
    let api_server = MockServer::start().await;
    // Stall POST /agent-sessions long enough to force mid-flight cancellation.
    Mock::given(method("POST"))
        .and(path("/agent-sessions"))
        .respond_with(ResponseTemplate::new(201).set_delay(Duration::from_secs(5)))
        .mount(&api_server)
        .await;

    let macro_api = MacroApi {
        egress_url: None,
        api_url: api_server.uri(),
        storage_url: api_server.uri(),
        web_url: "https://example.test/app".to_owned(),
    };
    let manager = AdoptedSessionManager::new(FsAdoptedStore(dir.path().join("adopted")), None);
    let (tx, _rx) = mpsc::unbounded_channel();
    let _attached = manager.attach_outbound(tx);
    let state = DaemonIpcState::new(
        "default".to_owned(),
        Arc::clone(&manager),
        HarnessApi::new(&macro_api, &test_credentials()),
        macro_api,
    );

    let native_id = NativeSessionId::try_new("cancel-test-1").unwrap();
    let req = IpcRequest::Connect(Box::new(IpcConnectRequest {
        harness: HarnessKind::Cursor,
        native_session_id: Some(native_id.clone()),
        transcript_path: None,
        cwd: WorkdirPath::try_new(dir.path()).unwrap(),
        repo_url: None,
        title: Some("Will cancel".to_owned()),
        summary: None,
        bot_id: None,
        steering: SteeringTarget::ObserveOnly,
        warnings: vec![],
    }));

    let timed_out = tokio::time::timeout(Duration::from_millis(80), state.handle(req)).await;
    assert!(
        timed_out.is_err(),
        "expected request future to be cancelled"
    );

    // RAII PendingAdoptCleanupGuard MUST have detached the orphan record!
    assert!(
        manager
            .find_by_native(HarnessKind::Cursor, &native_id)
            .is_none(),
        "cancelled connect must not leak an orphan adopted record"
    );
}

#[tokio::test]
async fn standalone_ide_harness_connect_status_and_disconnect_are_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let home = MacrodHome::at(dir.path());
    let api_server = MockServer::start().await;
    let session_id = AgentSessionId::new_from_uuid(Uuid::new_v4());
    Mock::given(method("POST"))
        .and(path("/agent-sessions"))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(fake_session_response(
                session_id,
                "adopted:ide",
                "IDE",
            )),
        )
        .expect(1)
        .mount(&api_server)
        .await;

    let macro_api = MacroApi {
        egress_url: None,
        api_url: api_server.uri(),
        storage_url: api_server.uri(),
        web_url: "https://example.test/app".to_owned(),
    };
    let manager = AdoptedSessionManager::new(FsAdoptedStore(dir.path().join("adopted")), None);
    let (tx, _rx) = mpsc::unbounded_channel();
    let _attached = manager.attach_outbound(tx);
    let state = DaemonIpcState::new(
        "default".to_owned(),
        Arc::clone(&manager),
        HarnessApi::new(&macro_api, &test_credentials()),
        macro_api,
    );
    let socket = super::ipc_endpoint_for_socket_segment(home.directory(), "default").unwrap();
    let _server = IpcServer::bind(socket, state).unwrap();

    // Standalone Cursor probe: NO native_session_id, NO transcript, NO terminal.
    let probe = ProbeResult {
        harness: HarnessKind::Cursor,
        native_session_id: None,
        transcript_path: None,
        cwd: WorkdirPath::try_new(dir.path()).unwrap(),
        repo_url: None,
        steering: SteeringTarget::ObserveOnly,
        warnings: vec![],
    };
    let session_state = Arc::new(McpSessionState::new());

    let script = format!(
        "{}\n{}\n{}\n{}\n{}\n",
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":TOOL_REMOTE_CONNECT,"arguments":{"title":"IDE","summary":"Working on parser"}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":TOOL_REMOTE_CONNECT,"arguments":{"title":"IDE"}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":TOOL_REMOTE_STATUS,"arguments":{}}}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":TOOL_REMOTE_DISCONNECT,"arguments":{}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":TOOL_REMOTE_STATUS,"arguments":{}}}),
    );
    let mut reader = tokio::io::BufReader::new(script.as_bytes());
    let mut output = Vec::new();
    serve_stdio(&mut reader, &mut output, "0.1.0", |call| {
        let home = home.clone();
        let probe = probe.clone();
        let session_state = Arc::clone(&session_state);
        async move { execute_tool_call_in_home(&home, call, None, Some(probe), &session_state).await }
    })
    .await
    .unwrap();

    let lines: Vec<Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 5);
    assert_eq!(
        lines[0]["result"]["structuredContent"]["status"],
        "connected"
    );
    assert_eq!(
        lines[0]["result"]["structuredContent"]["mode"],
        "mcp_bridge"
    );
    assert_eq!(
        lines[1]["result"]["structuredContent"]["status"],
        "already_connected"
    );
    assert_eq!(
        lines[1]["result"]["structuredContent"]["session_id"],
        lines[0]["result"]["structuredContent"]["session_id"]
    );
    assert_eq!(lines[2]["result"]["structuredContent"]["connected"], true);
    assert_eq!(
        lines[3]["result"]["structuredContent"]["disconnected"],
        true
    );
    assert_eq!(lines[4]["result"]["structuredContent"]["connected"], false);
}

#[tokio::test]
async fn end_to_end_daemon_adopt_replays_transcript_history_over_gateway() {
    use futures::{SinkExt as _, StreamExt as _};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpListener;
    use tokio_tungstenite::tungstenite::Message;
    use {
        agent_runtime_protocol_core::schema::v0::AcpMessage,
        agent_runtime_protocol_core::schema::v0::ToRuntimeMessage,
        agent_runtime_protocol_core::schema::v0::ToServerMessage,
    };

    let dir = tempfile::tempdir().unwrap();
    let home_dir = dir.path().join("macrod");
    std::fs::create_dir_all(&home_dir).unwrap();
    let workspace = dir.path().join("work");
    std::fs::create_dir_all(&workspace).unwrap();
    let claude_root = dir.path().join("claude-projects");
    std::fs::create_dir_all(&claude_root).unwrap();

    // Real Claude Code JSONL transcript fixture with one completed turn.
    let native_id = format!("claude-e2e-{}", Uuid::new_v4().simple());
    let transcript = claude_root.join(format!("{native_id}.jsonl"));
    let fixture = format!(
        "{{\"type\":\"user\",\"uuid\":\"u1\",\"sessionId\":\"{native_id}\",\"message\":{{\"role\":\"user\",\"content\":\"Hello from local session\"}}}}\n\
         {{\"type\":\"assistant\",\"uuid\":\"a1\",\"sessionId\":\"{native_id}\",\"message\":{{\"role\":\"assistant\",\"stop_reason\":\"end_turn\",\"content\":[{{\"type\":\"text\",\"text\":\"Hi back from local agent\"}}]}}}}\n"
    );
    std::fs::write(&transcript, fixture).unwrap();

    let gateway_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gateway_addr = gateway_listener.local_addr().unwrap();
    let storage_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let storage_addr = storage_listener.local_addr().unwrap();

    // Fake storage returning no bound agents (keeps SSE stream quiet).
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = storage_listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let _ = socket.read(&mut buf).await;
                let _ = socket
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]",
                    )
                    .await;
            });
        }
    });

    // Fake gateway + HTTP /agent-sessions server on one port:
    //  - `/runtime/ws` upgrades to WebSocket and forwards `session/load`
    //  - `POST /agent-sessions` triggers `session/load` over WS and verifies history replay!
    let macro_session_id = AgentSessionId::new_from_uuid(Uuid::new_v4());
    let (load_tx, mut load_rx) =
        mpsc::unbounded_channel::<(String, tokio::sync::oneshot::Sender<Vec<Value>>)>();
    let (ws_ready_tx, ws_ready_rx) = tokio::sync::oneshot::channel::<()>();

    let gateway_workspace = workspace.clone();
    tokio::spawn(async move {
        let mut ws_ready_tx = Some(ws_ready_tx);
        let (ws_stream, _) = gateway_listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(ws_stream).await.unwrap();
        if let Some(tx) = ws_ready_tx.take() {
            let _ = tx.send(());
        }

        // Handle POST /agent-sessions in a separate task on the same listener.
        let load_tx_http = load_tx.clone();
        let http_task = tokio::spawn(async move {
            let (mut stream, _) = gateway_listener.accept().await.unwrap();
            let mut req_buf = vec![0u8; 8192];
            let read = stream.read(&mut req_buf).await.unwrap();
            let req_text = String::from_utf8_lossy(&req_buf[..read]);
            assert!(req_text.starts_with("POST /agent-sessions "));
            let body_start = req_text.find("\r\n\r\n").unwrap() + 4;
            let body: Value = serde_json::from_str(&req_text[body_start..]).unwrap();
            let acp_id = body["acpSessionId"].as_str().unwrap().to_owned();
            assert!(acp_id.starts_with("adopted:"));
            assert_eq!(body["name"], "E2E adopt test");
            assert!(body.get("botId").is_none() || body["botId"].is_null());

            let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
            load_tx_http.send((acp_id.clone(), reply_tx)).unwrap();
            let replayed = reply_rx.await.unwrap();
            assert!(
                !replayed.is_empty(),
                "expected replayed session/update history frames during session/load"
            );

            let resp_body =
                fake_session_response(macro_session_id, &acp_id, "E2E adopt test").to_string();
            let resp = format!(
                "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp_body.len(),
                resp_body
            );
            stream.write_all(resp.as_bytes()).await.unwrap();
        });

        // Drive WS: wait for `load_rx`, send `session/load`, collect `session/update`s until response.
        if let Some((acp_id, reply_tx)) = load_rx.recv().await {
            let load_msg = ToRuntimeMessage::Acp(AcpMessage(
                serde_json::from_value(json!({
                    "jsonrpc": "2.0",
                    "id": 99,
                    "method": "session/load",
                    "params": {
                        "sessionId": acp_id,
                        "cwd": gateway_workspace.to_string_lossy(),
                        "mcpServers": []
                    }
                }))
                .unwrap(),
            ));
            ws.send(Message::Text(
                serde_json::to_string(&load_msg).unwrap().into(),
            ))
            .await
            .unwrap();

            let mut updates = Vec::new();
            while let Some(Ok(frame)) = ws.next().await {
                let Message::Text(text) = frame else { continue };
                let msg: ToServerMessage = serde_json::from_str(&text).unwrap();
                if let ToServerMessage::Acp(AcpMessage(raw)) = msg {
                    let val = serde_json::to_value(raw).unwrap();
                    if val.get("method").and_then(Value::as_str) == Some("session/update") {
                        updates.push(val);
                    } else if val.get("id") == Some(&json!(99)) {
                        let _ = reply_tx.send(updates);
                        break;
                    }
                }
            }
        }
        let _ = http_task.await;
    });

    // Write config in isolated temp home (MCP-only mode: no [harness]!).
    let config_path = home_dir.join("macrod.toml");
    let config_toml = format!(
        "[macro]\napi_url = \"http://{gateway_addr}\"\nstorage_url = \"http://{storage_addr}\"\nweb_url = \"https://example.test/app\"\n\n[workspace]\npath = {:?}\n\n[credentials]\nharness_id = \"{}\"\ntoken = \"mhns_test_token\"\n",
        workspace,
        harness_id::HarnessId::TEST_A
    );
    std::fs::write(&config_path, config_toml).unwrap();
    let config = Config::load(&config_path).unwrap();

    let daemon = Daemon::start(config, test_credentials(), &config_path, None)
        .await
        .expect("daemon starts with local MCP IPC");
    daemon.add_test_mcp_transcript_root(claude_root);
    let bound_socket = daemon
        .mcp_ipc_socket()
        .expect("daemon bound MCP IPC socket")
        .clone();

    tokio::time::timeout(Duration::from_secs(3), ws_ready_rx)
        .await
        .expect("gateway WS connected")
        .unwrap();

    // Wait for `AdoptedSessionManager` outbound channel to attach.
    tokio::time::timeout(Duration::from_secs(3), async {
        while !daemon.adopted_sessions().is_connected_to_gateway() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("outbound attachment ready");

    // Drive the full MCP stdio protocol (`initialize` -> `tools/list` -> `tools/call`).
    let home = MacrodHome::at(&home_dir);
    let session_state = Arc::new(McpSessionState::new());
    let probe = ProbeResult {
        harness: HarnessKind::ClaudeCode,
        native_session_id: Some(NativeSessionId::try_new(&native_id).unwrap()),
        transcript_path: Some(transcript.clone()),
        cwd: WorkdirPath::try_new(&workspace).unwrap(),
        repo_url: None,
        steering: SteeringTarget::ObserveOnly,
        warnings: vec![],
    };

    let input_script = format!(
        "{}\n{}\n{}\n{}\n",
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        json!({
            "jsonrpc":"2.0",
            "id":3,
            "method":"tools/call",
            "params":{
                "name": TOOL_REMOTE_CONNECT,
                "arguments": { "title": "E2E adopt test" }
            }
        }),
    );
    let mut reader = tokio::io::BufReader::new(input_script.as_bytes());
    let mut output = Vec::new();
    serve_stdio(&mut reader, &mut output, "0.1.0-test", |call| {
        let home = home.clone();
        let probe = probe.clone();
        let session_state = Arc::clone(&session_state);
        async move { execute_tool_call_in_home(&home, call, None, Some(probe), &session_state).await }
    })
    .await
    .unwrap();

    let lines: Vec<Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(
        lines.len(),
        3,
        "notifications/initialized emits no response"
    );
    assert_eq!(lines[0]["id"], 1);
    assert_eq!(lines[1]["id"], 2);
    assert_eq!(lines[2]["id"], 3);
    assert_eq!(lines[2]["result"]["isError"], false);

    let structured = &lines[2]["result"]["structuredContent"];
    assert_eq!(
        structured["url"],
        format!("https://example.test/app/agent/{macro_session_id}")
    );
    assert_eq!(structured["status"], "connected");
    assert_eq!(structured["mode"], "observe_only");
    assert_eq!(structured["harness"], "claude_code");

    daemon.stop().await;
    #[cfg(unix)]
    assert!(
        !bound_socket.as_path().exists(),
        "stopping daemon removes IPC socket"
    );
    #[cfg(not(unix))]
    let _ = bound_socket;
}

#[tokio::test]
async fn unpaired_connect_mints_pairing_code_claims_credentials_and_honors_auto_start_opt_out() {
    let dir = tempfile::tempdir().unwrap();
    let home = MacrodHome::at(dir.path());
    let storage = MockServer::start().await;
    let pairing_uuid = Uuid::new_v4();
    let pairing_id: pairing_id::PairingId = serde_json::from_value(json!(pairing_uuid)).unwrap();

    Mock::given(method("POST"))
        .and(path("/harness-pairings"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "pairing_id": pairing_uuid.to_string(),
            "code": "ABCD-1234",
            "device_secret": "super-secret-device-key",
            "expires_at": "2099-12-31T00:00:00Z",
            "poll_interval_seconds": 1
        })))
        .expect(1)
        .mount(&storage)
        .await;

    // Poll 1: 202 Pending. Poll 2: 200 Claimed with minted harness credentials.
    let claim_path = format!("/harness-pairings/{pairing_uuid}/claim");
    Mock::given(method("POST"))
        .and(path(claim_path.as_str()))
        .respond_with(ResponseTemplate::new(202))
        .up_to_n_times(1)
        .mount(&storage)
        .await;
    Mock::given(method("POST"))
        .and(path(claim_path.as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "harness": {
                "id": harness_id::HarnessId::TEST_A.to_string(),
                "name": "test-machine",
                "kind": "macrod",
                "owner": { "type": "user", "user_id": "macro|owner@example.com" },
                "shared_team_ids": [],
                "allow_permission_bypass": false,
                "created_by": "macro|owner@example.com",
                "created_at": "2026-12-01T00:00:00Z",
                "updated_at": "2026-12-01T00:00:00Z",
                "connected": false,
                "last_connected_at": null
            },
            "token": "mhns_claimed_secret_token"
        })))
        .mount(&storage)
        .await;

    // 1. Unpaired config pointing at fake storage -> mints pairing code, never leaks device_secret.
    let config_path = home.default_config();
    std::fs::write(
        &config_path,
        format!(
            "[macro]\nstorage_url = \"{}\"\nweb_url = \"https://example.test/app\"\n\n[workspace]\npath = {:?}\n\n[mcp]\nauto_start = false\n",
            storage.uri(),
            dir.path()
        ),
    )
    .unwrap();

    let probe = ProbeResult {
        harness: HarnessKind::Generic,
        native_session_id: None,
        transcript_path: None,
        cwd: WorkdirPath::try_new(dir.path()).unwrap(),
        repo_url: None,
        steering: SteeringTarget::ObserveOnly,
        warnings: vec![],
    };
    let session_state = Arc::new(McpSessionState::new());

    let unpaired_req = format!(
        "{}\n{}\n",
        json!({"jsonrpc":"2.0","id":1,"method":"initialize"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":TOOL_REMOTE_CONNECT,"arguments":{}}})
    );
    let mut reader = tokio::io::BufReader::new(unpaired_req.as_bytes());
    let mut output = Vec::new();
    serve_stdio(&mut reader, &mut output, "0.1.0", |call| {
        let home = home.clone();
        let probe = probe.clone();
        let session_state = Arc::clone(&session_state);
        async move { execute_tool_call_in_home(&home, call, None, Some(probe), &session_state).await }
    })
    .await
    .unwrap();

    let raw_output = String::from_utf8(output).unwrap();
    assert!(
        !raw_output.contains("super-secret-device-key"),
        "device_secret must NEVER appear in MCP output"
    );
    let lines: Vec<Value> = raw_output
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines[0]["result"]["serverInfo"]["name"], "macrod");
    let pairing_text = lines[1]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(pairing_text.contains("https://example.test/app/settings/runtimes?pair=ABCD-1234"));
    assert_eq!(
        lines[1]["result"]["structuredContent"]["daemon_status"],
        "unpaired"
    );
    assert_eq!(
        lines[1]["result"]["structuredContent"]["pairing_code"],
        "ABCD-1234"
    );

    // 2. Verify `claim_pairing_until_done` polls Pending -> Claimed and saves 0600 credentials
    //    even onto a brand-new missing config file!
    let fresh_home = MacrodHome::at(&dir.path().join("fresh"));
    let fresh_target = TargetProfile {
        name: "default".to_owned(),
        profile: None,
        config_path: fresh_home.default_config(),
        socket: test_socket_path(fresh_home.directory(), "default"),
    };
    let fresh_api = MacroApi {
        storage_url: storage.uri(),
        web_url: "https://example.test/app".to_owned(),
        ..Default::default()
    };
    let claimed = claim_pairing_until_done(
        &fresh_home,
        &fresh_target,
        &fresh_api,
        pairing_id,
        "super-secret-device-key".to_owned(),
        chrono::Utc::now() + chrono::Duration::minutes(5),
        Duration::from_millis(20),
        false,
    )
    .await;
    assert!(claimed, "pairing claimer must succeed when server approves");
    let saved = Config::load(&fresh_target.config_path).expect("saved config parses");
    let creds = saved.credentials.expect("credentials persisted");
    assert_eq!(creds.harness_id, harness_id::HarnessId::TEST_A);
    assert_eq!(creds.token, "mhns_claimed_secret_token");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::symlink_metadata(&fresh_target.config_path)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    // Drop background poller before testing stopped auto_start = false on `config_path`.
    drop(session_state);

    // 3. Paired config with `[mcp] auto_start = false` and stopped daemon -> clear instructions, no spawn.
    std::fs::write(
        &config_path,
        format!(
            "[workspace]\npath = {:?}\n\n[mcp]\nauto_start = false\n\n[credentials]\nharness_id = \"{}\"\ntoken = \"mhns_valid\"\n",
            dir.path(),
            harness_id::HarnessId::TEST_A
        ),
    )
    .unwrap();

    let session_state2 = Arc::new(McpSessionState::new());
    let stopped_req = format!(
        "{}\n",
        json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":TOOL_REMOTE_CONNECT,"arguments":{}}})
    );
    let mut reader = tokio::io::BufReader::new(stopped_req.as_bytes());
    let mut output = Vec::new();
    serve_stdio(&mut reader, &mut output, "0.1.0", |call| {
        let home = home.clone();
        let probe = probe.clone();
        let session_state = Arc::clone(&session_state2);
        async move { execute_tool_call_in_home(&home, call, None, Some(probe), &session_state).await }
    })
    .await
    .unwrap();

    let resp: Value = serde_json::from_str(String::from_utf8(output).unwrap().trim()).unwrap();
    assert_eq!(resp["result"]["isError"], true);
    assert_eq!(
        resp["result"]["structuredContent"]["daemon_status"],
        "stopped"
    );
    assert!(
        resp["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("auto-start is disabled")
    );
}

#[test]
fn multi_profile_resolution_pipe_scoping_launcher_log_hygiene_and_bounded_reads_work() {
    let dir = tempfile::tempdir().unwrap();
    let home = MacrodHome::at(dir.path());
    std::fs::create_dir_all(dir.path().join("profiles")).unwrap();

    let paired_toml = format!(
        "[workspace]\npath = {:?}\n\n[credentials]\nharness_id = \"{}\"\ntoken = \"mhns_valid\"\n",
        dir.path(),
        harness_id::HarnessId::TEST_A
    );
    std::fs::write(dir.path().join("profiles").join("work.toml"), &paired_toml).unwrap();
    std::fs::write(dir.path().join("profiles").join("play.toml"), &paired_toml).unwrap();

    // Two paired profiles (neither running) -> ambiguous list.
    assert!(matches!(
        resolve_target_profile(&home, None, None),
        ProfileResolution::Ambiguous { profiles } if profiles == vec!["play", "work"]
    ));

    // Explicit profile selects cleanly.
    let selected = resolve_target_profile(&home, Some("work"), None);
    assert!(matches!(selected, ProfileResolution::Selected(t) if t.name == "work"));

    // Locking one profile makes it the sole running profile.
    let _lock = crate::config::lock(&dir.path().join("profiles").join("play.toml")).unwrap();
    let running = resolve_target_profile(&home, None, None);
    assert!(matches!(running, ProfileResolution::Selected(t) if t.name == "play"));

    // Named profile literally called `default` does NOT collide with root `macrod.toml`.
    let (_, root_sock) = ipc_endpoint_for_config(&dir.path().join("macrod.toml")).unwrap();
    let (_, named_default_sock) =
        ipc_endpoint_for_config(&dir.path().join("profiles").join("default.toml")).unwrap();
    assert_ne!(root_sock, named_default_sock);

    // Windows Named Pipe names scope by `macrod_dir` AND normalize `\\?\` / `\\?\UNC\` prefixes.
    let pipe_a =
        windows_pipe_name_for(Some("S-1-5-21-100"), &dir.path().join("home-a"), "default").unwrap();
    let pipe_b =
        windows_pipe_name_for(Some("S-1-5-21-100"), &dir.path().join("home-b"), "default").unwrap();
    assert_ne!(pipe_a, pipe_b);

    let plain_win = windows_pipe_name_for(
        Some("S-1-5-21-100"),
        std::path::Path::new(r"C:\Users\demo\.macrod"),
        "default",
    )
    .unwrap();
    let verbatim_win = windows_pipe_name_for(
        Some("S-1-5-21-100"),
        std::path::Path::new(r"\\?\C:\Users\demo\.macrod"),
        "default",
    )
    .unwrap();
    let forward_slash_win = windows_pipe_name_for(
        Some("S-1-5-21-100"),
        std::path::Path::new("C:/Users/demo/.macrod/"),
        "default",
    )
    .unwrap();
    assert_eq!(plain_win, verbatim_win);
    assert_eq!(plain_win, forward_slash_win);

    let unc_plain = windows_pipe_name_for(
        Some("S-1-5-21-100"),
        std::path::Path::new(r"\\server\share\.macrod"),
        "default",
    )
    .unwrap();
    let unc_verbatim = windows_pipe_name_for(
        Some("S-1-5-21-100"),
        std::path::Path::new(r"\\?\UNC\server\share\.macrod"),
        "default",
    )
    .unwrap();
    assert_eq!(unc_plain, unc_verbatim);

    // Windows versioned `versions/<tag>/macrod-core.exe` resolves back to stable `macrod.exe`.
    let install_root = dir.path().join("win-install");
    let core_dir = install_root.join("versions").join("v1.2.3");
    std::fs::create_dir_all(&core_dir).unwrap();
    let launcher = install_root.join("macrod.exe");
    let core_exe = core_dir.join("macrod-core.exe");
    std::fs::write(&launcher, b"launcher").unwrap();
    std::fs::write(&core_exe, b"core").unwrap();
    assert_eq!(resolve_daemon_executable(&core_exe), launcher);

    // Bounded regular file reader rejects oversized files and symlinks.
    let small_json = dir.path().join("small.json");
    std::fs::write(&small_json, r#"{"sessionId":"abc"}"#).unwrap();
    assert!(read_bounded_regular_file(&small_json, MAX_IPC_FRAME_BYTES).is_some());

    let huge_json = dir.path().join("huge.json");
    std::fs::write(&huge_json, "x".repeat(MAX_IPC_FRAME_BYTES + 16)).unwrap();
    assert!(read_bounded_regular_file(&huge_json, MAX_IPC_FRAME_BYTES).is_none());

    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let link_json = dir.path().join("link.json");
        symlink(&small_json, &link_json).unwrap();
        assert!(read_bounded_regular_file(&link_json, MAX_IPC_FRAME_BYTES).is_none());

        // `open_private_log` tightens loose permissions and rejects symlinks.
        let log_dir = dir.path().join("loose-logs");
        std::fs::create_dir_all(&log_dir).unwrap();
        std::fs::set_permissions(&log_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        let log_file = log_dir.join("macrod.log");
        std::fs::write(&log_file, "old\n").unwrap();
        std::fs::set_permissions(&log_file, std::fs::Permissions::from_mode(0o644)).unwrap();

        let opened = open_private_log(&log_file).expect("opens and tightens log");
        drop(opened);
        assert_eq!(
            std::fs::symlink_metadata(&log_dir)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert_eq!(
            std::fs::symlink_metadata(&log_file)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );

        let log_symlink = log_dir.join("evil.log");
        symlink(&log_file, &log_symlink).unwrap();
        assert!(open_private_log(&log_symlink).is_err());
    }

    // Transcript safety check with injected harness root: accepts `.jsonl` inside root, rejects outside/non-jsonl.
    let harness_root = dir.path().join("claude-projects");
    std::fs::create_dir_all(&harness_root).unwrap();
    let canon_roots = vec![std::fs::canonicalize(&harness_root).unwrap()];
    let good = harness_root.join("chat.jsonl");
    std::fs::write(&good, "{}\n").unwrap();
    assert!(validate_existing_transcript_path_with_roots(&good, &canon_roots).is_ok());

    let outside = dir.path().join("secret.jsonl");
    std::fs::write(&outside, "{}\n").unwrap();
    assert!(validate_existing_transcript_path_with_roots(&outside, &canon_roots).is_err());

    let non_jsonl = harness_root.join("secret.env");
    std::fs::write(&non_jsonl, "TOKEN=1\n").unwrap();
    assert!(validate_existing_transcript_path_with_roots(&non_jsonl, &canon_roots).is_err());
}

#[tokio::test]
async fn stdio_serves_prompts_and_recovers_after_oversized_frame() {
    let oversized = "x".repeat(MAX_IPC_FRAME_BYTES + 64);
    let script = format!(
        "{oversized}\n{}\n{}\n",
        json!({"jsonrpc":"2.0","id":1,"method":"prompts/get","params":{"name":PROMPT_MACRO_RC}}),
        json!({"jsonrpc":"2.0","id":2,"method":"ping"})
    );
    let mut reader = tokio::io::BufReader::new(script.as_bytes());
    let mut output = Vec::new();
    serve_stdio(&mut reader, &mut output, "0.1.0", |_| async {
        panic!("no tool calls expected")
    })
    .await
    .unwrap();

    let lines: Vec<Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["error"]["code"], -32600);
    assert!(
        lines[1]["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains(TOOL_REMOTE_CONNECT)
    );
    assert_eq!(lines[2], json!({"jsonrpc":"2.0","id":2,"result":{}}));
}

#[cfg(unix)]
#[test]
fn reaping_detached_child_does_not_block_tokio_runtime_shutdown() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    let child = std::process::Command::new("sleep")
        .arg("30")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn long-lived child");
    let child_pid = child.id();

    rt.block_on(async move {
        reap_detached_child(child);
    });

    // Dropping the Tokio runtime must return immediately (not hang for 30s).
    let started = std::time::Instant::now();
    drop(rt);
    let elapsed = started.elapsed();

    // Clean up the test sleep process immediately.
    let _ = rustix::process::kill_process(
        rustix::process::Pid::from_raw(i32::try_from(child_pid).unwrap()).unwrap(),
        rustix::process::Signal::KILL,
    );

    assert!(
        elapsed < Duration::from_secs(2),
        "dropping tokio runtime blocked for {elapsed:?} waiting on detached child"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn linux_proc_stat_parser_handles_spaces_and_parens_in_comm() {
    let sample = "4321 (claude (main) v2) S 1234 4321 4321 0 -1 4194304 100 0 0 0";
    let (comm, ppid) = super::probe::parse_linux_proc_stat(sample).expect("parsed stat");
    assert_eq!(comm, "claude (main) v2");
    assert_eq!(ppid, 1234);
}
