//! Unix Herdr bidirectional steering, permission forwarding, dialog
//! cancellation, wedged-target timeout, and tailer-lock reload tests for
//! [`AdoptedSessionManager`].

use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::time::Instant;

use agent_client_protocol::schema::v1::{
    ContentBlock, LoadSessionRequest, PromptRequest, RequestId, SessionId, StopReason, TextContent,
};
use macrod_core::adopted::AdoptRegistration;
use macrod_core::domain::{
    AdoptedRequestId, DialogGeneration, HarnessKind, NativeSessionId, SocketPath, SteeringTarget,
    TerminalAddress,
};

use super::*;

#[tokio::test]
async fn herdr_core_steering_passes_socket_sends_prompt_and_forwards_permission() {
    let root = tempfile::tempdir().unwrap();
    let transcript = root.path().join("claude.jsonl");
    std::fs::write(&transcript, "").unwrap();
    let state_file = root.path().join("state");
    let keys_file = root.path().join("keys");
    let sock_log = root.path().join("sock.log");
    let send_log = root.path().join("send.log");
    let screen_file = root.path().join("screen");
    std::fs::write(&state_file, "idle").unwrap();
    std::fs::write(&keys_file, "").unwrap();
    std::fs::write(
        &screen_file,
        " Bash command\n   ls -la\n\n Do you want to proceed?\n ❯ 1. Yes\n   2. No\n",
    )
    .unwrap();

    let fake_hc = root.path().join("hc");
    std::fs::write(
        &fake_hc,
        format!(
            r#"#!/bin/sh
printf '%s\n' "$HC_TERMINAL_SOCKET" >> {sock_log}
case "$1" in
  get)
    st=$(cat {state_file})
    printf '{{"address":"t7","state":"live","cwd":"%s","status":{{"state":"%s"}},"status_ms":10}}\n' {cwd} "$st"
    ;;
  send)
    printf '%s\n' "$3" >> {send_log}
    printf 'blocked' > {state_file}
    ;;
  read)
    cat {screen_file}
    ;;
  keys)
    printf '%s\n' "$3" >> {keys_file}
    printf 'idle' > {state_file}
    printf '%s\n' '{{"type":"assistant","uuid":"u99","message":{{"stop_reason":"end_turn","content":[{{"type":"text","text":"Approved and done."}}]}}}}' >> {transcript}
    ;;
  *) exit 2 ;;
esac
"#,
            sock_log = shell_words::quote(&sock_log.to_string_lossy()),
            state_file = shell_words::quote(&state_file.to_string_lossy()),
            cwd = shell_words::quote(&root.path().to_string_lossy()),
            send_log = shell_words::quote(&send_log.to_string_lossy()),
            screen_file = shell_words::quote(&screen_file.to_string_lossy()),
            keys_file = shell_words::quote(&keys_file.to_string_lossy()),
            transcript = shell_words::quote(&transcript.to_string_lossy()),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake_hc, std::fs::Permissions::from_mode(0o700)).unwrap();

    let custom_socket = SocketPath::try_new_unix(root.path().join("herdr-custom.sock")).unwrap();
    let terminal = TerminalAddress::try_new("t7").unwrap();
    let (manager, mut out, _guard) = setup_manager(root.path());
    let reg = manager
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::ClaudeCode,
            native_session_id: Some(NativeSessionId::try_new("herdr-sess-1").unwrap()),
            transcript_path: Some(transcript.clone()),
            cwd: root.path().to_owned(),
            title: None,
            steering: SteeringTarget::HerdrCore {
                bin: fake_hc,
                terminal_id: terminal.clone(),
                socket: Some(custom_socket.clone()),
            },
        })
        .unwrap();
    let acp_id = reg.record.acp_session_id;
    assert_eq!(reg.record.steering.mode().as_str(), "bidirectional");

    // Terminal lookup is also idempotent.
    assert_eq!(
        manager
            .find_by_terminal(&terminal)
            .expect("found by terminal")
            .acp_session_id,
        acp_id
    );

    let prompt_manager = Arc::clone(&manager);
    let prompt_wire_id = acp_id.as_wire_string();
    let prompt_task = tokio::spawn(async move {
        prompt_manager
            .prompt(PromptRequest::new(
                SessionId::new(prompt_wire_id),
                vec![ContentBlock::Text(TextContent::new("run ls"))],
            ))
            .await
    });

    // Wait for `session/request_permission` with a `macrod-adopted-*` id and answer Allow.
    let permission_req = loop {
        let msg = recv_json(&mut out).await;
        if msg["method"] == "session/request_permission" {
            break msg;
        }
    };
    let req_id: RequestId = serde_json::from_value(permission_req["id"].clone()).unwrap();
    assert!(
        AdoptedRequestId::is_adopted_request_id(&req_id),
        "got {req_id:?}"
    );
    assert!(manager.is_pending_request(&req_id));
    manager.answered(
        &req_id,
        Ok(json!({"outcome": {"outcome": "selected", "optionId": "allow"}})),
    );

    let prompt_result = tokio::time::timeout(Duration::from_secs(10), prompt_task)
        .await
        .expect("prompt finishes after permission approval")
        .unwrap()
        .unwrap();
    assert_eq!(prompt_result["stopReason"], json!(StopReason::EndTurn));

    assert_eq!(std::fs::read_to_string(&send_log).unwrap().trim(), "run ls");
    assert_eq!(std::fs::read_to_string(&keys_file).unwrap().trim(), "1");
    let sockets = std::fs::read_to_string(&sock_log).unwrap();
    assert!(
        sockets
            .lines()
            .all(|line| line == custom_socket.as_path().to_string_lossy()),
        "every hc invocation must receive HC_TERMINAL_SOCKET, got {sockets:?}"
    );
    manager.shutdown();
}

