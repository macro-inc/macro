use std::io::Cursor;
use std::sync::Mutex;

use clap::Parser as _;
use macro_env::Environment;
use rootcause::Report;
use uuid::Uuid;

use crate::core::{
    BatchSize, LinkScope, MessageHtmlUpdate, MessageRow, Mode, Outcome, ReverseSfsRequest,
    ReverseSfsStore, SfsMapping,
};
use crate::inbound::Cli;

use super::{CliIo, run_with_io};

struct CountingStore {
    message_id: Uuid,
    sfs_url: String,
    source_url: String,
    update_calls: Mutex<usize>,
}

impl CountingStore {
    fn new() -> Self {
        Self {
            message_id: Uuid::now_v7(),
            sfs_url: "https://static-file-service.macro.com/file/test-1".to_owned(),
            source_url: "https://origin.example/logo.png".to_owned(),
            update_calls: Mutex::new(0),
        }
    }

    fn update_call_count(&self) -> usize {
        *self.update_calls.lock().expect("lock update calls")
    }
}

impl ReverseSfsStore for CountingStore {
    async fn count_messages(&self, _scope: &LinkScope) -> Result<usize, Report> {
        Ok(1)
    }

    async fn fetch_message_ids_for_link(&self, _link_id: Uuid) -> Result<Vec<Uuid>, Report> {
        Ok(vec![self.message_id])
    }

    async fn fetch_all_message_ids(&self) -> Result<Vec<Uuid>, Report> {
        Ok(vec![self.message_id])
    }

    async fn fetch_messages_by_ids(&self, _ids: &[Uuid]) -> Result<Vec<MessageRow>, Report> {
        Ok(vec![MessageRow {
            id: self.message_id,
            body_html_sanitized: Some(format!(r#"<img src="{}">"#, self.sfs_url)),
        }])
    }

    async fn lookup_source_urls_bulk(
        &self,
        _destination_urls: &[String],
    ) -> Result<Vec<SfsMapping>, Report> {
        Ok(vec![SfsMapping {
            source: self.source_url.clone(),
            destination: self.sfs_url.clone(),
        }])
    }

    async fn bulk_update_message_html(&self, updates: &[MessageHtmlUpdate]) -> Result<u64, Report> {
        *self.update_calls.lock().expect("lock update calls") += 1;
        Ok(u64::try_from(updates.len()).expect("usize fits u64"))
    }
}

fn sample_request(mode: Mode) -> ReverseSfsRequest {
    ReverseSfsRequest {
        environment: Environment::Local,
        mode,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        scope: LinkScope::AllLinks,
        batch_size: BatchSize::DEFAULT,
        offset: 0,
    }
}

#[tokio::test]
async fn execute_refuses_on_non_tty_or_eof_without_updating_anything() {
    let store = CountingStore::new();
    let cli = Cli::try_parse_from([
        "reverse_sfs_mappings",
        "--env",
        "local",
        "--all-links",
        "--execute",
        "--json",
    ])
    .expect("parse cli");

    // Non-TTY refuses before prompting or updating.
    let mut non_tty_io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: Cursor::new("yes\n"),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(
        &cli,
        sample_request(Mode::Execute),
        &store,
        true,
        &mut non_tty_io,
    )
    .await
    .expect("run non-tty");
    assert_eq!(outcome, Outcome::Refused);
    assert!(non_tty_io.stdout.is_empty());
    assert_eq!(store.update_call_count(), 0);

    // Interactive EOF refuses before updating and prints sanitized target summary to stderr.
    let mut eof_io = CliIo {
        stdin_is_terminal: true,
        stderr_is_terminal: true,
        input: Cursor::new(""),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(
        &cli,
        sample_request(Mode::Execute),
        &store,
        true,
        &mut eof_io,
    )
    .await
    .expect("run eof");
    assert_eq!(outcome, Outcome::Refused);
    assert!(eof_io.stdout.is_empty());
    let stderr = String::from_utf8(eof_io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("127.0.0.1:5432/macrodb"), "{stderr}");
    assert!(stderr.contains("all messages"), "{stderr}");
    assert_eq!(store.update_call_count(), 0);
}

#[tokio::test]
async fn dry_run_and_confirmed_execute_render_json_on_stdout() {
    let store = CountingStore::new();

    // Dry-run makes zero DB writes.
    let dry_cli = Cli::try_parse_from(["reverse_sfs_mappings", "--env", "local", "--json"])
        .expect("parse dry-run cli");
    let mut dry_io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: Cursor::new(""),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let dry_outcome = run_with_io(
        &dry_cli,
        sample_request(Mode::DryRun),
        &store,
        true,
        &mut dry_io,
    )
    .await
    .expect("run dry-run");
    assert_eq!(dry_outcome, Outcome::Success);
    assert_eq!(store.update_call_count(), 0);

    let dry_stdout = String::from_utf8(dry_io.stdout).expect("utf-8 stdout");
    assert_eq!(dry_stdout.lines().count(), 1);
    let dry_json: serde_json::Value = serde_json::from_str(&dry_stdout).expect("valid json");
    assert_eq!(dry_json["mode"], "dry-run");
    assert_eq!(dry_json["messages_would_update"], 1);
    assert_eq!(dry_json["messages_updated"], 0);
    assert_eq!(dry_json["urls_reversed"], 1);

    // Confirmed execute writes updates and renders JSON on stdout.
    let exec_cli = Cli::try_parse_from([
        "reverse_sfs_mappings",
        "--env",
        "local",
        "--all-links",
        "--execute",
        "--json",
    ])
    .expect("parse execute cli");
    let mut exec_io = CliIo {
        stdin_is_terminal: true,
        stderr_is_terminal: true,
        input: Cursor::new("yes\n"),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let exec_outcome = run_with_io(
        &exec_cli,
        sample_request(Mode::Execute),
        &store,
        true,
        &mut exec_io,
    )
    .await
    .expect("run execute");
    assert_eq!(exec_outcome, Outcome::Success);
    assert_eq!(store.update_call_count(), 1);

    let exec_stdout = String::from_utf8(exec_io.stdout).expect("utf-8 stdout");
    assert_eq!(exec_stdout.lines().count(), 1);
    let exec_json: serde_json::Value = serde_json::from_str(&exec_stdout).expect("valid json");
    assert_eq!(exec_json["mode"], "execute");
    assert_eq!(exec_json["messages_would_update"], 1);
    assert_eq!(exec_json["messages_updated"], 1);
    assert_eq!(exec_json["urls_reversed"], 1);

    let exec_stderr = String::from_utf8(exec_io.diagnostics).expect("utf-8 stderr");
    assert!(
        exec_stderr.contains("Progress: 1/1 scanned"),
        "{exec_stderr}"
    );
}
