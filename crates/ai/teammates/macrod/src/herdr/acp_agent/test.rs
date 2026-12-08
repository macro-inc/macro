use super::*;

#[test]
fn agent_names_satisfy_herdr() {
    let name = agent_name("A2089F46-70e2-4439-935e-1b9c23319df1");
    assert_eq!(name, "macro-a2089f4670e2");
    assert!(name.len() <= 32);
}

#[test]
fn macro_mcp_servers_become_claude_config() {
    let servers: Vec<McpServer> = serde_json::from_value(json!([
        {"type": "http", "name": "macro", "url": "https://x/mcp",
            "headers": [{"name": "Authorization", "value": "Bearer t"}]},
        {"name": "local", "command": "srv", "args": ["--x"], "env": [{"name": "K", "value": "V"}]},
    ]))
    .unwrap();
    assert_eq!(
        Value::Object(claude_mcp_servers(&servers)),
        json!({
            "macro": {"type": "http", "url": "https://x/mcp", "headers": {"Authorization": "Bearer t"}},
            "local": {"command": "srv", "args": ["--x"], "env": {"K": "V"}},
        })
    );
}

#[test]
fn the_model_option_lists_claude_aliases() {
    let options = config_options(TuiAgent::Claude, "sonnet");
    assert_eq!(options[0]["id"], MODEL_CONFIG_ID);
    assert_eq!(options[0]["currentValue"], "sonnet");
    let values: Vec<_> = options[0]["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|option| option["value"].as_str().unwrap())
        .collect();
    assert_eq!(values, ["default", "opus", "sonnet", "haiku"]);
}

#[test]
fn an_open_tool_is_forgotten_once_it_reports() {
    let mut open = None;
    track_open_tool(
        &mut open,
        &json!({"sessionUpdate": "tool_call", "toolCallId": "t", "title": "Bash ls", "_meta": {"claudeCode": {"toolName": "Bash"}}}),
    );
    assert_eq!(
        open,
        Some(OpenTool {
            id: "t".to_owned(),
            title: "Bash ls".to_owned(),
            name: Some("Bash".to_owned()),
        })
    );
    track_open_tool(
        &mut open,
        &json!({"sessionUpdate": "tool_call_update", "toolCallId": "other"}),
    );
    assert!(open.is_some());
    track_open_tool(
        &mut open,
        &json!({"sessionUpdate": "tool_call_update", "toolCallId": "t"}),
    );
    assert_eq!(open, None);
}

#[test]
fn codex_offers_its_own_models() {
    let options = config_options(TuiAgent::Codex, DEFAULT_MODEL);
    let values: Vec<_> = options[0]["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|option| option["value"].as_str().unwrap())
        .collect();
    assert_eq!(values, ["default", "gpt-6-astra", "gpt-5.6", "gpt-5.5"]);
}

#[test]
fn codex_rollouts_are_found_by_session_id() {
    let root = tempfile::tempdir().unwrap();
    let day = root.path().join("2026/09/27");
    std::fs::create_dir_all(&day).unwrap();
    let wanted = day.join("rollout-2026-09-27T05-45-49-01a0e165-f280.jsonl");
    std::fs::write(&wanted, "").unwrap();
    std::fs::write(
        day.join("rollout-2026-09-27T05-45-13-01a0e165-6546.jsonl"),
        "",
    )
    .unwrap();
    assert_eq!(
        find_codex_rollout(root.path(), "01a0e165-f280"),
        Some(wanted)
    );
    assert_eq!(find_codex_rollout(root.path(), "missing"), None);
    assert_eq!(find_codex_rollout(root.path(), ""), None);
}

#[test]
fn an_unnamed_codex_session_takes_the_newest_unclaimed_rollout_in_its_directory() {
    let root = tempfile::tempdir().unwrap();
    let day = root.path().join("2026/09/27");
    std::fs::create_dir_all(&day).unwrap();
    let meta = |cwd: &str| {
        format!(
            "{}\n",
            json!({"type": "session_meta", "payload": {"cwd": cwd}})
        )
    };
    let since = std::time::SystemTime::now();
    let elsewhere = day.join("rollout-a-1.jsonl");
    std::fs::write(&elsewhere, meta("/other")).unwrap();
    let mine = day.join("rollout-b-2.jsonl");
    std::fs::write(&mine, meta("/repo")).unwrap();

    let mut claimed = std::collections::HashSet::new();
    assert_eq!(
        newest_codex_rollout(root.path(), Path::new("/repo"), since, &claimed),
        Some(mine.clone())
    );
    claimed.insert(mine);
    assert_eq!(
        newest_codex_rollout(root.path(), Path::new("/repo"), since, &claimed),
        None
    );
}

#[test]
fn codex_permission_dialogs_are_titled_from_the_screen() {
    let screen = "  Would you like to run the following command?\n\n  Environment: local\n\n  Reason: May I run the browser checks?\n\n  $ node /tmp/daylight-check.js\n\n› 1. Yes, proceed (y)\n";
    assert_eq!(
        permission_title(TuiAgent::Codex, screen),
        "Run node /tmp/daylight-check.js"
    );
    let reason_only = "Would you like to allow network access?\nReason: fetch the npm registry\n";
    assert_eq!(
        permission_title(TuiAgent::Codex, reason_only),
        "fetch the npm registry"
    );
    assert_eq!(
        permission_title(
            TuiAgent::Codex,
            "Would you like to make the following edits?\n"
        ),
        "Edit files"
    );
    assert_eq!(
        permission_title(TuiAgent::Codex, "nothing recognizable"),
        "Codex is asking for permission"
    );
}

pub(super) fn test_adapter(root: &Path) -> (Arc<Adapter>, mpsc::UnboundedReceiver<Value>) {
    let (out, receiver) = mpsc::unbounded_channel();
    (
        Arc::new(Adapter {
            store: Store(root.to_owned()),
            shutdown: CancellationToken::new(),
            out,
            pending: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(0),
            sessions: Mutex::new(HashMap::new()),
            herdr: None,
            options: AdapterOptions::default(),
            home: None,
            claimed: Mutex::new(std::collections::HashSet::new()),
        }),
        receiver,
    )
}

pub(super) fn save_transcript(root: &Path, id: &str) -> PathBuf {
    let transcript = root.join(format!("{id}.jsonl"));
    std::fs::write(&transcript, "").unwrap();
    Store(root.to_owned())
        .save(&Record {
            version: 1,
            id: id.to_owned(),
            kind: TuiAgent::Claude,
            cwd: root.to_owned(),
            model: "sonnet".into(),
            native_id: Some(id.to_owned()),
            transcript: Some(transcript.clone()),
            started: 1,
        })
        .unwrap();
    transcript
}

fn append_turn(path: &Path, id: &str, prompt: &str) {
    use std::io::Write as _;
    let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    writeln!(
        file,
        "{}",
        json!({"type":"user", "uuid":format!("{id}-user"), "message":{"content":prompt}})
    )
    .unwrap();
    writeln!(file, "{}", json!({"type":"assistant", "uuid":format!("{id}-agent"), "message":{"content":[{"type":"text", "text":"done"}], "stop_reason":"end_turn"}})).unwrap();
}

#[tokio::test]
async fn restore_replays_history_and_observes_local_turns_without_a_macro_prompt() {
    let root = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    let transcript = save_transcript(root.path(), &id);
    append_turn(&transcript, "first", "historical prompt");
    let (adapter, mut output) = test_adapter(root.path());
    adapter
        .load_session(
            serde_json::from_value(json!({"sessionId":id, "cwd":root.path(), "mcpServers":[]}))
                .unwrap(),
        )
        .await
        .unwrap();
    let history: Vec<_> = std::iter::from_fn(|| output.try_recv().ok()).collect();
    assert_eq!(history.len(), 3);
    assert_eq!(
        history[0]["params"]["update"]["content"]["text"],
        "historical prompt"
    );
    assert_eq!(history[2]["method"], "_session/turn_complete");
    append_turn(&transcript, "second", "local prompt");
    append_turn(&transcript, "third", "another local prompt");
    let mut live = Vec::new();
    for _ in 0..6 {
        live.push(
            tokio::time::timeout(Duration::from_secs(2), output.recv())
                .await
                .unwrap()
                .unwrap(),
        );
    }
    assert_eq!(
        live[0]["params"]["update"]["content"]["text"],
        "local prompt"
    );
    assert_eq!(live[2]["method"], "_session/turn_complete");
    assert_eq!(
        live[3]["params"]["update"]["content"]["text"],
        "another local prompt"
    );
    assert_eq!(live[5]["method"], "_session/turn_complete");
    assert!(
        tokio::time::timeout(Duration::from_millis(400), output.recv())
            .await
            .is_err()
    );
    adapter.shutdown.cancel();
}

#[tokio::test]
async fn restore_rejects_a_different_workspace_or_agent() {
    let root = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    save_transcript(root.path(), &id);
    let (adapter, mut output) = test_adapter(root.path());
    assert!(
        adapter
            .load_session(
                serde_json::from_value(json!({"sessionId":id,"cwd":"/other", "mcpServers":[]}))
                    .unwrap()
            )
            .await
            .is_err()
    );
    assert!(output.try_recv().is_err());
    let mut record = adapter.store.load(&id).unwrap();
    record.kind = TuiAgent::Codex;
    adapter.store.save(&record).unwrap();
    assert!(
        adapter
            .load_session(
                serde_json::from_value(json!({"sessionId":id,"cwd":root.path(),"mcpServers":[]}))
                    .unwrap()
            )
            .await
            .is_err()
    );
}

#[tokio::test]
async fn observer_waits_until_the_macro_prompt_response_has_been_sent() {
    let root = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    let transcript = save_transcript(root.path(), &id);
    let (adapter, mut output) = test_adapter(root.path());
    adapter
        .load_session(
            serde_json::from_value(json!({"sessionId":id,"cwd":root.path(),"mcpServers":[]}))
                .unwrap(),
        )
        .await
        .unwrap();
    let session = adapter.session(&SessionId::new(id.clone())).unwrap();
    session.prompt_pending.store(true, Ordering::SeqCst);
    append_turn(&transcript, "first", "local prompt");
    assert!(
        tokio::time::timeout(Duration::from_millis(400), output.recv())
            .await
            .is_err()
    );
    session.prompt_pending.store(false, Ordering::SeqCst);
    let update = tokio::time::timeout(Duration::from_secs(2), output.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        update["params"]["update"]["content"]["text"],
        "local prompt"
    );
    adapter.shutdown.cancel();
}

#[tokio::test]
async fn a_live_native_session_does_not_pretend_to_change_its_model() {
    let root = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    save_transcript(root.path(), &id);
    let (adapter, _) = test_adapter(root.path());
    adapter
        .load_session(
            serde_json::from_value(json!({"sessionId":id,"cwd":root.path(),"mcpServers":[]}))
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        adapter
            .request(
                "session/set_config_option",
                json!({"sessionId":id,"configId":"model","value":"opus"})
            )
            .await
            .is_err()
    );
    assert_eq!(adapter.store.load(&id).unwrap().model, "sonnet");
    adapter.shutdown.cancel();
}

#[tokio::test]
async fn an_unconfirmed_submission_never_sends_an_extra_enter_or_reports_success() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = tempfile::tempdir().unwrap();
    let calls = root.path().join("calls");
    let script = root.path().join("herdr");
    std::fs::write(&script, format!("#!/bin/sh\nprintf '%s\\n' \"$*\" >> {}\nprintf '%s\\n' '{{\"result\":{{\"agent\":{{\"agent_status\":\"idle\"}}}}}}'\n", shell_words::quote(&calls.to_string_lossy()))).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    save_transcript(root.path(), &id);
    let (adapter, _) = test_adapter(root.path());
    adapter
        .load_session(
            serde_json::from_value(json!({"sessionId":id,"cwd":root.path(),"mcpServers":[]}))
                .unwrap(),
        )
        .await
        .unwrap();
    let session = adapter.session(&SessionId::new(id.clone())).unwrap();
    let mut guard = session.live.lock().await;
    let error = adapter
        .follow(
            &HerdrCli::new(script, None),
            &session,
            guard.as_mut().unwrap(),
            &CancellationToken::new(),
            false,
        )
        .await
        .unwrap_err();
    assert!(error.message.contains("did not confirm"));
    assert!(
        !std::fs::read_to_string(calls)
            .unwrap()
            .contains("send-keys")
    );
    adapter.shutdown.cancel();
}

/// Claude Code in vim editor mode spends the first Esc leaving insert mode;
/// the turn keeps running until the second.
#[tokio::test]
async fn a_cancelled_turn_presses_esc_until_the_native_agent_stops() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = tempfile::tempdir().unwrap();
    let presses = root.path().join("presses");
    let script = root.path().join("herdr");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\npresses={}\ncase \"$2\" in\n  send-keys) printf '%s\\n' \"$4\" >> \"$presses\";;\n  get) if [ \"$(wc -l < \"$presses\" 2>/dev/null || echo 0)\" -ge 2 ]; then status=done; else status=working; fi\n       printf '{{\"result\":{{\"agent\":{{\"agent_status\":\"%s\"}}}}}}\\n' \"$status\";;\n  *) exit 2;;\nesac\n",
            shell_words::quote(&presses.to_string_lossy())
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    save_transcript(root.path(), &id);
    let (adapter, _) = test_adapter(root.path());
    adapter
        .load_session(
            serde_json::from_value(json!({"sessionId":id,"cwd":root.path(),"mcpServers":[]}))
                .unwrap(),
        )
        .await
        .unwrap();
    let session = adapter.session(&SessionId::new(id.clone())).unwrap();
    let mut guard = session.live.lock().await;
    let cancel = CancellationToken::new();
    cancel.cancel();

    let stop = adapter
        .follow(
            &HerdrCli::new(script, None),
            &session,
            guard.as_mut().unwrap(),
            &cancel,
            false,
        )
        .await
        .unwrap();

    assert_eq!(stop, StopReason::Cancelled);
    assert_eq!(std::fs::read_to_string(presses).unwrap(), "esc\nesc\n");
    adapter.shutdown.cancel();
}