#[tokio::test]
async fn local_permission_dismissal_cancels_pending_permission_request() {
    let root = tempfile::tempdir().unwrap();
    let transcript = root.path().join("claude.jsonl");
    std::fs::write(&transcript, "").unwrap();
    let state_file = root.path().join("state");
    let screen_file = root.path().join("screen");
    std::fs::write(&state_file, "idle").unwrap();
    std::fs::write(
        &screen_file,
        " Bash command\n   ls -la\n\n Do you want to proceed?\n ❯ 1. Yes\n   2. No\n",
    )
    .unwrap();

    let fake_hc = root.path().join("hc");
    std::fs::write(
        &fake_hc,
        format!(
            r#"#!/bin/sh
case "$1" in
  get)
    st=$(cat {state_file})
    printf '{{"address":"t9","state":"live","cwd":"%s","status":{{"state":"%s"}},"status_ms":10}}\n' {cwd} "$st"
    ;;
  send)
    printf 'blocked' > {state_file}
    ;;
  read)
    cat {screen_file}
    ;;
  *) exit 2 ;;
esac
"#,
            state_file = shell_words::quote(&state_file.to_string_lossy()),
            cwd = shell_words::quote(&root.path().to_string_lossy()),
            screen_file = shell_words::quote(&screen_file.to_string_lossy()),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake_hc, std::fs::Permissions::from_mode(0o700)).unwrap();

    let (manager, mut out, _guard) = setup_manager(root.path());
    let reg = manager
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::ClaudeCode,
            native_session_id: Some(NativeSessionId::try_new("local-dismiss-1").unwrap()),
            transcript_path: Some(transcript.clone()),
            cwd: root.path().to_owned(),
            title: None,
            steering: SteeringTarget::HerdrCore {
                bin: fake_hc,
                terminal_id: TerminalAddress::try_new("t9").unwrap(),
                socket: None,
            },
        })
        .unwrap();
    let acp_id = reg.record.acp_session_id.as_wire_string();

    let prompt_manager = Arc::clone(&manager);
    let prompt_task = tokio::spawn(async move {
        prompt_manager
            .prompt(PromptRequest::new(
                SessionId::new(acp_id),
                vec![ContentBlock::Text(TextContent::new("run ls"))],
            ))
            .await
    });

    // Wait for `session/request_permission` without answering from Macro.
    loop {
        let msg = recv_json(&mut out).await;
        if msg["method"] == "session/request_permission" {
            break;
        }
    }
    assert_eq!(manager.pending_request_count(), 1);

    // Simulate the user answering the dialog locally in the terminal.
    std::fs::write(&state_file, "idle").unwrap();
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&transcript)
        .unwrap();
    writeln!(
        file,
        "{}",
        json!({
            "type": "assistant",
            "uuid": "u-local",
            "message": {
                "stop_reason": "end_turn",
                "content": [{"type": "text", "text": "Handled locally."}]
            }
        })
    )
    .unwrap();
    file.flush().unwrap();

    let result = tokio::time::timeout(Duration::from_secs(5), prompt_task)
        .await
        .expect("prompt finishes after local dismissal")
        .unwrap()
        .unwrap();
    assert_eq!(result["stopReason"], json!(StopReason::EndTurn));

    // The spawned `answer_permission` task must exit and release `pending_requests`.
    let deadline = Instant::now() + Duration::from_secs(2);
    while manager.pending_request_count() > 0 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(manager.pending_request_count(), 0);
    manager.shutdown();
}

