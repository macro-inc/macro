//! Integration tests for [`AdoptedSessionManager`] covering idempotent
//! registration, Wave 2A hooks, transcript replay/tailing, observe-only
//! prompting, outbound attachment generation guards, concurrency/reload
//! serialization, lazy transcript discovery, and detachment.

use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use agent_client_protocol::schema::v1::{LoadSessionRequest, PromptRequest, SessionId};
use agent_session_id::AgentSessionId;
use macrod_core::adapter::claude_code::encode_claude_project_path;
use macrod_core::adopted::AdoptRegistration;
use macrod_core::domain::{HarnessKind, NativeSessionId, SteeringTarget, TerminalAddress};
use macrod_core::ports::AdoptedStorePort as _;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::*;

#[cfg(unix)]
mod herdr;

pub(super) fn setup_manager(
    root: &Path,
) -> (
    Arc<AdoptedSessionManager>,
    mpsc::UnboundedReceiver<RawJsonRpcMessage>,
    OutboundAttachment,
) {
    let manager = AdoptedSessionManager::new(
        FsAdoptedStore(root.join("adopted")),
        Some(root.join("home")),
    );
    let (tx, rx) = mpsc::unbounded_channel();
    let guard = manager.attach_outbound(tx);
    (manager, rx, guard)
}

pub(super) async fn recv_json(rx: &mut mpsc::UnboundedReceiver<RawJsonRpcMessage>) -> Value {
    let frame = tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .expect("timed out waiting for outbound ACP frame")
        .expect("outbound channel closed");
    serde_json::to_value(frame).expect("frame serializes")
}

#[tokio::test]
async fn idempotent_registration_wave2a_hooks_and_detach_lifecycle() {
    let dir = tempfile::tempdir().unwrap();
    let manager = AdoptedSessionManager::new(FsAdoptedStore(dir.path().to_path_buf()), None);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let attachment = manager.attach_outbound(tx);
    assert!(manager.is_connected_to_gateway());

    let native_id = NativeSessionId::try_new("claude-sess-1").unwrap();
    let terminal = TerminalAddress::try_new("t9").unwrap();
    let first = manager
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::ClaudeCode,
            native_session_id: Some(native_id.clone()),
            transcript_path: None,
            cwd: PathBuf::from("/work/repo"),
            title: None,
            steering: SteeringTarget::ObserveOnly,
        })
        .unwrap();
    assert!(!first.already_existed);

    // Second registration for same (kind, native_id) merges title + steering idempotently.
    let second = manager
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::ClaudeCode,
            native_session_id: Some(native_id.clone()),
            transcript_path: None,
            cwd: PathBuf::from("/work/repo"),
            title: Some("Refactor adapter".to_owned()),
            steering: SteeringTarget::HerdrCore {
                bin: PathBuf::from("/bin/hc"),
                terminal_id: terminal.clone(),
                socket: None,
            },
        })
        .unwrap();
    assert!(second.already_existed);
    assert_eq!(second.record.acp_session_id, first.record.acp_session_id);
    assert_eq!(second.record.title.as_deref(), Some("Refactor adapter"));

    // Lookup hooks.
    assert_eq!(
        manager
            .find_by_native(HarnessKind::ClaudeCode, &native_id)
            .unwrap()
            .acp_session_id,
        first.record.acp_session_id
    );
    assert_eq!(
        manager.find_by_terminal(&terminal).unwrap().acp_session_id,
        first.record.acp_session_id
    );

    // Persist Macro session ID.
    let macro_id = AgentSessionId::new();
    manager
        .set_macro_session_id(&first.record.acp_session_id, macro_id)
        .unwrap();
    assert_eq!(
        manager
            .get_record(&first.record.acp_session_id)
            .unwrap()
            .macro_session_id,
        Some(macro_id)
    );

    // Push update for non-JSONL / MCP-reported text.
    manager
        .push_update(&first.record.acp_session_id, "Progress update", true)
        .unwrap();
    let first_msg = serde_json::to_value(rx.recv().await.unwrap()).unwrap();
    assert_eq!(first_msg["method"], "session/update");
    assert_eq!(
        first_msg["params"]["update"]["content"]["text"],
        "Progress update"
    );
    let done_msg = serde_json::to_value(rx.recv().await.unwrap()).unwrap();
    assert_eq!(done_msg["method"], "_session/turn_complete");

    // Detach emits _session/closed and removes the record.
    assert!(manager.detach(&first.record.acp_session_id).unwrap());
    let closed_msg = serde_json::to_value(rx.recv().await.unwrap()).unwrap();
    assert_eq!(closed_msg["method"], "_session/closed");
    assert!(manager.get_record(&first.record.acp_session_id).is_none());
    assert!(!manager.detach(&first.record.acp_session_id).unwrap());

    drop(attachment);
    assert!(!manager.is_connected_to_gateway());
}

