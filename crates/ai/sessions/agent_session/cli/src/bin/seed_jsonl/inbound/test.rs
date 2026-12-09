use super::*;
use agent_session_core::error::AgentSessionError;
use clap::{CommandFactory as _, error::ErrorKind};

use crate::core::parse_recording;

const SAMPLE_RECORDING: &str = concat!(
    r#"{"ts":"2026-08-03T21:04:19.934Z","direction":"to_server","content":{"type":"event","event":"acp_ready"}}"#,
    "\n",
    r#"{"ts":"2026-08-03T21:04:22.467Z","direction":"to_runtime","content":{"type":"acp","jsonrpc":"2.0","id":"1","method":"session/new","params":{"cwd":"/workspace","mcpServers":[]}}}"#,
    "\n"
);

struct FakeSeeder {
    fail_append: bool,
    appended: usize,
}

impl SessionSeeder for FakeSeeder {
    async fn create_session(
        &self,
        params: agent_session_core::model::CreateAgentSessionParams,
    ) -> Result<AgentSessionId, AgentSessionError> {
        Ok(params.id)
    }

    async fn append_entry(&mut self, _entry: AgentSessionLog) -> Result<(), AgentSessionError> {
        if self.fail_append {
            return Err(AgentSessionError::InvalidSessionPurpose);
        }
        self.appended += 1;
        Ok(())
    }
}

#[test]
fn grammar_validates_defaults_and_rejects_malformed_domain_arguments() {
    Cli::command().debug_assert();

    let default_cli =
        Cli::try_parse_from(["seed_jsonl", "/tmp/session.jsonl"]).expect("minimal valid args");
    assert_eq!(default_cli.recording, PathBuf::from("/tmp/session.jsonl"));
    assert!(default_cli.database_url.is_none());
    assert_eq!(default_cli.owner.to_string(), DEFAULT_OWNER);
    assert_eq!(default_cli.bot_id, MACRO_CODER_BOT_ID);
    assert_eq!(default_cli.model.as_str(), DEFAULT_MODEL);
    assert_eq!(default_cli.harness.as_str(), DEFAULT_HARNESS);
    assert_eq!(default_cli.repo_url.as_str(), DEFAULT_REPO_URL);
    assert_eq!(default_cli.workspace.as_str(), DEFAULT_WORKSPACE);
    assert!(!default_cli.json);

    let custom_bot = "00000000-0000-0000-0000-00000000a2a2";
    let custom_cli = Cli::try_parse_from([
        "seed_jsonl",
        "recording.jsonl",
        "-d",
        "postgres://user:password@127.0.0.1:5433/macrodb",
        "--owner",
        "macro|alice@example.com",
        "--bot-id",
        custom_bot,
        "--model",
        "claude-sonnet-4",
        "--harness",
        "codex",
        "--repo-url",
        "https://github.com/example/repo",
        "--workspace",
        "/srv/work",
        "--json",
    ])
    .expect("all explicit args");
    assert_eq!(
        custom_cli.database_url.as_deref(),
        Some("postgres://user:password@127.0.0.1:5433/macrodb")
    );
    assert_eq!(custom_cli.owner.to_string(), "macro|alice@example.com");
    assert_eq!(custom_cli.bot_id.to_string(), custom_bot);
    assert_eq!(custom_cli.model.as_str(), "claude-sonnet-4");
    assert_eq!(custom_cli.harness.as_str(), "codex");
    assert_eq!(
        custom_cli.repo_url.as_str(),
        "https://github.com/example/repo"
    );
    assert_eq!(custom_cli.workspace.as_str(), "/srv/work");
    assert!(custom_cli.json);

    for bad_args in [
        vec![],
        vec![""],
        vec!["recording.jsonl", "--env", "prod"],
        vec!["recording.jsonl", "--env", "dev"],
        vec!["recording.jsonl", "--owner", "dev@example.com"],
        vec!["recording.jsonl", "--owner", "macro|not-an-email"],
        vec!["recording.jsonl", "--bot-id", "not-a-uuid"],
        vec!["recording.jsonl", "--model", ""],
        vec!["recording.jsonl", "--model", "   "],
        vec!["recording.jsonl", "--harness", ""],
        vec!["recording.jsonl", "--repo-url", "not-a-url"],
        vec!["recording.jsonl", "--repo-url", "file:///tmp/repo"],
        vec!["recording.jsonl", "--workspace", "relative/path"],
        vec!["recording.jsonl", "--unknown-flag"],
    ] {
        assert!(
            Cli::try_parse_from(std::iter::once("seed_jsonl").chain(bad_args.clone())).is_err(),
            "{bad_args:?}"
        );
    }

    let help = Cli::try_parse_from(["seed_jsonl", "--help"]).expect_err("help exits via clap");
    assert_eq!(help.kind(), ErrorKind::DisplayHelp);
    let rendered = help.to_string();
    assert!(rendered.contains("--database-url"));
    assert!(rendered.contains("--owner"));
    assert!(rendered.contains("--json"));
    assert!(!rendered.contains("--env"));
}