/// An adopted herdr session whose `hc` reports the status in `root/state`
/// and the screen in `root/screen`.
fn adopted_on_fake_hc(
    root: &Path,
) -> (
    Arc<AdoptedSessionManager>,
    mpsc::UnboundedReceiver<RawJsonRpcMessage>,
    OutboundAttachment,
    AdoptedRecord,
    Arc<AdoptedSession>,
) {
    let fake_hc = root.join("hc");
    std::fs::write(
        &fake_hc,
        format!(
            r#"#!/bin/sh
case "$1" in
  get)
    st=$(cat {state_file})
    printf '{{"address":"t5","state":"live","cwd":"%s","status":{{"state":"%s"}},"status_ms":10}}\n' {cwd} "$st"
    ;;
  read) cat {screen_file} ;;
  *) exit 2 ;;
esac
"#,
            state_file = shell_words::quote(&root.join("state").to_string_lossy()),
            cwd = shell_words::quote(&root.to_string_lossy()),
            screen_file = shell_words::quote(&root.join("screen").to_string_lossy()),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake_hc, std::fs::Permissions::from_mode(0o700)).unwrap();
    let (manager, out, guard) = setup_manager(root);
    let reg = manager
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::ClaudeCode,
            native_session_id: Some(NativeSessionId::try_new("needs-input-1").unwrap()),
            transcript_path: None,
            cwd: root.to_owned(),
            title: None,
            steering: SteeringTarget::HerdrCore {
                bin: fake_hc,
                terminal_id: TerminalAddress::try_new("t5").unwrap(),
                socket: None,
            },
        })
        .unwrap();
    let session = manager.require_session(reg.record.acp_session_id).unwrap();
    (manager, out, guard, reg.record, session)
}

#[tokio::test]
async fn a_dialog_answered_in_the_terminal_before_the_task_runs_posts_no_note() {
    let root = tempfile::tempdir().unwrap();
    let (manager, mut out, _guard, record, session) = adopted_on_fake_hc(root.path());
    std::fs::write(root.path().join("state"), "working").unwrap();
    std::fs::write(root.path().join("screen"), "⏺ Bash(ls -la)\n").unwrap();
    let blocked = AtomicU64::new(1);

    manager
        .answer_permission(
            &record,
            &session,
            None,
            DialogGeneration::new(1),
            &blocked,
            &CancellationToken::new(),
        )
        .await;
    assert!(out.try_recv().is_err());

    // Still blocked, but a newer dialog took over: this task stays silent.
    std::fs::write(root.path().join("state"), "blocked").unwrap();
    blocked.store(2, Ordering::SeqCst);
    manager
        .answer_permission(
            &record,
            &session,
            None,
            DialogGeneration::new(1),
            &blocked,
            &CancellationToken::new(),
        )
        .await;
    assert!(out.try_recv().is_err());
    manager.shutdown();
}

#[tokio::test]
async fn a_blocked_adopted_agent_on_an_unrecognized_screen_gets_one_needs_input_note() {
    let root = tempfile::tempdir().unwrap();
    let (manager, mut out, _guard, record, session) = adopted_on_fake_hc(root.path());
    std::fs::write(root.path().join("state"), "blocked").unwrap();
    std::fs::write(
        root.path().join("screen"),
        "Pick a theme:\n  light\n  dark\n",
    )
    .unwrap();

    manager
        .answer_permission(
            &record,
            &session,
            None,
            DialogGeneration::new(1),
            &AtomicU64::new(1),
            &CancellationToken::new(),
        )
        .await;
    let note = recv_json(&mut out).await;
    assert_eq!(
        note["params"]["update"]["content"]["text"],
        "The native agent needs input in its local terminal."
    );
    assert!(out.try_recv().is_err());
    manager.shutdown();
}