#[tokio::test]
async fn load_session_replays_transcript_tails_new_lines_and_observe_only_prompt_answers_notice() {
    let dir = tempfile::tempdir().unwrap();
    let transcript = dir.path().join("claude.jsonl");
    let line1 = json!({
        "type": "assistant",
        "uuid": "u1",
        "message": {
            "stop_reason": "end_turn",
            "content": [{"type": "text", "text": "Initial reply"}]
        }
    })
    .to_string();
    std::fs::write(&transcript, format!("{line1}\n")).unwrap();

    let (manager, mut rx, _attachment) = setup_manager(dir.path());

    let reg = manager
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::ClaudeCode,
            native_session_id: Some(NativeSessionId::try_new("s1").unwrap()),
            transcript_path: Some(transcript.clone()),
            cwd: dir.path().to_path_buf(),
            title: Some("Replay test".to_owned()),
            steering: SteeringTarget::ObserveOnly,
        })
        .unwrap();
    assert!(manager.is_path_claimed(&transcript));

    let load_req: LoadSessionRequest = serde_json::from_value(json!({
        "sessionId": reg.record.acp_session_id.as_wire_string(),
        "cwd": dir.path(),
        "mcpServers": [],
    }))
    .unwrap();
    manager.load_session(load_req).await.unwrap();

    // Replayed initial message + turn complete.
    let mut seen: Vec<Value> = Vec::new();
    for _ in 0..2 {
        seen.push(recv_json(&mut rx).await);
    }
    assert_eq!(seen[0]["method"], "session/update");
    assert_eq!(
        seen[0]["params"]["update"]["content"]["text"],
        "Initial reply"
    );
    assert_eq!(seen[1]["method"], "_session/turn_complete");

    // Append a live line and verify the 250ms tailer forwards it.
    let line2 = json!({
        "type": "assistant",
        "uuid": "u2",
        "message": {
            "stop_reason": "end_turn",
            "content": [{"type": "text", "text": "Live appended reply"}]
        }
    })
    .to_string();
    std::fs::OpenOptions::new()
        .append(true)
        .open(&transcript)
        .and_then(|mut f| f.write_all(format!("{line2}\n").as_bytes()))
        .unwrap();

    let live_msg = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let val = serde_json::to_value(rx.recv().await.unwrap()).unwrap();
            if val["method"] == "session/update" {
                break val;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(
        live_msg["params"]["update"]["content"]["text"],
        "Live appended reply"
    );

    // Observe-only prompt returns a helpful notice without failing.
    let prompt_req: PromptRequest = serde_json::from_value(json!({
        "sessionId": reg.record.acp_session_id.as_wire_string(),
        "prompt": [{"type": "text", "text": "hello"}],
    }))
    .unwrap();
    let result = manager.prompt(prompt_req).await.unwrap();
    assert_eq!(result["stopReason"], "end_turn");

    manager.shutdown();
}