#[test]
fn configured_models_are_advertised_even_when_not_in_the_builtin_catalog() {
    let options = config_options(TuiAgent::Codex, "custom-model");
    assert_eq!(options[0]["currentValue"], "custom-model");
    assert!(
        options[0]["options"]
            .as_array()
            .unwrap()
            .iter()
            .any(|option| option["value"] == "custom-model")
    );
}

#[tokio::test]
async fn commands_are_advertised_after_successful_new_and_load_responses() {
    let root = tempfile::tempdir().unwrap();
    let (adapter, mut output) = test_adapter(root.path());
    adapter
        .respond_to_request(
            RequestId::Number(1),
            "session/new",
            json!({"cwd":root.path(), "mcpServers":[]}),
        )
        .await;
    let response = output.try_recv().unwrap();
    let id = response["result"]["sessionId"].as_str().unwrap();
    assert_eq!(response["id"], 1);
    let commands = output.try_recv().unwrap();
    assert_eq!(commands["params"]["sessionId"], id);
    assert_eq!(
        commands["params"]["update"]["sessionUpdate"],
        "available_commands_update"
    );
    assert!(output.try_recv().is_err());

    adapter
        .respond_to_request(
            RequestId::Number(2),
            "session/load",
            json!({"sessionId":id, "cwd":root.path(), "mcpServers":[]}),
        )
        .await;
    assert_eq!(output.try_recv().unwrap()["id"], 2);
    assert_eq!(output.try_recv().unwrap(), commands);
    assert_eq!(
        output.try_recv().unwrap(),
        json!({"jsonrpc":"2.0", "method":"_session/credential_stale", "params":{"sessionId":id, "stale":false}})
    );
    assert!(output.try_recv().is_err());

    adapter
        .respond_to_request(
            RequestId::Number(3),
            "session/load",
            json!({"sessionId":id, "cwd":"/wrong", "mcpServers":[]}),
        )
        .await;
    assert!(output.try_recv().unwrap().get("error").is_some());
    assert!(output.try_recv().is_err());
    adapter.shutdown.cancel();
}

