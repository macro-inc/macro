use super::*;

use std::path::PathBuf;

use crate::outbound::FsRecordingReader;

struct FailingWriter;

impl io::Write for FailingWriter {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "broken pipe"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct InMemoryReader(String);

impl RecordingReader for InMemoryReader {
    fn read_to_string(&self, _path: &std::path::Path) -> Result<String, io::Error> {
        Ok(self.0.clone())
    }
}

#[tokio::test]
async fn end_to_end_human_mode_writes_only_stdout_and_leaves_stderr_empty() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../core/fixtures/real/subagent_macro_inmem.jsonl");
    let cli = Cli {
        recording: fixture,
        json: false,
    };
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();

    let outcome = run(&cli, &FsRecordingReader, &mut stdout, &mut stderr).await;

    assert_eq!(outcome, Outcome::Success);
    assert!(
        stderr.is_empty(),
        "stderr must be empty on success, got: {}",
        String::from_utf8_lossy(&stderr)
    );
    let out = String::from_utf8(stdout).expect("valid utf-8 stdout");
    assert!(out.contains("── turn 0 · user ──"));
    assert!(out.contains("── turn 0 · agent · end of turn ──"));
    assert!(out.contains("── metadata ──"));
    assert!(out.contains("harness:  Macro"));
    assert!(out.contains("── stats ──"));
    assert!(out.contains("acp messages:    16"));
    assert!(out.contains("folded messages: 2"));
}

#[tokio::test]
async fn end_to_end_json_mode_writes_single_json_doc_to_stdout_and_leaves_stderr_empty() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../core/fixtures/real/subagent_macro_inmem.jsonl");
    let cli = Cli {
        recording: fixture,
        json: true,
    };
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();

    let outcome = run(&cli, &FsRecordingReader, &mut stdout, &mut stderr).await;

    assert_eq!(outcome, Outcome::Success);
    assert!(
        stderr.is_empty(),
        "stderr must be empty on success, got: {}",
        String::from_utf8_lossy(&stderr)
    );
    let out = String::from_utf8(stdout).expect("valid utf-8 stdout");
    assert!(out.ends_with('\n'));
    assert_eq!(out.lines().count(), 1);
    let doc: serde_json::Value = serde_json::from_str(&out).expect("valid json on stdout");
    assert_eq!(doc["messages"].as_array().map(Vec::len), Some(2));
    assert_eq!(doc["metadata"]["harness"], "macro");
    assert_eq!(doc["stats"]["acpMessages"], 16);
    assert_eq!(doc["stats"]["foldedMessages"], 2);
}

#[tokio::test]
async fn end_to_end_missing_file_writes_only_stderr_and_leaves_stdout_empty() {
    let missing = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("does-not-exist-recording.jsonl");
    let cli = Cli {
        recording: missing.clone(),
        json: false,
    };
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();

    let outcome = run(&cli, &FsRecordingReader, &mut stdout, &mut stderr).await;

    assert_eq!(outcome, Outcome::Failed);
    assert!(stdout.is_empty(), "stdout must stay empty on load failure");
    let err = String::from_utf8(stderr).expect("valid utf-8 stderr");
    assert!(err.contains(&format!("error: cannot load {}", missing.display())));
    assert!(err.contains("failed to read recording"));
}

#[tokio::test]
async fn end_to_end_malformed_line_writes_only_stderr_and_leaves_stdout_empty() {
    let reader = InMemoryReader(
        "{\"direction\":\"to_server\",\"content\":{\"type\":\"event\",\"event\":\"acp_ready\"}}\n\n{bad\n"
            .to_owned(),
    );
    let cli = Cli {
        recording: PathBuf::from("broken.jsonl"),
        json: true,
    };
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();

    let outcome = run(&cli, &reader, &mut stdout, &mut stderr).await;

    assert_eq!(outcome, Outcome::Failed);
    assert!(stdout.is_empty(), "stdout must stay empty on parse failure");
    let err = String::from_utf8(stderr).expect("valid utf-8 stderr");
    assert!(err.contains("error: cannot load broken.jsonl: line 3 is not a recorded frame:"));
}

#[tokio::test]
async fn end_to_end_stdout_write_failure_reports_to_stderr_and_fails() {
    let reader = InMemoryReader(String::new());
    let cli = Cli {
        recording: PathBuf::from("empty.jsonl"),
        json: false,
    };
    let mut stdout = FailingWriter;
    let mut stderr = Vec::new();

    let outcome = run(&cli, &reader, &mut stdout, &mut stderr).await;

    assert_eq!(outcome, Outcome::Failed);
    let err = String::from_utf8(stderr).expect("valid utf-8 stderr");
    assert!(err.contains("error: cannot write output: failed to write output: broken pipe"));
}
