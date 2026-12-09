use std::collections::HashSet;
use std::sync::Mutex;

use chrono::DateTime;
use clap::Parser as _;

use crate::core::{ConnectionKey, ConnectionRecord, ConnectionStore, ScanPage};
use crate::inbound::{Cli, Outcome};
use crate::outbound::ResolvedTarget;

use super::{CliIo, run_with_io};

struct FakeStore {
    pages: Vec<(Vec<ConnectionRecord>, usize)>,
    fail_delete_sks: HashSet<String>,
    deleted: Mutex<Vec<ConnectionKey>>,
}

impl FakeStore {
    fn new(pages: Vec<(Vec<ConnectionRecord>, usize)>) -> Self {
        Self {
            pages,
            fail_delete_sks: HashSet::new(),
            deleted: Mutex::new(Vec::new()),
        }
    }

    fn with_delete_failures(mut self, sks: impl IntoIterator<Item = &'static str>) -> Self {
        self.fail_delete_sks = sks.into_iter().map(str::to_owned).collect();
        self
    }

    fn deleted_sks(&self) -> Vec<String> {
        self.deleted
            .lock()
            .expect("lock deleted")
            .iter()
            .map(|key| key.sk.clone())
            .collect()
    }
}

impl ConnectionStore for FakeStore {
    type Cursor = usize;

    async fn scan_page(
        &self,
        cursor: Option<Self::Cursor>,
    ) -> anyhow::Result<ScanPage<Self::Cursor>> {
        let index = cursor.unwrap_or(0);
        let (records, skipped_items) = self
            .pages
            .get(index)
            .cloned()
            .unwrap_or_else(|| (Vec::new(), 0));
        let next_cursor = if index + 1 < self.pages.len() {
            Some(index + 1)
        } else {
            None
        };

        Ok(ScanPage {
            records,
            skipped_items,
            next_cursor,
        })
    }

    async fn delete_connection(&self, key: &ConnectionKey) -> anyhow::Result<()> {
        if self.fail_delete_sks.contains(&key.sk) {
            anyhow::bail!("simulated DynamoDB error");
        }
        self.deleted.lock().expect("lock deleted").push(key.clone());
        Ok(())
    }
}

fn sample_store() -> FakeStore {
    FakeStore::new(vec![
        (
            vec![
                ConnectionRecord {
                    key: ConnectionKey {
                        pk: "#document#d1".to_owned(),
                        sk: "stale-1".to_owned(),
                    },
                    entity_type: "document".to_owned(),
                    created_at: 100,
                    last_ping: None,
                },
                ConnectionRecord {
                    key: ConnectionKey {
                        pk: "#document#d2".to_owned(),
                        sk: "fresh-1".to_owned(),
                    },
                    entity_type: "document".to_owned(),
                    created_at: 100,
                    last_ping: Some(999_000),
                },
            ],
            1,
        ),
        (
            vec![ConnectionRecord {
                key: ConnectionKey {
                    pk: "#user#u1".to_owned(),
                    sk: "stale-2".to_owned(),
                },
                entity_type: "user".to_owned(),
                created_at: 100,
                last_ping: Some(500_000),
            }],
            0,
        ),
    ])
}

fn local_target() -> ResolvedTarget {
    ResolvedTarget::resolve(
        macro_env::Environment::Local,
        None,
        None,
        Some("http://localhost:4566"),
        None,
        None,
    )
    .expect("local target")
}

#[tokio::test]
async fn dry_run_keeps_stdout_clean_for_human_and_json_and_performs_no_deletes() {
    let scanned_at = DateTime::from_timestamp_millis(1_000_000).expect("timestamp");
    let target = local_target();

    let human_cli = Cli::try_parse_from(["stale_connections", "--env", "local"]).expect("cli");
    let store = sample_store();
    let mut io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: b"".as_slice(),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(&human_cli, &target, &store, scanned_at, &mut io)
        .await
        .expect("dry-run succeeds");

    assert_eq!(outcome, Outcome::Success);
    assert!(store.deleted_sks().is_empty());
    let stdout_text = String::from_utf8(io.stdout).expect("UTF-8 stdout");
    let stderr_text = String::from_utf8(io.diagnostics).expect("UTF-8 stderr");
    assert!(stdout_text.contains("Mode: dry-run\n"));
    assert!(stdout_text.contains("Total connections: 3\n"));
    assert!(stdout_text.contains("Stale connections: 2 (66.7%)\n"));
    assert!(stderr_text.contains("Skipped 1 malformed item "));

    let json_cli =
        Cli::try_parse_from(["stale_connections", "--env", "local", "--json"]).expect("cli");
    let store = sample_store();
    let mut io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: b"".as_slice(),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(&json_cli, &target, &store, scanned_at, &mut io)
        .await
        .expect("json dry-run succeeds");

    assert_eq!(outcome, Outcome::Success);
    assert!(store.deleted_sks().is_empty());
    let stdout_text = String::from_utf8(io.stdout).expect("UTF-8 stdout");
    let stderr_text = String::from_utf8(io.diagnostics).expect("UTF-8 stderr");
    assert!(stdout_text.ends_with('\n'));
    assert_eq!(stdout_text.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&stdout_text).expect("valid JSON");
    assert_eq!(parsed["environment"], "local");
    assert_eq!(parsed["mode"], "dry-run");
    assert_eq!(parsed["total_connections"], 3);
    assert_eq!(parsed["stale_connections"], 2);
    assert_eq!(parsed["deleted_connections"], 0);
    assert!(stderr_text.contains("Skipped 1 malformed item "));
}