#[tokio::test]
async fn native_controls_submit_once_and_acknowledge_delivery_without_a_model_turn() {
    for (kind, command) in [
        (TuiAgent::Claude, "/fast"),
        (TuiAgent::Claude, "/fast on"),
        (TuiAgent::Claude, "/fast off"),
        (TuiAgent::Codex, "/fast"),
        (TuiAgent::Codex, "/ultrafast"),
        (TuiAgent::Claude, "/effort"),
        (TuiAgent::Claude, "/effort high"),
        (TuiAgent::Claude, "/effort auto"),
        (TuiAgent::Claude, "/effort status"),
        (TuiAgent::Codex, "/model"),
    ] {
        for reject in [false, true] {
            check_control_delivery(kind, command, reject).await;
        }
    }
}

async fn check_control_delivery(kind: TuiAgent, command: &str, reject: bool) {
    use std::os::unix::fs::PermissionsExt as _;
    let root = tempfile::tempdir().unwrap();
    let calls = root.path().join("calls");
    let script = root.path().join("herdr");
    let exit_code = if reject { 1 } else { 0 };
    std::fs::write(&script, format!(
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> {}\ncase \"$2\" in\n  get) printf '%s\\n' '{{\"result\":{{\"agent\":{{\"agent_status\":\"idle\"}}}}}}';;\n  prompt) exit {exit_code};;\n  *) exit 2;;\nesac\n",
        shell_words::quote(&calls.to_string_lossy()),
    )).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    save_transcript(root.path(), &id);
    let (mut adapter, mut output) = test_adapter(root.path());
    let adapter_mut = Arc::get_mut(&mut adapter).unwrap();
    adapter_mut.herdr = Some(HerdrCli::new(script, None));
    adapter_mut.options.kind = kind;
    let mut record = adapter.store.load(&id).unwrap();
    record.kind = kind;
    adapter.store.save(&record).unwrap();
    adapter
        .load_session(
            serde_json::from_value(json!({"sessionId":id,"cwd":root.path(),"mcpServers":[]}))
                .unwrap(),
        )
        .await
        .unwrap();
    // Loading may inspect the native footer; only command delivery is under test.
    std::fs::write(&calls, "").unwrap();
    let session = adapter.session(&SessionId::new(id.clone())).unwrap();
    let outcome = tokio::time::timeout(Duration::from_secs(2), adapter.prompt(&session, command))
        .await
        .expect("native controls do not wait for transcript output");
    if reject {
        assert!(outcome.is_err());
        assert!(
            output.try_recv().is_err(),
            "failed delivery must not be acknowledged"
        );
    } else {
        assert_eq!(outcome.unwrap(), StopReason::EndTurn);
        let acknowledgment = output.try_recv().unwrap();
        assert_eq!(
            acknowledgment["params"]["update"]["sessionUpdate"],
            "agent_message_chunk"
        );
        assert!(
            acknowledgment["params"]["update"]["content"]["text"]
                .as_str()
                .unwrap()
                .starts_with(&format!("Sent `{command}`"))
        );
        assert!(output.try_recv().is_err());
    }
    let name = agent_name(&id);
    let settings_read = if kind == TuiAgent::Codex {
        format!("agent get {name}\nagent read {name} --source visible\n")
    } else {
        String::new()
    };
    assert_eq!(
        std::fs::read_to_string(calls).unwrap(),
        format!("agent get {name}\n{settings_read}agent prompt {name} {command}\n")
    );
    assert!(lock(&session.cancel).is_none());
    assert_eq!(adapter.store.load(&id).unwrap().native_id, Some(id));
    adapter.shutdown.cancel();
}

#[tokio::test]
async fn an_agent_waits_for_a_shell_still_loading_its_environment() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = tempfile::tempdir().unwrap();
    let script = root.path().join("herdr");
    std::fs::write(
        &script,
        format!(
            r#"#!/bin/sh
cd {}
case "$1:$2" in
  workspace:create) printf '{{"result":{{"root_pane":{{"tab_id":"w1:t1","pane_id":"w1:p1"}}}}}}\n' ;;
  agent:start)
    printf x >> starts
    [ "$(wc -c < starts)" -ge 3 ] && exit 0
    printf '{{"error":{{"code":"agent_pane_busy","message":"agent target pane w1:p1 is not an available shell"}}}}\n' >&2
    exit 1 ;;
  *) exit 1 ;;
esac
"#,
            shell_words::quote(&root.path().to_string_lossy())
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let (adapter, _) = test_adapter(root.path());
    let created = adapter
        .new_session(serde_json::from_value(json!({"cwd":root.path(),"mcpServers":[]})).unwrap())
        .unwrap();
    let session = adapter
        .session(&serde_json::from_value(json!(created["sessionId"])).unwrap())
        .unwrap();

    adapter
        .launch(&HerdrCli::new(script, None), &session, "hello")
        .await
        .unwrap();

    assert_eq!(
        std::fs::read_to_string(root.path().join("starts")).unwrap(),
        "xxx"
    );
    adapter.shutdown.cancel();
}

