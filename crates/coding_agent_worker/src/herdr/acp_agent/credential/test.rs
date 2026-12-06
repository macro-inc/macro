use std::os::unix::fs::PermissionsExt as _;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::super::test::{save_transcript, test_adapter};
use agent_client_protocol::schema::v1::StopReason;

use super::*;
use agent_client_protocol::schema::v1::RequestId;

fn macro_servers(token: &str) -> Value {
    json!([
        {"type": "http", "name": "macro", "url": "https://egress.test/mcp",
            "headers": [{"name": "Authorization", "value": format!("Bearer {token}")}]},
        {"type": "http", "name": "macro_internal", "url": "https://egress.test/mcp/internal",
            "headers": [{"name": "Authorization", "value": format!("Bearer {token}")}]},
    ])
}

fn typed(servers: Value) -> Vec<McpServer> {
    serde_json::from_value(servers).unwrap()
}

#[test]
fn the_bearer_is_the_one_token_every_server_carries() {
    let servers = typed(macro_servers("t1"));
    assert_eq!(bearer(&servers).as_deref(), Some("t1"));
    let mut mixed = servers.clone();
    mixed.extend(typed(macro_servers("t2")));
    assert_eq!(bearer(&mixed), None, "servers that disagree name no token");
    assert_eq!(bearer(&[]), None);
    assert_eq!(
        bearer(&typed(
            json!([{"name": "local", "command": "srv", "args": [], "env": []}])
        )),
        None,
        "a stdio server carries no Macro token"
    );
}

#[test]
fn the_launched_token_comes_from_the_launch_record_then_claude_config() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(launched_token(root.path(), "s"), None);
    std::fs::create_dir_all(root.path().join("mcp")).unwrap();
    std::fs::write(
        root.path().join("mcp/s.mcp.json"),
        json!({"mcpServers": {"macro": {"type": "http", "url": "https://x",
            "headers": {"Authorization": "Bearer from-claude"}}}})
        .to_string(),
    )
    .unwrap();
    assert_eq!(
        launched_token(root.path(), "s").as_deref(),
        Some("from-claude"),
        "an agent an older macrod launched has only Claude's config"
    );
    write_launch(root.path(), "s", &typed(macro_servers("launched"))).unwrap();
    assert_eq!(
        launched_token(root.path(), "s").as_deref(),
        Some("launched")
    );
    write_launch(root.path(), "s", &[]).unwrap();
    assert_eq!(
        launched_token(root.path(), "s"),
        None,
        "a launch without servers replaces what an earlier one recorded"
    );
}

/// A herdr whose agent runs while `alive` exists. `/exit` ends it, a start
/// brings it back, and any other prompt is answered in the transcript.
fn relaunching_herdr(root: &Path, transcript: &Path) -> HerdrCli {
    std::fs::write(root.join("status"), "idle").unwrap();
    std::fs::write(root.join("alive"), "").unwrap();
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
case "$1:$2" in
  agent:get)
    if [ -e alive ]; then
      printf '{{"result":{{"agent":{{"agent_status":"%s","state_change_seq":1}}}}}}\n' "$(cat status)"
    else
      printf '{{"error":{{"code":"agent_not_found"}}}}\n' >&2
      exit 1
    fi ;;
  agent:prompt)
    printf '%s\n' "$4" >> prompts
    if [ "$4" = /exit ]; then rm -f alive; else printf working > status; cat macro-turn >> {}; fi ;;
  workspace:create) printf '{{"result":{{"root_pane":{{"tab_id":"w1:t1","pane_id":"w1:p1"}}}}}}\n' ;;
  agent:start) : > alive; printf idle > status; printf '%s\n' "$*" >> starts ;;
  agent:read) ;;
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

/// The `_session/credential_stale` values sent so far, in order.
fn stale_reports(output: &mut mpsc::UnboundedReceiver<Value>) -> Vec<bool> {
    std::iter::from_fn(|| output.try_recv().ok())
        .filter(|message| message["method"] == SESSION_CREDENTIAL_STALE_METHOD)
        .map(|message| message["params"]["stale"].as_bool().unwrap())
        .collect()
}

struct Fixture {
    root: tempfile::TempDir,
    id: String,
    adapter: Arc<Adapter>,
    output: mpsc::UnboundedReceiver<Value>,
}