#[test]
fn summary_formats_human_and_single_line_json_documents() {
    let session_id = AgentSessionId::new();
    let summary = SeedSummary {
        session_id,
        entries: 42,
    };

    let mut human = Vec::new();
    write_summary(&mut human, false, &summary).expect("human summary");
    assert_eq!(
        String::from_utf8(human).expect("UTF-8"),
        format!("session:  {session_id}\nentries:  42\n")
    );

    let mut json = Vec::new();
    write_summary(&mut json, true, &summary).expect("json summary");
    let json_text = String::from_utf8(json).expect("UTF-8");
    assert!(json_text.ends_with('\n'));
    assert_eq!(json_text.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&json_text).expect("valid JSON");
    assert_eq!(
        parsed,
        serde_json::json!({
            "session_id": session_id.to_string(),
            "entries": 42,
        })
    );
}

#[test]
fn outcomes_map_to_documented_exit_codes() {
    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}

#[tokio::test]
async fn fake_port_end_to_end_separates_stdout_and_stderr_for_human_and_json_modes() {
    let cli = Cli::try_parse_from(["seed_jsonl", "sample.jsonl"]).expect("valid cli");
    let request = cli.seed_request();

    for json in [false, true] {
        let session_id = AgentSessionId::new();
        let entries = parse_recording(SAMPLE_RECORDING, session_id).expect("valid recording");
        let mut seeder = FakeSeeder {
            fail_append: false,
            appended: 0,
        };
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();

        let summary = seed_parsed_entries(
            session_id,
            &request,
            entries,
            &mut seeder,
            json,
            &mut stdout,
            &mut stderr,
        )
        .await
        .expect("seeding succeeds");

        assert_eq!(summary.session_id, session_id);
        assert_eq!(summary.entries, 2);
        assert_eq!(seeder.appended, 2);

        let stdout_text = String::from_utf8(stdout).expect("UTF-8 stdout");
        let stderr_text = String::from_utf8(stderr).expect("UTF-8 stderr");

        assert!(stderr_text.contains("2 / 2 frames"), "{stderr_text}");
        assert!(!stdout_text.contains("frames"), "{stdout_text}");

        if json {
            assert_eq!(stdout_text.lines().count(), 1);
            assert!(stdout_text.ends_with('\n'));
            let value: serde_json::Value =
                serde_json::from_str(&stdout_text).expect("single JSON doc on stdout");
            assert_eq!(value["session_id"], session_id.to_string());
            assert_eq!(value["entries"], 2);
        } else {
            assert_eq!(
                stdout_text,
                format!("session:  {session_id}\nentries:  2\n")
            );
        }
    }

    let session_id = AgentSessionId::new();
    let entries = parse_recording(SAMPLE_RECORDING, session_id).expect("valid recording");
    let mut failing = FakeSeeder {
        fail_append: true,
        appended: 0,
    };
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let err = seed_parsed_entries(
        session_id,
        &request,
        entries,
        &mut failing,
        true,
        &mut stdout,
        &mut stderr,
    )
    .await
    .expect_err("append failure returns error");
    assert!(err.to_string().contains("failed to write log entry 1 of 2"));
    assert!(stdout.is_empty());
}