#[tokio::test]
async fn a_late_codex_item_never_answers_a_waiting_macro_prompt() {
    use std::io::Write as _;
    let root = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    let transcript = root.path().join("rollout.jsonl");
    std::fs::write(&transcript, "").unwrap();
    Store(root.path().to_owned())
        .save(&Record {
            version: 1,
            id: id.clone(),
            kind: TuiAgent::Codex,
            cwd: root.path().to_owned(),
            model: "gpt-5".into(),
            native_id: None,
            transcript: Some(transcript.clone()),
            started: 1,
        })
        .unwrap();
    let (mut adapter, mut output) = test_adapter(root.path());
    Arc::get_mut(&mut adapter).unwrap().options.kind = TuiAgent::Codex;
    adapter
        .load_session(
            serde_json::from_value(json!({"sessionId":id, "cwd":root.path(), "mcpServers":[]}))
                .unwrap(),
        )
        .await
        .unwrap();
    while output.try_recv().is_ok() {}
    let session = adapter.session(&SessionId::new(id.clone())).unwrap();
    session.prompt_pending.store(true, Ordering::SeqCst);
    // Held throughout, so the observer stays out of the way.
    let mut guard = session.live.lock().await;
    let live = guard.as_mut().unwrap();
    let append = |payload: Value| {
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&transcript)
            .unwrap();
        writeln!(file, "{}", json!({"type":"event_msg", "payload":payload})).unwrap();
    };
    let late = |id: &str| {
        json!({"type":"item_completed", "item":{"type":"CommandExecution", "id":id,
            "command":["bash","-lc","bun run type-check"], "status":"completed", "exit_code":0}})
    };

    // Submitted, but Codex has not started the prompt's turn yet.
    append(late("exec-1"));
    assert_eq!(
        adapter.forward(&session, live, &mut None).unwrap(),
        (true, None)
    );
    assert_eq!(
        output.try_recv().unwrap()["params"]["update"]["toolCallId"],
        "exec-1"
    );
    assert!(output.try_recv().is_err());

    append(json!({"type":"task_started"}));
    append(
        json!({"type":"item_completed", "item":{"type":"AgentMessage", "id":"m1", "content":[{"type":"Text", "text":"Done."}]}}),
    );
    append(json!({"type":"task_complete"}));
    assert_eq!(
        adapter.forward(&session, live, &mut None).unwrap(),
        (true, Some(StopReason::EndTurn))
    );
    while output.try_recv().is_ok() {}

    // With no prompt waiting, the late item is a finished turn of its own.
    session.prompt_pending.store(false, Ordering::SeqCst);
    append(late("exec-2"));
    assert_eq!(
        adapter.forward(&session, live, &mut None).unwrap(),
        (true, None)
    );
    assert_eq!(
        output.try_recv().unwrap()["params"]["update"]["toolCallId"],
        "exec-2"
    );
    assert_eq!(
        output.try_recv().unwrap()["method"],
        "_session/turn_complete"
    );
    adapter.shutdown.cancel();
}

/// A herdr whose agent status is the `status` file. Typing a prompt starts
/// a turn that the transcript records as already answered.
fn queueing_herdr(root: &Path, transcript: &Path, status: &str) -> HerdrCli {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::write(root.join("status"), status).unwrap();
    std::fs::write(
        root.join("macro-turn"),
        format!(
            "{}\n{}\n",
            json!({"type":"user", "uuid":"macro-user", "message":{"content":"from macro"}}),
            json!({"type":"assistant", "uuid":"macro-agent", "message":{"content":[{"type":"text", "text":"answered"}], "stop_reason":"end_turn"}}),
        ),
    )
    .unwrap();
    let script = root.join("herdr");
    std::fs::write(
        &script,
        format!(
            r#"#!/bin/sh
cd {}
printf '%s\n' "$*" >> calls
case "$1:$2" in
  agent:get) printf '{{"result":{{"agent":{{"agent_status":"%s","state_change_seq":1}}}}}}\n' "$(cat status)" ;;
  agent:read) if [ "$(cat status)" = blocked ]; then cat dialog; fi ;;
  agent:send-keys) printf idle > status ;;
  agent:prompt) printf working > status; cat macro-turn >> {} ;;
  *) exit 1 ;;
esac
"#,
            shell_words::quote(&root.to_string_lossy()),
            shell_words::quote(&transcript.to_string_lossy()),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    HerdrCli::new(script, None)
}

#[tokio::test]
async fn a_prompt_to_a_busy_native_session_waits_for_its_turn_then_submits() {
    use std::io::Write as _;
    let root = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    let transcript = save_transcript(root.path(), &id);
    let (mut adapter, mut output) = test_adapter(root.path());
    Arc::get_mut(&mut adapter).unwrap().herdr =
        Some(queueing_herdr(root.path(), &transcript, "working"));
    adapter
        .load_session(
            serde_json::from_value(json!({"sessionId":id,"cwd":root.path(),"mcpServers":[]}))
                .unwrap(),
        )
        .await
        .unwrap();
    let session = adapter.session(&SessionId::new(id.clone())).unwrap();
    session.prompt_pending.store(true, Ordering::SeqCst);
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&transcript)
        .unwrap();
    writeln!(
        file,
        "{}",
        json!({"type":"user", "uuid":"local-user", "message":{"content":"typed in herdr"}})
    )
    .unwrap();

    let prompt = tokio::spawn({
        let adapter = adapter.clone();
        let session = session.clone();
        async move { adapter.prompt(&session, "from macro").await }
    });
    let mut next = async || {
        tokio::time::timeout(Duration::from_secs(5), output.recv())
            .await
            .unwrap()
            .unwrap()
    };
    // The native turn keeps streaming while the Macro prompt waits for it.
    assert_eq!(
        next().await["params"]["update"]["content"]["text"],
        "typed in herdr"
    );
    std::fs::write(root.path().join("status"), "idle").unwrap();
    writeln!(file, "{}", json!({"type":"assistant", "uuid":"local-agent", "message":{"content":[{"type":"text", "text":"local answer"}], "stop_reason":"end_turn"}})).unwrap();
    assert_eq!(
        next().await["params"]["update"]["content"]["text"],
        "local answer"
    );
    assert_eq!(next().await["method"], "_session/turn_complete");
    assert_eq!(
        next().await["params"]["update"]["content"]["text"],
        "from macro"
    );
    assert_eq!(
        next().await["params"]["update"]["content"]["text"],
        "answered"
    );
    assert_eq!(prompt.await.unwrap().unwrap(), StopReason::EndTurn);
    let name = agent_name(&id);
    let calls = std::fs::read_to_string(root.path().join("calls")).unwrap();
    assert_eq!(
        calls
            .matches(&format!("agent prompt {name} from macro\n"))
            .count(),
        1
    );
    adapter.shutdown.cancel();
}