/// A stored Claude session whose agent runs and was launched with `launched`.
fn running_session(launched: &str) -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    let transcript = save_transcript(root.path(), &id);
    write_launch(root.path(), &id, &typed(macro_servers(launched))).unwrap();
    let (mut adapter, output) = test_adapter(root.path());
    Arc::get_mut(&mut adapter).unwrap().herdr = Some(relaunching_herdr(root.path(), &transcript));
    Fixture {
        root,
        id,
        adapter,
        output,
    }
}

impl Fixture {
    async fn load(&mut self, token: &str) {
        self.adapter
            .respond_to_request(
                RequestId::Str("load-1".to_owned()),
                "session/load",
                json!({"sessionId": self.id, "cwd": self.root.path(), "mcpServers": macro_servers(token)}),
            )
            .await;
    }

    async fn credential(&self) -> Value {
        self.adapter
            .request(
                SESSION_CREDENTIAL_METHOD_FOR_TEST,
                json!({"sessionId": self.id}),
            )
            .await
            .unwrap()
    }

    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.root.path().join(name)).unwrap_or_default()
    }
}

const SESSION_CREDENTIAL_METHOD_FOR_TEST: &str =
    agent_runtime_protocol::domain::credential::SESSION_CREDENTIAL_METHOD;

#[tokio::test]
async fn initialize_advertises_the_credential_request() {
    let root = tempfile::tempdir().unwrap();
    let (adapter, _) = test_adapter(root.path());
    let initialized = adapter.request("initialize", json!({})).await.unwrap();
    assert_eq!(
        initialized["agentCapabilities"]["_meta"]["macro.dev/sessionCredential"],
        true
    );
}

#[tokio::test]
async fn a_running_agent_presents_the_token_it_was_launched_with() {
    let fixture = running_session("launched");
    assert_eq!(fixture.credential().await, json!({"token": "launched"}));

    std::fs::remove_file(fixture.root.path().join("alive")).unwrap();
    assert_eq!(
        fixture.credential().await,
        json!({}),
        "an agent that no longer runs presents nothing"
    );
    let unknown = fixture
        .adapter
        .request(
            SESSION_CREDENTIAL_METHOD_FOR_TEST,
            json!({"sessionId": "../../etc/passwd"}),
        )
        .await
        .unwrap();
    assert_eq!(
        unknown,
        json!({}),
        "an id that names no stored session presents nothing"
    );
    fixture.adapter.shutdown.cancel();
}

#[tokio::test]
async fn a_load_with_the_launched_token_is_not_stale() {
    let mut fixture = running_session("launched");
    fixture.load("launched").await;
    assert_eq!(stale_reports(&mut fixture.output), [false]);
    fixture.adapter.shutdown.cancel();
}

#[tokio::test]
async fn a_replaced_token_relaunches_the_idle_agent_before_the_prompt() {
    let mut fixture = running_session("old");
    fixture.load("new").await;
    assert_eq!(
        stale_reports(&mut fixture.output),
        [true],
        "reported after the load's response"
    );
    let session = fixture
        .adapter
        .session(&serde_json::from_value(json!(fixture.id)).unwrap())
        .unwrap();

    let stop = tokio::time::timeout(
        Duration::from_secs(20),
        fixture.adapter.prompt(&session, "from macro"),
    )
    .await
    .unwrap()
    .unwrap();

    assert_eq!(stop, StopReason::EndTurn);
    assert_eq!(
        fixture.file("prompts"),
        "/exit\nfrom macro\n",
        "the agent exits, then the relaunched one takes the prompt"
    );
    let starts = fixture.file("starts");
    assert_eq!(starts.lines().count(), 1);
    assert!(starts.contains(&format!("--resume {}", fixture.id)));
    assert_eq!(
        launched_token(fixture.root.path(), &fixture.id).as_deref(),
        Some("new")
    );
    let config = std::fs::read_to_string(
        fixture
            .root
            .path()
            .join(format!("mcp/{}.mcp.json", fixture.id)),
    )
    .unwrap();
    assert!(config.contains("Bearer new") && !config.contains("Bearer old"));
    assert!(!session.credential_stale.load(Ordering::SeqCst));
    assert_eq!(stale_reports(&mut fixture.output), [false]);
    fixture.adapter.shutdown.cancel();
}

