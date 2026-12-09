use super::*;

use std::time::Duration;

use clap::CommandFactory as _;
use clap::error::ErrorKind;

use crate::core::{JsonlRecording, fold_recording};

const SAMPLE_SESSION: &str = concat!(
    r#"{"direction":"to_server","content":{"type":"event","event":"acp_ready"}}"#,
    "\n",
    r#"{"direction":"to_runtime","content":{"id":"req-0","type":"acp","method":"initialize","params":{"protocolVersion":1,"clientCapabilities":{"fs":{"readTextFile":false,"writeTextFile":false},"terminal":false}},"jsonrpc":"2.0"}}"#,
    "\n",
    r#"{"direction":"to_server","content":{"id":"req-0","type":"acp","result":{"agentInfo":{"name":"macro-inmem","version":"0.1.0"},"authMethods":[],"protocolVersion":1,"agentCapabilities":{"auth":{},"loadSession":false,"mcpCapabilities":{"sse":false,"http":false},"promptCapabilities":{"audio":false,"image":false,"embeddedContext":false},"sessionCapabilities":{}}},"jsonrpc":"2.0"}}"#,
    "\n",
    r#"{"direction":"to_runtime","content":{"id":"req-1","type":"acp","method":"session/new","params":{"cwd":"/workspace","mcpServers":[]},"jsonrpc":"2.0"}}"#,
    "\n",
    r#"{"direction":"to_server","content":{"id":"req-1","type":"acp","result":{"sessionId":"sess-1"},"jsonrpc":"2.0"}}"#,
    "\n",
    r#"{"direction":"to_runtime","content":{"id":"req-2","type":"acp","method":"session/prompt","params":{"prompt":[{"text":"add 2+2","type":"text"}],"sessionId":"sess-1"},"jsonrpc":"2.0"}}"#,
    "\n",
    r#"{"direction":"to_server","content":{"type":"acp","method":"session/update","params":{"update":{"content":{"text":"Thinking it through","type":"text"},"sessionUpdate":"agent_thought_chunk"},"sessionId":"sess-1"},"jsonrpc":"2.0"}}"#,
    "\n",
    r#"{"direction":"to_server","content":{"type":"acp","method":"session/update","params":{"update":{"content":{"text":"The answer is 4.","type":"text"},"sessionUpdate":"agent_message_chunk"},"sessionId":"sess-1"},"jsonrpc":"2.0"}}"#,
    "\n",
    r#"{"direction":"to_server","content":{"id":"req-2","type":"acp","result":{"stopReason":"end_turn"},"jsonrpc":"2.0"}}"#,
    "\n",
);

#[test]
fn cli_grammar_is_valid_and_accepts_positional_path_with_optional_json() {
    Cli::command().debug_assert();

    let default =
        Cli::try_parse_from(["fold_jsonl", "/tmp/session.jsonl"]).expect("positional path");
    assert_eq!(default.recording, PathBuf::from("/tmp/session.jsonl"));
    assert!(!default.json);

    let json_before = Cli::try_parse_from(["fold_jsonl", "--json", "/tmp/session.jsonl"])
        .expect("--json before path");
    assert_eq!(json_before.recording, PathBuf::from("/tmp/session.jsonl"));
    assert!(json_before.json);

    let json_after = Cli::try_parse_from(["fold_jsonl", "/tmp/session.jsonl", "--json"])
        .expect("--json after path");
    assert_eq!(json_after.recording, PathBuf::from("/tmp/session.jsonl"));
    assert!(json_after.json);
}

#[test]
fn cli_rejects_missing_path_unknown_flags_and_handles_help() {
    let missing = Cli::try_parse_from(["fold_jsonl"]).expect_err("missing path must fail");
    assert_eq!(missing.kind(), ErrorKind::MissingRequiredArgument);

    let unknown = Cli::try_parse_from(["fold_jsonl", "--bogus", "/tmp/session.jsonl"])
        .expect_err("unknown flag must fail");
    assert_eq!(unknown.kind(), ErrorKind::UnknownArgument);

    let env_flag = Cli::try_parse_from(["fold_jsonl", "--env", "prod", "/tmp/session.jsonl"])
        .expect_err("local-only tool must not accept --env");
    assert_eq!(env_flag.kind(), ErrorKind::UnknownArgument);

    let help = Cli::try_parse_from(["fold_jsonl", "--help"]).expect_err("--help exits cleanly");
    assert_eq!(help.kind(), ErrorKind::DisplayHelp);
    assert_eq!(help.exit_code(), 0);
}

#[test]
fn outcome_maps_exhaustively_to_documented_exit_codes() {
    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
}

#[tokio::test]
async fn write_output_renders_human_text_and_single_line_json() {
    let recording = JsonlRecording::parse(SAMPLE_SESSION).expect("parse sample session");
    let mut folded = fold_recording(&recording)
        .await
        .expect("fold sample session");
    folded.stats.fold_time = Duration::from_micros(42);

    let mut human_bytes = Vec::new();
    write_output(&mut human_bytes, false, &folded).expect("write human output");
    let human = String::from_utf8(human_bytes).expect("valid utf-8 human output");
    assert_eq!(
        human,
        concat!(
            "── turn 0 · user ──\n",
            "add 2+2\n\n",
            "── turn 0 · agent · end of turn ──\n",
            "[thought]\n",
            "    Thinking it through\n\n",
            "The answer is 4.\n\n",
            "── metadata ──\n",
            "harness:  Macro\n",
            "model:    -\n",
            "title:    -\n",
            "models:   \n",
            "commands: 0\n",
            "── stats ──\n",
            "acp messages:    8\n",
            "folded messages: 2\n",
            "fold time:       42µs\n",
        )
    );

    let mut json_bytes = Vec::new();
    write_output(&mut json_bytes, true, &folded).expect("write json output");
    let json_text = String::from_utf8(json_bytes).expect("valid utf-8 json output");
    assert!(
        json_text.ends_with('\n'),
        "json output must end with newline"
    );
    assert_eq!(
        json_text.lines().count(),
        1,
        "json output must be one single-line JSON document"
    );

    let parsed: serde_json::Value =
        serde_json::from_str(&json_text).expect("stdout must parse as valid JSON");
    assert_eq!(parsed["messages"].as_array().map(Vec::len), Some(2));
    assert_eq!(parsed["metadata"]["harness"], "macro");
    assert_eq!(parsed["stats"]["acpMessages"], 8);
    assert_eq!(parsed["stats"]["foldedMessages"], 2);
    assert_eq!(parsed["stats"]["foldTimeMicros"], 42);
}

#[test]
fn write_load_error_prints_full_cause_chain_to_stderr() {
    let parse_error = JsonlRecording::parse("not-json").expect_err("invalid json");
    let mut stderr = Vec::new();
    write_load_error(&mut stderr, Path::new("/tmp/bad.jsonl"), &parse_error);

    let rendered = String::from_utf8(stderr).expect("valid utf-8 stderr");
    assert!(
        rendered.starts_with("error: cannot load /tmp/bad.jsonl: line 1 is not a recorded frame: ")
    );
    assert!(rendered.ends_with('\n'));
}