#[tokio::test]
async fn a_stop_while_a_prompt_waits_reports_it_was_never_delivered() {
    use std::io::Write as _;
    let root = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    let transcript = save_transcript(root.path(), &id);
    let (mut adapter, mut output) = test_adapter(root.path());
    Arc::get_mut(&mut adapter).unwrap().herdr =
        Some(queueing_herdr(root.path(), &transcript, "working"));
    adapter
        .load_session(
            serde_json::from_value(json!({"sessionId":id,"cwd":root.path(),"mcpServers":[]}))
                .unwrap(),
        )
        .await
        .unwrap();
    let session = adapter.session(&SessionId::new(id.clone())).unwrap();
    session.prompt_pending.store(true, Ordering::SeqCst);
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&transcript)
        .unwrap();
    writeln!(
        file,
        "{}",
        json!({"type":"user", "uuid":"local-user", "message":{"content":"typed in herdr"}})
    )
    .unwrap();

    let prompt = tokio::spawn({
        let adapter = adapter.clone();
        async move {
            adapter
                .respond_to_request(
                    RequestId::Str("prompt-1".to_owned()),
                    "session/prompt",
                    json!({"sessionId":id, "prompt":[{"type":"text", "text":"from macro"}]}),
                )
                .await;
        }
    });
    let mut next = async || {
        tokio::time::timeout(Duration::from_secs(5), output.recv())
            .await
            .unwrap()
            .unwrap()
    };
    // The prompt is waiting behind the native turn when Stop arrives.
    assert_eq!(
        next().await["params"]["update"]["content"]["text"],
        "typed in herdr"
    );
    adapter.cancel(&SessionId::new(session.id.clone()));
    prompt.await.unwrap();

    let response = next().await;
    assert_eq!(response["id"], "prompt-1");
    assert_eq!(response["error"]["data"]["kind"], "prompt_not_delivered");
    let calls = std::fs::read_to_string(root.path().join("calls")).unwrap();
    assert!(calls.contains(&format!(
        "agent send-keys {} esc\n",
        agent_name(&session.id)
    )));
    assert!(!calls.contains("agent prompt"));
    adapter.shutdown.cancel();
}

#[tokio::test]
async fn a_prompt_dismisses_the_exit_confirmation_a_second_ctrl_c_left() {
    let root = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    let transcript = save_transcript(root.path(), &id);
    std::fs::write(
        root.path().join("dialog"),
        "  Background work is running\n  ❯ 1. Exit and stop tasks\n    2. Move to background and exit\n    3. Stay\n  Enter to confirm · Esc to cancel\n",
    )
    .unwrap();
    let (mut adapter, _output) = test_adapter(root.path());
    Arc::get_mut(&mut adapter).unwrap().herdr =
        Some(queueing_herdr(root.path(), &transcript, "blocked"));
    adapter
        .load_session(
            serde_json::from_value(json!({"sessionId":id,"cwd":root.path(),"mcpServers":[]}))
                .unwrap(),
        )
        .await
        .unwrap();
    let session = adapter.session(&SessionId::new(id.clone())).unwrap();
    session.prompt_pending.store(true, Ordering::SeqCst);

    let outcome = tokio::time::timeout(
        Duration::from_secs(5),
        adapter.prompt(&session, "from macro"),
    )
    .await
    .unwrap();

    assert_eq!(outcome.unwrap(), StopReason::EndTurn);
    let name = agent_name(&id);
    let calls = std::fs::read_to_string(root.path().join("calls")).unwrap();
    let stayed = calls
        .find(&format!("agent send-keys {name} esc\n"))
        .unwrap();
    let prompted = calls
        .find(&format!("agent prompt {name} from macro\n"))
        .unwrap();
    assert!(stayed < prompted);
    adapter.shutdown.cancel();
}

#[tokio::test]
async fn session_list_names_stored_sessions_whose_herdr_agent_still_runs() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = tempfile::tempdir().unwrap();
    let script = root.path().join("herdr");
    std::fs::write(&script, include_str!("fixtures/live_herdr.sh")).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let store = Store(root.path().to_owned());
    for (id, kind, started) in [
        ("11111111-1111-4111-8111-111111111111", TuiAgent::Claude, 2),
        ("22222222-2222-4222-8222-222222222222", TuiAgent::Claude, 1),
        ("33333333-3333-4333-8333-333333333333", TuiAgent::Claude, 0),
        ("44444444-4444-4444-8444-444444444444", TuiAgent::Codex, 0),
    ] {
        store
            .save(&Record {
                version: 1,
                id: id.to_owned(),
                kind,
                cwd: root.path().to_owned(),
                model: "sonnet".into(),
                native_id: None,
                transcript: None,
                started,
            })
            .unwrap();
    }
    // Someone has been working in this one's pane: its transcript was
    // written at a known time.
    let transcript = root.path().join("worked.jsonl");
    std::fs::write(&transcript, "{}\n").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&transcript)
        .unwrap()
        .set_modified(
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_794_330_300),
        )
        .unwrap();
    let mut worked = store.load("11111111-1111-4111-8111-111111111111").unwrap();
    worked.transcript = Some(transcript);
    store.save(&worked).unwrap();
    let (mut adapter, mut output) = test_adapter(root.path());
    Arc::get_mut(&mut adapter).unwrap().herdr = Some(HerdrCli::new(script, None));

    adapter
        .respond_to_request(
            RequestId::Str("macro-connection-1".to_owned()),
            "session/list",
            json!({}),
        )
        .await;

    assert_eq!(
        output.try_recv().unwrap(),
        json!({
            "jsonrpc": "2.0",
            "id": "macro-connection-1",
            "result": {"sessions": [
                {"sessionId": "22222222-2222-4222-8222-222222222222", "cwd": root.path()},
                {
                    "sessionId": "11111111-1111-4111-8111-111111111111",
                    "cwd": root.path(),
                    "updatedAt": "2026-11-10T17:05:00Z",
                },
            ]},
        })
    );
    assert!(output.try_recv().is_err());
    assert!(lock(&adapter.sessions).is_empty());
    assert!(
        root.path().join("flaked").exists(),
        "a lookup that failed without naming the agent missing was retried"
    );
}

#[tokio::test]
async fn initialize_advertises_session_list() {
    let root = tempfile::tempdir().unwrap();
    let (adapter, _) = test_adapter(root.path());

    let initialized = adapter.request("initialize", json!({})).await.unwrap();

    assert_eq!(
        initialized["agentCapabilities"]["sessionCapabilities"]["list"],
        json!({})
    );
}

#[tokio::test]
async fn session_list_is_empty_without_herdr() {
    let root = tempfile::tempdir().unwrap();
    save_transcript(root.path(), &uuid::Uuid::now_v7().to_string());
    let (adapter, mut output) = test_adapter(root.path());

    adapter
        .respond_to_request(RequestId::Number(1), "session/list", json!({}))
        .await;

    assert_eq!(
        output.try_recv().unwrap(),
        json!({"jsonrpc": "2.0", "id": 1, "result": {"sessions": []}})
    );
}