#[tokio::test]
async fn a_busy_agent_keeps_its_replaced_token_for_the_prompt() {
    let mut fixture = running_session("old");
    fixture.load("new").await;
    stale_reports(&mut fixture.output);
    let session = fixture
        .adapter
        .session(&serde_json::from_value(json!(fixture.id)).unwrap())
        .unwrap();
    // Herdr says `unknown`: not a turn the prompt waits for, not idle either.
    std::fs::write(fixture.root.path().join("status"), "unknown").unwrap();

    let stop = tokio::time::timeout(
        Duration::from_secs(20),
        fixture.adapter.prompt(&session, "from macro"),
    )
    .await
    .unwrap()
    .unwrap();

    assert_eq!(stop, StopReason::EndTurn);
    assert_eq!(fixture.file("prompts"), "from macro\n");
    assert_eq!(fixture.file("starts"), "");
    assert!(session.credential_stale.load(Ordering::SeqCst));
    assert!(stale_reports(&mut fixture.output).is_empty());
    fixture.adapter.shutdown.cancel();
}

#[tokio::test]
async fn an_agent_that_exited_on_its_own_relaunches_once_with_the_new_token() {
    let mut fixture = running_session("old");
    fixture.load("new").await;
    stale_reports(&mut fixture.output);
    let session = fixture
        .adapter
        .session(&serde_json::from_value(json!(fixture.id)).unwrap())
        .unwrap();
    std::fs::remove_file(fixture.root.path().join("alive")).unwrap();

    tokio::time::timeout(
        Duration::from_secs(20),
        fixture.adapter.prompt(&session, "from macro"),
    )
    .await
    .unwrap()
    .unwrap();

    assert_eq!(
        fixture.file("prompts"),
        "from macro\n",
        "nothing typed /exit"
    );
    assert_eq!(fixture.file("starts").lines().count(), 1);
    assert!(!session.credential_stale.load(Ordering::SeqCst));
    assert_eq!(stale_reports(&mut fixture.output), [false]);
    fixture.adapter.shutdown.cancel();
}

#[tokio::test]
async fn a_session_without_a_native_id_is_not_exited_on_stale_relaunch() {
    let mut fixture = running_session("old");
    fixture.load("new").await;
    stale_reports(&mut fixture.output);
    let session = fixture
        .adapter
        .session(&serde_json::from_value(json!(fixture.id)).unwrap())
        .unwrap();
    *lock(&session.native_id) = None;

    let stop = tokio::time::timeout(
        Duration::from_secs(20),
        fixture.adapter.prompt(&session, "from macro"),
    )
    .await
    .unwrap()
    .unwrap();

    assert_eq!(stop, StopReason::EndTurn);
    assert_eq!(fixture.file("prompts"), "from macro\n");
    assert_eq!(fixture.file("starts"), "");
    assert!(session.credential_stale.load(Ordering::SeqCst));
    fixture.adapter.shutdown.cancel();
}

#[tokio::test]
async fn cancelling_a_prompt_ends_the_exit_wait_promptly() {
    let mut fixture = running_session("old");
    // Override herdr so `/exit` leaves the agent running instead of exiting.
    let script = fixture.root.path().join("herdr");
    let body = std::fs::read_to_string(&script).unwrap().replace(
        "if [ \"$4\" = /exit ]; then rm -f alive;",
        "if [ \"$4\" = /exit ]; then :;",
    );
    std::fs::write(&script, body).unwrap();
    fixture.load("new").await;
    stale_reports(&mut fixture.output);
    let session = fixture
        .adapter
        .session(&serde_json::from_value(json!(fixture.id)).unwrap())
        .unwrap();

    let adapter = Arc::clone(&fixture.adapter);
    let session_for_prompt = Arc::clone(&session);
    let prompt_task =
        tokio::spawn(async move { adapter.prompt(&session_for_prompt, "from macro").await });
    // Wait until `/exit` was sent before cancelling.
    let wait_deadline = Instant::now() + Duration::from_secs(5);
    while !fixture.file("prompts").contains("/exit") {
        assert!(
            Instant::now() < wait_deadline,
            "timed out waiting for /exit"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    fixture.adapter.cancel(&SessionId::new(fixture.id.clone()));

    let result = tokio::time::timeout(Duration::from_secs(2), prompt_task)
        .await
        .expect("cancel must interrupt EXIT_TIMEOUT instead of waiting 15 s")
        .unwrap();
    assert!(result.is_err());
    assert_eq!(fixture.file("prompts"), "/exit\n");
    assert!(session.credential_stale.load(Ordering::SeqCst));
    assert!(
        !session
            .live
            .lock()
            .await
            .as_ref()
            .expect("live session still held")
            .seen_alive,
        "sending /exit must disarm seen_alive so a later exit is not reported as _session/closed"
    );
    fixture.adapter.shutdown.cancel();
}