#[tokio::test]
async fn execute_without_tty_or_yes_refuses_before_deletes_even_on_local() {
    let cli =
        Cli::try_parse_from(["stale_connections", "--env", "local", "--execute"]).expect("cli");
    let target = local_target();
    let store = sample_store();
    let scanned_at = DateTime::from_timestamp_millis(1_000_000).expect("timestamp");
    let mut io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: b"yes\n".as_slice(),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };

    let outcome = run_with_io(&cli, &target, &store, scanned_at, &mut io)
        .await
        .expect("refusal is clean outcome");

    assert_eq!(outcome, Outcome::Refused);
    assert!(io.stdout.is_empty());
    assert!(store.deleted_sks().is_empty());
    let stderr_text = String::from_utf8(io.diagnostics).expect("UTF-8 stderr");
    assert!(stderr_text.contains("--yes"));
}

#[tokio::test]
async fn execute_prompts_on_stderr_and_respects_approval_refusal_and_eof() {
    let cli = Cli::try_parse_from(["stale_connections", "--env", "local", "--execute", "--json"])
        .expect("cli");
    let target = local_target();
    let scanned_at = DateTime::from_timestamp_millis(1_000_000).expect("timestamp");

    for rejection in [b"no\n".as_slice(), b"".as_slice()] {
        let store = sample_store();
        let mut io = CliIo {
            stdin_is_terminal: true,
            stderr_is_terminal: true,
            input: rejection,
            stdout: Vec::new(),
            diagnostics: Vec::new(),
        };

        let outcome = run_with_io(&cli, &target, &store, scanned_at, &mut io)
            .await
            .expect("rejection completes");

        assert_eq!(outcome, Outcome::Refused);
        assert!(io.stdout.is_empty());
        assert!(store.deleted_sks().is_empty());
        let stderr_text = String::from_utf8(io.diagnostics).expect("UTF-8 stderr");
        assert!(stderr_text.contains("Delete 2 stale connections"));
        assert!(stderr_text.contains("no connections were deleted"));
    }

    let store = sample_store();
    let mut io = CliIo {
        stdin_is_terminal: true,
        stderr_is_terminal: true,
        input: b"yes\n".as_slice(),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(&cli, &target, &store, scanned_at, &mut io)
        .await
        .expect("approved execute succeeds");

    assert_eq!(outcome, Outcome::Success);
    assert_eq!(store.deleted_sks(), vec!["stale-1", "stale-2"]);
    let stdout_text = String::from_utf8(io.stdout).expect("UTF-8 stdout");
    let stderr_text = String::from_utf8(io.diagnostics).expect("UTF-8 stderr");
    assert!(stderr_text.contains("Delete 2 stale connections"));
    assert!(stderr_text.contains("Deleted 2/2 stale connections"));
    assert!(!stdout_text.contains("Delete 2 stale connections"));
    let parsed: serde_json::Value = serde_json::from_str(&stdout_text).expect("valid JSON");
    assert_eq!(parsed["mode"], "execute");
    assert_eq!(parsed["deleted_connections"], 2);
    assert_eq!(parsed["failed_deletions"], 0);
}

#[tokio::test]
async fn execute_with_yes_handles_partial_failures_without_polluting_stdout() {
    let cli = Cli::try_parse_from([
        "stale_connections",
        "--env",
        "local",
        "--execute",
        "--yes",
        "--json",
    ])
    .expect("cli");
    let target = local_target();
    let store = sample_store().with_delete_failures(["stale-1"]);
    let scanned_at = DateTime::from_timestamp_millis(1_000_000).expect("timestamp");
    let mut io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: b"".as_slice(),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };

    let outcome = run_with_io(&cli, &target, &store, scanned_at, &mut io)
        .await
        .expect("partial failure returns outcome");

    assert_eq!(outcome, Outcome::Failed);
    assert_eq!(store.deleted_sks(), vec!["stale-2"]);

    let stdout_text = String::from_utf8(io.stdout).expect("UTF-8 stdout");
    let stderr_text = String::from_utf8(io.diagnostics).expect("UTF-8 stderr");
    assert!(stderr_text.contains("Failed to delete #document#d1/stale-1"));
    assert_eq!(stdout_text.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&stdout_text).expect("valid JSON");
    assert_eq!(parsed["deleted_connections"], 1);
    assert_eq!(parsed["failed_deletions"], 1);
}

#[tokio::test]
async fn execute_skips_prompt_when_no_stale_connections_exist() {
    let cli =
        Cli::try_parse_from(["stale_connections", "--env", "local", "--execute"]).expect("cli");
    let target = local_target();
    let store = FakeStore::new(vec![(
        vec![ConnectionRecord {
            key: ConnectionKey {
                pk: "#document#d2".to_owned(),
                sk: "fresh-1".to_owned(),
            },
            entity_type: "document".to_owned(),
            created_at: 100,
            last_ping: Some(999_000),
        }],
        0,
    )]);
    let scanned_at = DateTime::from_timestamp_millis(1_000_000).expect("timestamp");
    let mut io = CliIo {
        stdin_is_terminal: true,
        stderr_is_terminal: true,
        input: b"".as_slice(),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };

    let outcome = run_with_io(&cli, &target, &store, scanned_at, &mut io)
        .await
        .expect("zero stale execute succeeds");

    assert_eq!(outcome, Outcome::Success);
    assert!(io.diagnostics.is_empty());
    assert!(store.deleted_sks().is_empty());
    let stdout_text = String::from_utf8(io.stdout).expect("UTF-8 stdout");
    assert!(stdout_text.contains("Stale connections: 0 (0.0%)\n"));
    assert!(stdout_text.contains("Deleted connections: 0\n"));
}
