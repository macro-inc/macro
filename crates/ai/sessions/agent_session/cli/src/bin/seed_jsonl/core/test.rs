use super::*;
use bot_id::MACRO_CODER_BOT_ID;

const TO_SERVER_LINE: &str = r#"{"ts":"2026-08-03T21:04:19.934Z","direction":"to_server","content":{"type":"event","event":"acp_ready"}}"#;
const TO_RUNTIME_LINE: &str = r#"{"ts":"2026-08-03T21:04:22.467Z","direction":"to_runtime","user_id":"macro|tester@example.com","content":{"type":"acp","jsonrpc":"2.0","id":"1","method":"session/new","params":{"cwd":"/workspace","mcpServers":[]}}}"#;
const NOTIFICATION_LINE: &str = r#"{"ts":"2026-08-03T21:04:23.000Z","direction":"notification","content":{"type":"acp","jsonrpc":"2.0","id":"2","method":"session/prompt","params":{"sessionId":"s1","prompt":[]}}}"#;

fn sample_request() -> SeedRequest {
    SeedRequest {
        owner: MacroUserIdStr::try_from("macro|dev@example.com".to_owned())
            .expect("valid test owner"),
        bot_id: MACRO_CODER_BOT_ID,
        model: "claude-opus-5".parse().expect("valid model"),
        harness: "claude-code".parse().expect("valid harness"),
        repo_url: "https://github.com/macro/cloud-storage"
            .parse()
            .expect("valid repo url"),
        workspace: "/workspace".parse().expect("valid workspace"),
    }
}

struct FakeSessionSeeder {
    appended: Vec<AgentSessionLog>,
    fail_create: bool,
    fail_append_at: Option<usize>,
}

impl FakeSessionSeeder {
    fn new() -> Self {
        Self {
            appended: Vec::new(),
            fail_create: false,
            fail_append_at: None,
        }
    }
}

impl SessionSeeder for FakeSessionSeeder {
    async fn create_session(
        &self,
        params: CreateAgentSessionParams,
    ) -> Result<AgentSessionId, AgentSessionError> {
        if self.fail_create {
            return Err(AgentSessionError::InvalidSessionPurpose);
        }
        Ok(params.id)
    }

    async fn append_entry(&mut self, entry: AgentSessionLog) -> Result<(), AgentSessionError> {
        let next_index = self.appended.len() + 1;
        if self.fail_append_at == Some(next_index) {
            return Err(AgentSessionError::InvalidSessionPurpose);
        }
        self.appended.push(entry);
        Ok(())
    }
}

struct RecordingSeeder {
    created_slot: std::sync::Mutex<Option<CreateAgentSessionParams>>,
    inner: FakeSessionSeeder,
}

impl RecordingSeeder {
    fn new() -> Self {
        Self {
            created_slot: std::sync::Mutex::new(None),
            inner: FakeSessionSeeder::new(),
        }
    }
}

impl SessionSeeder for RecordingSeeder {
    async fn create_session(
        &self,
        params: CreateAgentSessionParams,
    ) -> Result<AgentSessionId, AgentSessionError> {
        *self.created_slot.lock().expect("lock poisoned") = Some(params.clone());
        self.inner.create_session(params).await
    }

    async fn append_entry(&mut self, entry: AgentSessionLog) -> Result<(), AgentSessionError> {
        self.inner.append_entry(entry).await
    }
}

#[test]
fn parses_all_directions_skips_blanks_and_preserves_order() {
    let session = AgentSessionId::new();
    let jsonl = format!("\n  \n{TO_SERVER_LINE}\n\n{TO_RUNTIME_LINE}\n{NOTIFICATION_LINE}\n");
    let entries = parse_recording(&jsonl, session).expect("valid recording");

    assert_eq!(entries.len(), 3);
    assert!(
        entries
            .iter()
            .all(|entry| entry.agent_session_id == session)
    );
    assert!(entries.iter().all(|entry| entry.logged_at.is_none()));
    assert!(matches!(entries[0].content, Message::ToServer(_)));
    assert!(entries[0].user_id.is_none());
    assert!(matches!(entries[1].content, Message::ToRuntime(_)));
    assert_eq!(
        entries[1].user_id.as_ref().map(ToString::to_string),
        Some("macro|tester@example.com".to_owned())
    );
    assert!(matches!(entries[2].content, Message::Notification(_)));
    assert!(entries[2].user_id.is_none());
}

#[test]
fn empty_or_blank_recording_yields_no_entries() {
    let session = AgentSessionId::new();
    assert!(parse_recording("", session).expect("empty").is_empty());
    assert!(
        parse_recording("\n   \n\t\n", session)
            .expect("blank")
            .is_empty()
    );
}