#[tokio::test]
async fn wedged_herdr_target_is_bounded_in_list_sessions_and_load_session() {
    let root = tempfile::tempdir().unwrap();
    let transcript = root.path().join("claude.jsonl");
    std::fs::write(&transcript, "").unwrap();
    let hung_hc = root.path().join("hc");
    std::fs::write(&hung_hc, "#!/bin/sh\nsleep 30\n").unwrap();
    std::fs::set_permissions(&hung_hc, std::fs::Permissions::from_mode(0o700)).unwrap();

    let (manager, _out, _guard) = setup_manager(root.path());
    let reg = manager
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::ClaudeCode,
            native_session_id: Some(NativeSessionId::try_new("wedged-1").unwrap()),
            transcript_path: Some(transcript),
            cwd: root.path().to_owned(),
            title: None,
            steering: SteeringTarget::HerdrCore {
                bin: hung_hc,
                terminal_id: TerminalAddress::try_new("t-hung").unwrap(),
                socket: None,
            },
        })
        .unwrap();

    let listed = tokio::time::timeout(Duration::from_secs(5), manager.list_sessions(None))
        .await
        .expect("list_sessions must be bounded when a Herdr target hangs")
        .unwrap();
    assert!(listed.sessions.is_empty());

    let loaded = tokio::time::timeout(
        Duration::from_secs(5),
        manager.load_session(LoadSessionRequest::new(
            SessionId::new(reg.record.acp_session_id.as_wire_string()),
            root.path(),
        )),
    )
    .await
    .expect("load_session must be bounded when a Herdr target hangs")
    .unwrap();
    assert_eq!(loaded["configOptions"], json!([]));
    manager.shutdown();
}

#[tokio::test]
async fn load_session_does_not_fail_while_tailer_holds_live_lock_during_poll() {
    let root = tempfile::tempdir().unwrap();
    let transcript = root.path().join("claude.jsonl");
    std::fs::write(
        &transcript,
        format!(
            "{}\n",
            json!({
                "type": "assistant",
                "uuid": "u1",
                "message": {
                    "stop_reason": "tool_use",
                    "content": [{"type": "text", "text": "working"}]
                }
            })
        ),
    )
    .unwrap();
    let poll_marker = root.path().join("polling");
    let slow_hc = root.path().join("hc");
    std::fs::write(
        &slow_hc,
        format!(
            "#!/bin/sh\ntouch {}\nsleep 5\n",
            shell_words::quote(&poll_marker.to_string_lossy()),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&slow_hc, std::fs::Permissions::from_mode(0o700)).unwrap();

    let (manager, _out, _guard) = setup_manager(root.path());
    let reg = manager
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::ClaudeCode,
            native_session_id: Some(NativeSessionId::try_new("tailer-race-1").unwrap()),
            transcript_path: Some(transcript.clone()),
            cwd: root.path().to_owned(),
            title: None,
            steering: SteeringTarget::HerdrCore {
                bin: slow_hc,
                terminal_id: TerminalAddress::try_new("t-slow").unwrap(),
                socket: None,
            },
        })
        .unwrap();
    let acp_id = reg.record.acp_session_id.as_wire_string();

    manager
        .load_session(LoadSessionRequest::new(
            SessionId::new(acp_id.clone()),
            root.path(),
        ))
        .await
        .unwrap();
    let _ = std::fs::remove_file(&poll_marker);

    // Append an update to mark the turn open, then wait until the tailer enters `hc get`.
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&transcript)
        .unwrap();
    writeln!(
        file,
        "{}",
        json!({
            "type": "assistant",
            "uuid": "u2",
            "message": {
                "stop_reason": "tool_use",
                "content": [{"type": "text", "text": "still working"}]
            }
        })
    )
    .unwrap();
    file.flush().unwrap();

    let deadline = Instant::now() + Duration::from_secs(5);
    while !poll_marker.exists() && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(
        poll_marker.exists(),
        "tailer must have started polling hc get"
    );

    // Reloading while the tailer holds `session.live` must cancel the tailer and succeed.
    let reloaded = tokio::time::timeout(
        Duration::from_secs(5),
        manager.load_session(LoadSessionRequest::new(SessionId::new(acp_id), root.path())),
    )
    .await
    .expect("reload while tailer polls must not hang")
    .expect("reload while tailer polls must not return false prompt-in-progress error");
    assert_eq!(reloaded["configOptions"], json!([]));
    manager.shutdown();
}