#[tokio::test]
async fn codex_rollout_fixture_replays_history_and_streams_live_appends() {
    let root = tempfile::tempdir().unwrap();
    let rollout = root
        .path()
        .join("rollout-2026-12-09T10-00-00-codex-1.jsonl");
    let event = |payload: Value| {
        json!({"timestamp": "2026-12-09T10:00:00Z", "type": "event_msg", "payload": payload})
            .to_string()
    };
    let initial = [
        json!({"type": "session_meta", "payload": {"cwd": root.path()}}).to_string(),
        event(json!({"type": "task_started"})),
        event(json!({
            "type": "item_completed",
            "thread_id": "t1",
            "turn_id": "turn-1",
            "item": {
                "type": "AgentMessage",
                "id": "m1",
                "phase": "commentary",
                "content": [{"type": "Text", "text": "Checking files."}]
            }
        })),
        event(json!({"type": "task_complete", "last_agent_message": "done"})),
    ]
    .join("\n")
        + "\n";
    std::fs::write(&rollout, initial).unwrap();

    let (manager, mut out, _guard) = setup_manager(root.path());
    let registered = manager
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::Codex,
            native_session_id: Some(NativeSessionId::try_new("codex-1").unwrap()),
            transcript_path: Some(rollout.clone()),
            cwd: root.path().to_owned(),
            title: Some("Codex session".to_owned()),
            steering: SteeringTarget::ObserveOnly,
        })
        .unwrap();
    let acp_id = registered.record.acp_session_id.as_wire_string();

    manager
        .load_session(LoadSessionRequest::new(SessionId::new(acp_id), root.path()))
        .await
        .unwrap();

    let mut replayed = Vec::new();
    while let Ok(frame) = out.try_recv() {
        replayed.push(serde_json::to_value(frame).unwrap());
    }
    assert!(replayed.iter().any(|msg| {
        msg["method"] == "session/update"
            && msg["params"]["update"]["content"]["text"] == "Checking files."
    }));
    assert!(
        replayed
            .iter()
            .any(|msg| msg["method"] == "_session/turn_complete")
    );

    // Append a live turn to the Codex rollout.
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&rollout)
        .unwrap();
    writeln!(file, "{}", event(json!({"type": "task_started"}))).unwrap();
    writeln!(
        file,
        "{}",
        event(json!({
            "type": "item_completed",
            "thread_id": "t1",
            "turn_id": "turn-2",
            "item": {
                "type": "AgentMessage",
                "id": "m2",
                "phase": "final",
                "content": [{"type": "Text", "text": "All tests pass."}]
            }
        }))
    )
    .unwrap();
    writeln!(
        file,
        "{}",
        event(json!({"type": "task_complete", "last_agent_message": "All tests pass."}))
    )
    .unwrap();
    file.flush().unwrap();

    let live_update = recv_json(&mut out).await;
    assert_eq!(live_update["method"], "session/update");
    assert_eq!(
        live_update["params"]["update"]["content"]["text"],
        "All tests pass."
    );
    let live_done = recv_json(&mut out).await;
    assert_eq!(live_done["method"], "_session/turn_complete");

    manager.shutdown();
}

#[tokio::test]
async fn outbound_attachment_generation_guard_never_detaches_newer_connection() {
    let dir = tempfile::tempdir().unwrap();
    let manager = AdoptedSessionManager::new(FsAdoptedStore(dir.path().to_path_buf()), None);
    let (tx1, _rx1) = mpsc::unbounded_channel();
    let att1 = manager.attach_outbound(tx1);
    let (tx2, _rx2) = mpsc::unbounded_channel();
    let att2 = manager.attach_outbound(tx2);

    // Dropping the older attachment must NOT clear the newer outbound slot.
    drop(att1);
    assert!(manager.is_connected_to_gateway());
    assert_eq!(manager.pending_request_count(), 0);

    // Dropping the active attachment detaches cleanly.
    drop(att2);
    assert!(!manager.is_connected_to_gateway());
}