#[tokio::test]
async fn a_closed_native_agent_is_reported_once_and_other_herdr_failures_never() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = tempfile::tempdir().unwrap();
    let not_found = root.path().join("not-found");
    std::fs::write(
        &not_found,
        "#!/bin/sh\nprintf '%s\\n' '{\"error\":{\"code\":\"agent_not_found\",\"message\":\"no agent\"}}' >&2\nexit 1\n",
    )
    .unwrap();
    let unreachable = root.path().join("unreachable");
    std::fs::write(
        &unreachable,
        "#!/bin/sh\nprintf '%s\\n' 'could not connect to the herdr socket' >&2\nexit 1\n",
    )
    .unwrap();
    let running = root.path().join("running");
    std::fs::write(
        &running,
        "#!/bin/sh\nprintf '%s\\n' '{\"result\":{\"agent\":{\"agent_status\":\"idle\",\"state_change_seq\":1}}}'\n",
    )
    .unwrap();
    for script in [&not_found, &unreachable, &running] {
        std::fs::set_permissions(script, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let id = uuid::Uuid::new_v4().to_string();
    save_transcript(root.path(), &id);
    let (adapter, mut output) = test_adapter(root.path());
    adapter
        .load_session(
            serde_json::from_value(json!({"sessionId":id,"cwd":root.path(),"mcpServers":[]}))
                .unwrap(),
        )
        .await
        .unwrap();
    let session = adapter.session(&SessionId::new(id.clone())).unwrap();
    let mut guard = session.live.lock().await;
    let live = guard.as_mut().unwrap();

    // Restored with its agent already gone, as after herdr itself restarted.
    adapter
        .report_if_closed(&HerdrCli::new(&not_found, None), &session, live)
        .await;
    assert!(output.try_recv().is_err());

    adapter
        .report_if_closed(&HerdrCli::new(&running, None), &session, live)
        .await;
    adapter
        .report_if_closed(&HerdrCli::new(&unreachable, None), &session, live)
        .await;
    assert!(output.try_recv().is_err());

    adapter
        .report_if_closed(&HerdrCli::new(&not_found, None), &session, live)
        .await;
    assert_eq!(
        output.try_recv().unwrap(),
        json!({"jsonrpc":"2.0", "method":"_session/closed", "params":{"sessionId":id}})
    );

    adapter
        .report_if_closed(&HerdrCli::new(&not_found, None), &session, live)
        .await;
    assert!(output.try_recv().is_err());
    adapter.shutdown.cancel();
}

#[tokio::test]
async fn a_local_turn_without_a_transcript_ending_settles_once_herdr_is_idle() {
    use std::io::Write as _;
    let root = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    let transcript = save_transcript(root.path(), &id);
    let (mut adapter, mut output) = test_adapter(root.path());
    Arc::get_mut(&mut adapter).unwrap().herdr =
        Some(queueing_herdr(root.path(), &transcript, "working"));
    adapter
        .load_session(
            serde_json::from_value(json!({"sessionId":id,"cwd":root.path(),"mcpServers":[]}))
                .unwrap(),
        )
        .await
        .unwrap();
    // A turn typed in the TUI whose CLI exits before answering: the
    // transcript never records its end.
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&transcript)
        .unwrap();
    writeln!(
        file,
        "{}",
        json!({"type":"user", "uuid":"local-user", "message":{"content":"typed in herdr"}})
    )
    .unwrap();
    let prompt = tokio::time::timeout(Duration::from_secs(2), output.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        prompt["params"]["update"]["content"]["text"],
        "typed in herdr"
    );
    // Still working natively: the turn stays open past the quiet period.
    assert!(
        tokio::time::timeout(SETTLED_QUIET + Duration::from_secs(2), output.recv())
            .await
            .is_err()
    );
    std::fs::write(root.path().join("status"), "idle").unwrap();
    let settled = tokio::time::timeout(Duration::from_secs(8), output.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(settled["method"], "_session/turn_complete");
    assert_eq!(settled["params"]["outcome"]["kind"], "finished");
    // Ended once, not again on every idle check.
    assert!(
        tokio::time::timeout(Duration::from_secs(5), output.recv())
            .await
            .is_err()
    );
    adapter.shutdown.cancel();
}

/// A herdr whose agent status is the `status` file and never changes on its
/// own, like Claude Code reporting `working` while a background shell runs.
/// Esc records the turn as interrupted in the transcript; typing a prompt
/// records a turn that is already answered. Typing also moves `next-status`
/// to `status`, and `then-status` to `status` after the next status read.
fn background_herdr(root: &Path, transcript: &Path, session: &str, status: &str) -> HerdrCli {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::write(root.join("status"), status).unwrap();
    std::fs::write(
        root.join("macro-turn"),
        format!(
            "{}\n{}\n",
            json!({"type":"user", "uuid":"macro-user", "message":{"content":"from macro"}}),
            json!({"type":"assistant", "uuid":"macro-agent", "message":{"content":[{"type":"text", "text":"answered"}], "stop_reason":"end_turn"}}),
        ),
    )
    .unwrap();
    std::fs::write(
        root.join("interrupted"),
        format!(
            "{}\n",
            json!({"type":"user", "uuid":"interrupted", "message":{"content":"[Request interrupted by user]"}})
        ),
    )
    .unwrap();
    let script = root.join("herdr");
    std::fs::write(
        &script,
        format!(
            r#"#!/bin/sh
cd {root}
printf '%s\n' "$*" >> calls
case "$1:$2" in
  agent:get) printf '{{"result":{{"agent":{{"agent_status":"%s","state_change_seq":1,"agent_session":{{"value":"{session}"}}}}}}}}\n' "$(cat status)"; if [ -f armed ]; then mv armed status; fi ;;
  agent:read) if [ "$(cat status)" = blocked ]; then cat dialog; fi ;;
  agent:send-keys) cat interrupted >> {transcript} ;;
  agent:prompt) cat macro-turn >> {transcript}; if [ -f next-status ]; then cp next-status status; fi; if [ -f then-status ]; then mv then-status armed; fi ;;
  *) exit 1 ;;
esac
"#,
            root = shell_words::quote(&root.to_string_lossy()),
            transcript = shell_words::quote(&transcript.to_string_lossy()),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    HerdrCli::new(script, None)
}

fn append_line(path: &Path, line: &Value) {
    use std::io::Write as _;
    let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    writeln!(file, "{line}").unwrap();
}

fn herdr_calls(root: &Path) -> String {
    std::fs::read_to_string(root.join("calls")).unwrap_or_default()
}

/// A session loaded on [`background_herdr`] with `history` in its
/// transcript, and the transcript's path.
struct BackgroundSession {
    adapter: Arc<Adapter>,
    session: Arc<Session>,
    output: mpsc::UnboundedReceiver<Value>,
    transcript: PathBuf,
}