#[test]
fn rejects_malformed_lines_with_exact_one_based_line_number() {
    let session = AgentSessionId::new();
    let cases = [
        (format!("{TO_SERVER_LINE}\n\nnot-json"), 3),
        (
            format!("{TO_SERVER_LINE}\n{{\"direction\":\"sideways\",\"content\":{{}}}}"),
            2,
        ),
        (
            format!(
                "{TO_SERVER_LINE}\n{{\"direction\":\"to_server\",\"content\":{{\"type\":\"unknown\"}}}}"
            ),
            2,
        ),
        (
            format!(
                "\n{TO_SERVER_LINE}\n{{\"direction\":\"to_server\",\"user_id\":\"bad-user\",\"content\":{{\"type\":\"event\",\"event\":\"acp_ready\"}}}}"
            ),
            3,
        ),
    ];

    for (jsonl, expected_line) in cases {
        let err = parse_recording(&jsonl, session).expect_err("malformed line must fail");
        match err {
            SeedError::Frame { line, .. } => assert_eq!(line, expected_line, "{jsonl}"),
            other => panic!("expected SeedError::Frame, got {other:?}"),
        }
    }
}

#[test]
fn validated_domain_value_parsers_reject_invalid_inputs() {
    assert!("claude-opus-5".parse::<NonEmptySlug>().is_ok());
    for bad in ["", "   ", " claude", "claude ", "bad\0slug", "bad\nslug"] {
        assert!(bad.parse::<NonEmptySlug>().is_err(), "{bad:?}");
    }

    assert!(
        "https://github.com/macro/cloud-storage"
            .parse::<RepoUrl>()
            .is_ok()
    );
    assert!("http://localhost:3000/repo".parse::<RepoUrl>().is_ok());
    for bad in [
        "",
        "not-a-url",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "https:///no-host",
        " https://github.com/macro/cloud-storage",
    ] {
        assert!(bad.parse::<RepoUrl>().is_err(), "{bad:?}");
    }

    assert!("/workspace".parse::<WorkspacePath>().is_ok());
    for bad in ["", "workspace", "./workspace", "/bad\0path", "/bad\npath"] {
        assert!(bad.parse::<WorkspacePath>().is_err(), "{bad:?}");
    }
}

#[test]
fn build_create_params_populates_standalone_replay_session() {
    let session = AgentSessionId::new();
    let request = sample_request();
    let params = build_create_params(session, &request);

    assert_eq!(params.id, session);
    assert_eq!(params.owner_id, Owner::User(request.owner));
    assert_eq!(params.bot_id, MACRO_CODER_BOT_ID);
    assert_eq!(params.model, "claude-opus-5");
    assert_eq!(params.harness, "claude-code");
    assert_eq!(
        params.repo_url.as_deref(),
        Some("https://github.com/macro/cloud-storage")
    );
    assert_eq!(params.workspace, "/workspace");
    assert_eq!(params.purpose, SessionPurpose::Standalone);
    assert_eq!(params.sandbox_size, SandboxSize::Default);
    assert!(params.instructions.is_none());
    assert!(params.egress_token_hash.is_none());
}

#[tokio::test]
async fn seed_entries_creates_session_appends_in_order_and_reports_milestones() {
    let session = AgentSessionId::new();
    let request = sample_request();
    let line = format!("{TO_SERVER_LINE}\n");
    let jsonl = line.repeat(PROGRESS_INTERVAL + 1);
    let entries = parse_recording(&jsonl, session).expect("valid repeated lines");

    let mut seeder = RecordingSeeder::new();
    let mut milestones = Vec::new();
    let summary = seed_entries(session, &request, entries, &mut seeder, |progress| {
        milestones.push(progress);
    })
    .await
    .expect("seed succeeds");

    assert_eq!(
        summary,
        SeedSummary {
            session_id: session,
            entries: PROGRESS_INTERVAL + 1,
        }
    );
    let created = seeder
        .created_slot
        .lock()
        .expect("lock poisoned")
        .clone()
        .expect("session created");
    assert_eq!(created.id, session);
    assert_eq!(seeder.inner.appended.len(), PROGRESS_INTERVAL + 1);
    assert_eq!(
        milestones,
        vec![
            Progress {
                written: PROGRESS_INTERVAL,
                total: PROGRESS_INTERVAL + 1,
            },
            Progress {
                written: PROGRESS_INTERVAL + 1,
                total: PROGRESS_INTERVAL + 1,
            },
        ]
    );
}

#[tokio::test]
async fn seed_entries_reports_create_and_append_failures_precisely() {
    let session = AgentSessionId::new();
    let request = sample_request();
    let jsonl = format!("{TO_SERVER_LINE}\n{TO_RUNTIME_LINE}\n{NOTIFICATION_LINE}\n");

    let mut fail_create = FakeSessionSeeder::new();
    fail_create.fail_create = true;
    let err = seed_entries(
        session,
        &request,
        parse_recording(&jsonl, session).expect("valid"),
        &mut fail_create,
        |_| panic!("no progress on create failure"),
    )
    .await
    .expect_err("create failure must propagate");
    assert!(matches!(err, SeedError::CreateSession(_)));
    assert!(fail_create.appended.is_empty());

    let mut fail_second = FakeSessionSeeder::new();
    fail_second.fail_append_at = Some(2);
    let err = seed_entries(
        session,
        &request,
        parse_recording(&jsonl, session).expect("valid"),
        &mut fail_second,
        |_| panic!("no progress before failure"),
    )
    .await
    .expect_err("append failure must propagate");
    match err {
        SeedError::WriteLog { entry, total, .. } => {
            assert_eq!(entry, 2);
            assert_eq!(total, 3);
        }
        other => panic!("expected SeedError::WriteLog, got {other:?}"),
    }
    assert_eq!(fail_second.appended.len(), 1);
}