#[tokio::test]
async fn call_bails_without_outbound_and_wakes_on_disconnect_reconnect_and_cancel() {
    let root = tempfile::tempdir().unwrap();
    let manager = AdoptedSessionManager::new(FsAdoptedStore(root.path().join("adopted")), None);

    // 1. No outbound attached: `call()` bails immediately without leaking pending_requests.
    let cancel = CancellationToken::new();
    let answer = tokio::time::timeout(
        Duration::from_secs(1),
        manager.call("session/request_permission", json!({}), &cancel),
    )
    .await
    .expect("call without outbound must not hang");
    assert!(answer.is_none());
    assert_eq!(manager.pending_request_count(), 0);

    // 2. Dropping OutboundAttachment clears pending_requests and wakes in-flight call.
    let (tx1, mut rx1) = mpsc::unbounded_channel();
    let attachment1 = manager.attach_outbound(tx1);
    let call_manager = Arc::clone(&manager);
    let call_cancel = CancellationToken::new();
    let call_task = tokio::spawn(async move {
        call_manager
            .call("session/request_permission", json!({}), &call_cancel)
            .await
    });
    let _sent = recv_json(&mut rx1).await;
    assert_eq!(manager.pending_request_count(), 1);
    drop(attachment1);
    let answer = tokio::time::timeout(Duration::from_secs(1), call_task)
        .await
        .expect("disconnect must wake pending call")
        .unwrap();
    assert!(answer.is_none());
    assert_eq!(manager.pending_request_count(), 0);

    // 3. Reconnecting (calling attach_outbound again) clears stale pending_requests.
    let (tx2, mut rx2) = mpsc::unbounded_channel();
    let _attachment2 = manager.attach_outbound(tx2);
    let call_manager = Arc::clone(&manager);
    let call_cancel = CancellationToken::new();
    let call_task = tokio::spawn(async move {
        call_manager
            .call("session/request_permission", json!({}), &call_cancel)
            .await
    });
    let _sent = recv_json(&mut rx2).await;
    assert_eq!(manager.pending_request_count(), 1);
    let (tx3, mut rx3) = mpsc::unbounded_channel();
    let _attachment3 = manager.attach_outbound(tx3);
    let answer = tokio::time::timeout(Duration::from_secs(1), call_task)
        .await
        .expect("reconnect must wake stale pending call")
        .unwrap();
    assert!(answer.is_none());
    assert_eq!(manager.pending_request_count(), 0);

    // 4. Dialog cancellation token unblocks `call()` and cleans up pending_requests.
    let call_manager = Arc::clone(&manager);
    let dialog_cancel = CancellationToken::new();
    let token = dialog_cancel.clone();
    let call_task = tokio::spawn(async move {
        call_manager
            .call("session/request_permission", json!({}), &token)
            .await
    });
    let _sent = recv_json(&mut rx3).await;
    assert_eq!(manager.pending_request_count(), 1);
    dialog_cancel.cancel();
    let answer = tokio::time::timeout(Duration::from_secs(1), call_task)
        .await
        .expect("dialog cancellation must wake pending call")
        .unwrap();
    assert!(answer.is_none());
    assert_eq!(manager.pending_request_count(), 0);
}