async fn background_session(
    root: &Path,
    status: &str,
    history: impl FnOnce(&Path),
) -> BackgroundSession {
    let id = uuid::Uuid::new_v4().to_string();
    let transcript = save_transcript(root, &id);
    history(&transcript);
    let (mut adapter, mut output) = test_adapter(root);
    Arc::get_mut(&mut adapter).unwrap().herdr =
        Some(background_herdr(root, &transcript, &id, status));
    adapter
        .load_session(
            serde_json::from_value(json!({"sessionId":id, "cwd":root, "mcpServers":[]})).unwrap(),
        )
        .await
        .unwrap();
    while output.try_recv().is_ok() {}
    let session = adapter.session(&SessionId::new(id.clone())).unwrap();
    BackgroundSession {
        adapter,
        session,
        output,
        transcript,
    }
}

/// Claude Code reports `working` after its turn while a background shell
/// runs. The transcript's turn end frees it, and the Macro prompt's own turn
/// ends from the transcript although the status never changes.
#[tokio::test]
async fn a_prompt_is_typed_at_once_when_only_background_work_keeps_herdr_working() {
    let root = tempfile::tempdir().unwrap();
    let BackgroundSession {
        adapter, session, ..
    } = background_session(root.path(), "working", |transcript| {
        append_turn(transcript, "first", "start a dev server in the background");
    })
    .await;
    session.prompt_pending.store(true, Ordering::SeqCst);

    let outcome = tokio::time::timeout(
        Duration::from_secs(3),
        adapter.prompt(&session, "from macro"),
    )
    .await
    .expect("the prompt was held behind background work");

    assert_eq!(outcome.unwrap(), StopReason::EndTurn);
    let calls = herdr_calls(root.path());
    assert_eq!(
        calls
            .matches(&format!(
                "agent prompt {} from macro\n",
                agent_name(&session.id)
            ))
            .count(),
        1
    );
    assert!(!calls.contains("send-keys"));
    adapter.shutdown.cancel();
}

#[tokio::test]
async fn a_prompt_waits_for_a_running_turn_until_the_transcript_ends_it() {
    let root = tempfile::tempdir().unwrap();
    let BackgroundSession {
        adapter,
        session,
        mut output,
        transcript,
    } = background_session(root.path(), "working", |transcript| {
        append_line(
            transcript,
            &json!({"type":"user", "uuid":"local-user", "message":{"content":"typed in herdr"}}),
        );
    })
    .await;
    session.prompt_pending.store(true, Ordering::SeqCst);

    let prompt = tokio::spawn({
        let adapter = adapter.clone();
        let session = session.clone();
        async move { adapter.prompt(&session, "from macro").await }
    });
    // Mid-turn, the prompt waits, however long the status reads `working`.
    tokio::time::sleep(SETTLED_QUIET).await;
    assert!(!herdr_calls(root.path()).contains("agent prompt"));
    append_line(
        &transcript,
        &json!({"type":"assistant", "uuid":"local-agent", "message":{"content":[{"type":"text", "text":"local answer"}], "stop_reason":"end_turn"}}),
    );
    let outcome = tokio::time::timeout(Duration::from_secs(5), prompt)
        .await
        .expect("the prompt was not typed after the transcript ended the turn")
        .unwrap();

    assert_eq!(outcome.unwrap(), StopReason::EndTurn);
    let texts: Vec<_> = std::iter::from_fn(|| output.try_recv().ok())
        .filter_map(|message| {
            message["params"]["update"]["content"]["text"]
                .as_str()
                .map(str::to_owned)
        })
        .collect();
    assert_eq!(texts, ["local answer", "from macro", "answered"]);
    adapter.shutdown.cancel();
}

#[tokio::test]
async fn a_dialog_holds_a_prompt_even_after_the_transcripts_turn_end() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(
        root.path().join("dialog"),
        "  Do you want to proceed?\n  ❯ 1. Yes\n    2. No\n",
    )
    .unwrap();
    let BackgroundSession {
        adapter, session, ..
    } = background_session(root.path(), "blocked", |transcript| {
        append_turn(transcript, "first", "earlier prompt");
    })
    .await;
    session.prompt_pending.store(true, Ordering::SeqCst);

    let prompt = tokio::spawn({
        let adapter = adapter.clone();
        let session = session.clone();
        async move { adapter.prompt(&session, "from macro").await }
    });
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!herdr_calls(root.path()).contains("agent prompt"));
    std::fs::write(root.path().join("status"), "idle").unwrap();
    let outcome = tokio::time::timeout(Duration::from_secs(10), prompt)
        .await
        .expect("the prompt was not typed once the dialog closed")
        .unwrap();

    assert_eq!(outcome.unwrap(), StopReason::EndTurn);
    adapter.shutdown.cancel();
}

/// Esc at an idle Claude Code prompt opens its rewind menu: once the
/// transcript records the interruption, no further Esc follows, although
/// background work keeps the status `working`.
#[tokio::test]
async fn a_stop_with_background_work_running_presses_esc_once() {
    let root = tempfile::tempdir().unwrap();
    let BackgroundSession {
        adapter, session, ..
    } = background_session(root.path(), "working", |transcript| {
        append_line(
            transcript,
            &json!({"type":"user", "uuid":"local-user", "message":{"content":"typed in herdr"}}),
        );
    })
    .await;
    let herdr = adapter.herdr.clone().unwrap();
    let mut guard = session.live.lock().await;
    let cancel = CancellationToken::new();
    cancel.cancel();

    let stop = adapter
        .follow(&herdr, &session, guard.as_mut().unwrap(), &cancel, true)
        .await
        .unwrap();

    assert_eq!(stop, StopReason::Cancelled);
    assert_eq!(herdr_calls(root.path()).matches("send-keys").count(), 1);
    adapter.shutdown.cancel();
}

#[tokio::test]
async fn stopping_an_observed_turn_presses_nothing_once_the_transcript_ended_it() {
    let root = tempfile::tempdir().unwrap();
    let BackgroundSession {
        adapter,
        session,
        mut output,
        transcript,
    } = background_session(root.path(), "working", |transcript| {
        append_turn(transcript, "first", "typed in herdr");
    })
    .await;
    let mut next = async || {
        tokio::time::timeout(Duration::from_secs(5), output.recv())
            .await
            .unwrap()
            .unwrap()
    };

    adapter.cancel(&SessionId::new(session.id.clone()));
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!herdr_calls(root.path()).contains("send-keys"));

    // A turn still running is interrupted, once, and ends once.
    append_line(
        &transcript,
        &json!({"type":"user", "uuid":"second-user", "message":{"content":"another prompt"}}),
    );
    assert_eq!(
        next().await["params"]["update"]["content"]["text"],
        "another prompt"
    );
    adapter.cancel(&SessionId::new(session.id.clone()));
    let ended = next().await;
    assert_eq!(ended["method"], "_session/turn_complete");
    assert_eq!(ended["params"]["outcome"]["kind"], "cancelled");
    assert_eq!(herdr_calls(root.path()).matches("send-keys").count(), 1);
    // The observer saw the turn open; it must not settle it again.
    std::fs::write(root.path().join("status"), "idle").unwrap();
    assert!(
        tokio::time::timeout(SETTLED_QUIET + Duration::from_secs(3), output.recv())
            .await
            .is_err()
    );
    adapter.shutdown.cancel();
}