#[tokio::test]
async fn load_session_serializes_concurrent_reloads_and_replaces_tailer_cleanly() {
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
                    "stop_reason": "end_turn",
                    "content": [{"type": "text", "text": "Replay line."}]
                }
            })
        ),
    )
    .unwrap();

    let (manager, mut out, _guard) = setup_manager(root.path());
    let reg = manager
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::ClaudeCode,
            native_session_id: Some(NativeSessionId::try_new("reload-1").unwrap()),
            transcript_path: Some(transcript),
            cwd: root.path().to_owned(),
            title: None,
            steering: SteeringTarget::ObserveOnly,
        })
        .unwrap();
    let acp_id = reg.record.acp_session_id.as_wire_string();

    // Fire two concurrent `load_session` requests on the same session.
    let (r1, r2) = tokio::join!(
        manager.load_session(LoadSessionRequest::new(
            SessionId::new(acp_id.clone()),
            root.path(),
        )),
        manager.load_session(LoadSessionRequest::new(SessionId::new(acp_id), root.path(),)),
    );
    assert!(r1.is_ok(), "first load must succeed: {r1:?}");
    assert!(
        r2.is_ok(),
        "second concurrent load must serialize and succeed: {r2:?}"
    );

    // Each serialized replay emits the update followed by its turn_complete in order.
    let mut methods = Vec::new();
    while let Ok(frame) = out.try_recv() {
        methods.push(
            serde_json::to_value(frame).unwrap()["method"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    assert_eq!(
        methods,
        vec![
            "session/update",
            "_session/turn_complete",
            "session/update",
            "_session/turn_complete",
        ]
    );
    manager.shutdown();
}

#[tokio::test]
async fn concurrent_register_adopted_creates_single_record() {
    let root = tempfile::tempdir().unwrap();
    let manager = AdoptedSessionManager::new(FsAdoptedStore(root.path().join("adopted")), None);

    let mut handles = Vec::new();
    for _ in 0..8 {
        let m = Arc::clone(&manager);
        let cwd = root.path().to_owned();
        handles.push(tokio::task::spawn_blocking(move || {
            m.register_adopted(AdoptRegistration {
                harness_kind: HarnessKind::ClaudeCode,
                native_session_id: Some(NativeSessionId::try_new("race-native-1").unwrap()),
                transcript_path: None,
                cwd,
                title: None,
                steering: SteeringTarget::ObserveOnly,
            })
            .unwrap()
        }));
    }

    let mut ids = HashSet::new();
    let mut created_count = 0usize;
    for handle in handles {
        let result = handle.await.unwrap();
        ids.insert(result.record.acp_session_id);
        if !result.already_existed {
            created_count += 1;
        }
    }
    assert_eq!(
        ids.len(),
        1,
        "all concurrent callers must share one acp_session_id"
    );
    assert_eq!(
        created_count, 1,
        "exactly one caller must create the record"
    );
    assert_eq!(manager.store.list().unwrap().len(), 1);
}

#[tokio::test]
async fn drain_persists_lazily_discovered_transcript_and_detach_releases_claim() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let cwd = root.path().join("workspace");
    std::fs::create_dir_all(&cwd).unwrap();

    let (manager, mut out, _guard) = setup_manager(root.path());
    let reg = manager
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::ClaudeCode,
            native_session_id: Some(NativeSessionId::try_new("lazy-sess-1").unwrap()),
            transcript_path: None,
            cwd: cwd.clone(),
            title: None,
            steering: SteeringTarget::ObserveOnly,
        })
        .unwrap();
    let acp_id = reg.record.acp_session_id;
    assert!(
        manager
            .get_record(&acp_id)
            .unwrap()
            .transcript_path
            .is_none()
    );

    // Load before the transcript file exists on disk.
    manager
        .load_session(LoadSessionRequest::new(
            SessionId::new(acp_id.as_wire_string()),
            cwd.clone(),
        ))
        .await
        .unwrap();

    // Now create the transcript where Claude Code writes it.
    let project_dir = home
        .join(".claude")
        .join("projects")
        .join(encode_claude_project_path(&cwd));
    std::fs::create_dir_all(&project_dir).unwrap();
    let transcript = project_dir.join("lazy-sess-1.jsonl");
    std::fs::write(
        &transcript,
        format!(
            "{}\n",
            json!({
                "type": "assistant",
                "uuid": "u-lazy",
                "message": {
                    "stop_reason": "end_turn",
                    "content": [{"type": "text", "text": "Found lazily."}]
                }
            })
        ),
    )
    .unwrap();

    let update = recv_json(&mut out).await;
    assert_eq!(
        update["params"]["update"]["content"]["text"],
        "Found lazily."
    );

    // Persisted both in memory and on disk, and marked claimed.
    assert_eq!(
        manager.get_record(&acp_id).unwrap().transcript_path,
        Some(transcript.clone())
    );
    assert_eq!(
        manager.store.load(acp_id).unwrap().transcript_path,
        Some(transcript.clone())
    );
    assert!(manager.is_path_claimed(&transcript));

    // Detach releases the claimed path so a later adoption can reuse it.
    assert!(manager.detach(&acp_id).unwrap());
    assert!(!manager.is_path_claimed(&transcript));
    manager.shutdown();
}