/// `/compact` writes no transcript turn; its `working` status alone confirms
/// it took the prompt, even right after the transcript's last turn end.
#[tokio::test]
async fn a_slash_command_without_a_transcript_turn_ends_once_herdr_is_idle() {
    let root = tempfile::tempdir().unwrap();
    let BackgroundSession {
        adapter, session, ..
    } = background_session(root.path(), "idle", |transcript| {
        append_turn(transcript, "first", "earlier prompt");
    })
    .await;
    std::fs::write(root.path().join("macro-turn"), "").unwrap();
    // `/compact` shows only as one `working` read, then idle.
    std::fs::write(root.path().join("next-status"), "working").unwrap();
    std::fs::write(root.path().join("then-status"), "idle").unwrap();
    session.prompt_pending.store(true, Ordering::SeqCst);

    let prompt = tokio::spawn({
        let adapter = adapter.clone();
        let session = session.clone();
        async move { adapter.prompt(&session, "/compact").await }
    });
    let outcome = tokio::time::timeout(QUIET_START, prompt)
        .await
        .expect("the command's turn did not end once herdr was idle")
        .unwrap();

    assert_eq!(outcome.unwrap(), StopReason::EndTurn);
    adapter.shutdown.cancel();
}

#[tokio::test]
async fn a_session_with_an_unreadable_mcp_server_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let (adapter, _) = test_adapter(root.path());

    let error = adapter
        .request(
            "session/new",
            json!({"cwd": root.path(), "mcpServers": [{"type": "http", "name": "macro", "url": "https://x/mcp"}]}),
        )
        .await
        .unwrap_err();

    assert_eq!(error.code, ErrorCode::InvalidParams);
    assert!(lock(&adapter.sessions).is_empty());
}

/// A loaded session with a Macro prompt already running under `running`.
async fn session_with_a_running_prompt(
    root: &Path,
) -> (
    Arc<Adapter>,
    mpsc::UnboundedReceiver<Value>,
    Arc<Session>,
    PromptPending,
) {
    let id = uuid::Uuid::new_v4().to_string();
    save_transcript(root, &id);
    let (adapter, output) = test_adapter(root);
    adapter
        .load_session(
            serde_json::from_value(json!({"sessionId":id,"cwd":root,"mcpServers":[]})).unwrap(),
        )
        .await
        .unwrap();
    let session = adapter.session(&SessionId::new(id)).unwrap();
    let running = session
        .enqueue_prompt(RequestId::Str("running".to_owned()))
        .unwrap()
        .admit()
        .await
        .ok()
        .unwrap();
    (adapter, output, session, running)
}

fn prompt_params(session: &Session, text: &str) -> Value {
    json!({"sessionId": session.id, "prompt":[{"type":"text", "text": text}]})
}

/// The next line written to Macro, or `None` once the paused clock passes a
/// second with nothing written.
async fn next_line(output: &mut mpsc::UnboundedReceiver<Value>) -> Option<Value> {
    tokio::time::timeout(Duration::from_secs(1), output.recv())
        .await
        .ok()
        .flatten()
}

#[tokio::test(start_paused = true)]
async fn prompts_sent_before_the_last_one_was_answered_wait_in_order() {
    let root = tempfile::tempdir().unwrap();
    let (adapter, mut output, session, running) = session_with_a_running_prompt(root.path()).await;
    let mut requests = tokio::task::JoinSet::new();
    for id in ["second", "third"] {
        adapter.dispatch(
            &mut requests,
            RequestId::Str(id.to_owned()),
            "session/prompt".to_owned(),
            prompt_params(&session, id),
        );
    }
    // Neither is answered, nor refused, while the earlier prompt runs.
    assert_eq!(next_line(&mut output).await, None);
    assert!(session.prompt_pending.load(Ordering::SeqCst));

    drop(running);
    // Without herdr each prompt fails once it runs, which shows its turn came.
    for id in ["second", "third"] {
        let answer = next_line(&mut output).await.unwrap();
        assert_eq!(answer["id"], id);
        assert_ne!(
            answer["error"]["message"],
            "a prompt is already in progress"
        );
    }
    while requests.join_next().await.is_some() {}
    assert!(!session.prompts_queued());
}

#[tokio::test(start_paused = true)]
async fn a_prompt_resent_under_the_same_id_is_never_run_twice() {
    let root = tempfile::tempdir().unwrap();
    let (adapter, mut output, session, running) = session_with_a_running_prompt(root.path()).await;
    let mut requests = tokio::task::JoinSet::new();
    adapter.dispatch(
        &mut requests,
        RequestId::Str("running".to_owned()),
        "session/prompt".to_owned(),
        prompt_params(&session, "again"),
    );
    assert!(requests.is_empty());
    drop(running);
    // The first copy's answer settles the id; the resend writes nothing.
    assert_eq!(next_line(&mut output).await, None);
    assert!(!session.prompts_queued());
}

#[tokio::test(start_paused = true)]
async fn a_stop_drops_the_prompts_queued_behind_the_running_one() {
    let root = tempfile::tempdir().unwrap();
    let (adapter, mut output, session, running) = session_with_a_running_prompt(root.path()).await;
    let mut requests = tokio::task::JoinSet::new();
    adapter.dispatch(
        &mut requests,
        RequestId::Str("queued".to_owned()),
        "session/prompt".to_owned(),
        prompt_params(&session, "queued"),
    );
    // A Stop read right after the prompt reaches it, before its task ran.
    adapter.cancel(&SessionId::new(session.id.clone()));
    let answer = next_line(&mut output).await.unwrap();
    assert_eq!(answer["id"], "queued");
    assert_eq!(answer["error"]["data"]["kind"], "prompt_not_delivered");
    assert!(session.prompt_pending.load(Ordering::SeqCst));

    // A prompt after the Stop still runs once the running one is answered.
    adapter.dispatch(
        &mut requests,
        RequestId::Str("after".to_owned()),
        "session/prompt".to_owned(),
        prompt_params(&session, "after"),
    );
    drop(running);
    let answer = next_line(&mut output).await.unwrap();
    assert_eq!(answer["id"], "after");
    assert_ne!(answer["error"]["data"]["kind"], "prompt_not_delivered");
}

#[tokio::test(start_paused = true)]
async fn a_session_is_not_reloaded_while_prompts_are_queued() {
    let root = tempfile::tempdir().unwrap();
    let (adapter, _output, session, running) = session_with_a_running_prompt(root.path()).await;
    let queued = session
        .enqueue_prompt(RequestId::Str("queued".to_owned()))
        .unwrap();
    drop(running);
    // Between the two prompts the flag is clear, but one is still queued.
    assert!(!session.prompt_pending.load(Ordering::SeqCst));
    let reload = adapter
        .load_session(
            serde_json::from_value(
                json!({"sessionId":session.id,"cwd":root.path(),"mcpServers":[]}),
            )
            .unwrap(),
        )
        .await;
    assert!(reload.is_err());
    drop(queued);
}
