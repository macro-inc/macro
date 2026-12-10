use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Mutex;
use std::time::Duration;

use clap::Parser as _;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
use uuid::Uuid;

use crate::core::{
    AttachmentFlagBackfillStore, BackfillMode, BackfillRequest, BackfillScope, BlockBatchCounts,
    BlockBatchError, BlockNumber, BlockPassConfig, BlocksPerBatch, Concurrency,
    LinkBackfillOutcome, Outcome, parse_blocks_per_batch, parse_concurrency,
};
use crate::inbound::Cli;

use super::{CliIo, run_with_io};

fn macro_id(value: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(value.to_owned()).expect("valid macro user id")
}

fn block(value: i64) -> BlockNumber {
    BlockNumber::try_from_i64(value).expect("non-negative block number")
}

#[derive(Default)]
struct FakeStore {
    links_by_user: HashMap<MacroUserIdStr<'static>, Vec<Uuid>>,
    unflagged_by_link: HashMap<Uuid, LinkBackfillOutcome>,
    fail_links: HashMap<Uuid, &'static str>,
    table_blocks: BlockNumber,
    fail_block_at: Option<i64>,
    calls: Mutex<usize>,
    write_calls: Mutex<usize>,
}

impl FakeStore {
    fn call_count(&self) -> usize {
        *self.calls.lock().expect("lock calls")
    }

    fn write_call_count(&self) -> usize {
        *self.write_calls.lock().expect("lock write_calls")
    }
}

impl AttachmentFlagBackfillStore for FakeStore {
    async fn list_link_ids_for_macro_id(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Uuid>, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        let owned = MacroUserIdStr::try_from(macro_id.as_ref().to_owned()).expect("owned macro id");
        Ok(self.links_by_user.get(&owned).cloned().unwrap_or_default())
    }

    async fn count_unflagged_link_attachment_threads(
        &self,
        link_id: Uuid,
        _max_threads: i64,
    ) -> Result<LinkBackfillOutcome, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        if let Some(msg) = self.fail_links.get(&link_id) {
            return Err(report!("{msg}"));
        }
        Ok(self
            .unflagged_by_link
            .get(&link_id)
            .copied()
            .unwrap_or(LinkBackfillOutcome::Count(0)))
    }

    async fn flag_link_attachment_threads(
        &self,
        link_id: Uuid,
        _max_threads: i64,
    ) -> Result<LinkBackfillOutcome, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        *self.write_calls.lock().expect("lock write_calls") += 1;
        if let Some(msg) = self.fail_links.get(&link_id) {
            return Err(report!("{msg}"));
        }
        Ok(self
            .unflagged_by_link
            .get(&link_id)
            .copied()
            .unwrap_or(LinkBackfillOutcome::Count(0)))
    }

    async fn email_attachments_block_count(&self) -> Result<BlockNumber, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        Ok(self.table_blocks)
    }

    async fn count_unflagged_attachment_threads_in_blocks(
        &self,
        first_block: BlockNumber,
        _end_block: BlockNumber,
    ) -> Result<u64, BlockBatchError> {
        *self.calls.lock().expect("lock calls") += 1;
        if self.fail_block_at == Some(first_block.get()) {
            return Err(BlockBatchError::Retryable(report!(
                "counting unflagged attachment threads in blocks failed"
            )));
        }
        Ok(4)
    }

    async fn flag_attachment_threads_in_blocks(
        &self,
        first_block: BlockNumber,
        _end_block: BlockNumber,
    ) -> Result<BlockBatchCounts, BlockBatchError> {
        *self.calls.lock().expect("lock calls") += 1;
        *self.write_calls.lock().expect("lock write_calls") += 1;
        if self.fail_block_at == Some(first_block.get()) {
            return Err(BlockBatchError::Retryable(report!(
                "backfilling attachment flags in blocks failed"
            )));
        }
        Ok(BlockBatchCounts {
            missing: 5,
            flagged: 4,
        })
    }

    async fn sleep(&self, _duration: Duration) {}
}

#[tokio::test]
async fn execute_refuses_on_non_tty_or_declined_confirmation_without_running_or_leaking_email() {
    let user = macro_id("macro|alice@example.com");
    let store = FakeStore::default();
    let request = BackfillRequest {
        environment: Environment::Production,
        mode: BackfillMode::Execute,
        database: "macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb".to_owned(),
        concurrency: parse_concurrency("2").expect("two"),
    };
    let cli = Cli::try_parse_from([
        "backfill_attachment_flags",
        "--env",
        "prod",
        "--macro-id",
        "macro|alice@example.com",
        "--concurrency",
        "2",
        "--execute",
        "--json",
    ])
    .expect("parse cli");

    let mut non_tty_io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: Cursor::new("yes\n"),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(
        &cli,
        request.clone(),
        BackfillScope::Users(vec![user.clone()]),
        &store,
        true,
        &mut non_tty_io,
    )
    .await
    .expect("run non-tty");
    assert_eq!(outcome, Outcome::Refused);
    assert!(non_tty_io.stdout.is_empty());
    assert_eq!(store.call_count(), 0);
    let non_tty_stderr = String::from_utf8(non_tty_io.diagnostics).expect("utf-8 stderr");
    assert!(
        !non_tty_stderr.contains("alice@example.com"),
        "{non_tty_stderr}"
    );

    let mut eof_io = CliIo {
        stdin_is_terminal: true,
        stderr_is_terminal: true,
        input: Cursor::new(""),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(
        &cli,
        request,
        BackfillScope::Users(vec![user]),
        &store,
        true,
        &mut eof_io,
    )
    .await
    .expect("run eof");
    assert_eq!(outcome, Outcome::Refused);
    assert!(eof_io.stdout.is_empty());
    let stderr = String::from_utf8(eof_io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("1 macro ID"), "{stderr}");
    assert!(stderr.contains("concurrency 2"), "{stderr}");
    assert!(
        stderr.contains("macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb"),
        "{stderr}"
    );
    assert!(!stderr.contains("alice@example.com"), "{stderr}");
    assert_eq!(store.call_count(), 0);
}

#[tokio::test]
async fn confirmed_execute_user_pass_partial_failure_keeps_macro_ids_out_of_stderr() {
    let ok_user = macro_id("macro|alice@example.com");
    let failed_user = macro_id("macro|bob@example.com");
    let ok_link = Uuid::now_v7();
    let failed_link = Uuid::now_v7();

    let mut store = FakeStore::default();
    store.links_by_user.insert(ok_user.clone(), vec![ok_link]);
    store
        .links_by_user
        .insert(failed_user.clone(), vec![failed_link]);
    store
        .unflagged_by_link
        .insert(ok_link, LinkBackfillOutcome::Count(3));
    store
        .unflagged_by_link
        .insert(failed_link, LinkBackfillOutcome::TooManyThreads);

    let request = BackfillRequest {
        environment: Environment::Local,
        mode: BackfillMode::Execute,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        concurrency: Concurrency::DEFAULT,
    };
    let cli = Cli::try_parse_from([
        "backfill_attachment_flags",
        "--env",
        "local",
        "--macro-id",
        "macro|alice@example.com,macro|bob@example.com",
        "--execute",
        "--json",
    ])
    .expect("parse cli");

    let mut io = CliIo {
        stdin_is_terminal: true,
        stderr_is_terminal: true,
        input: Cursor::new("yes\n"),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };

    let outcome = run_with_io(
        &cli,
        request,
        BackfillScope::Users(vec![ok_user.clone(), failed_user.clone()]),
        &store,
        true,
        &mut io,
    )
    .await
    .expect("run confirmed execute");

    assert_eq!(outcome, Outcome::PartialFailure);
    assert_eq!(store.write_call_count(), 2);

    let stdout = String::from_utf8(io.stdout).expect("utf-8 stdout");
    assert_eq!(stdout.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    assert_eq!(parsed["pass"], "users");
    assert_eq!(parsed["mode"], "execute");
    assert_eq!(parsed["total_users"], 2);
    assert_eq!(parsed["succeeded_users"], 1);
    assert_eq!(parsed["failed_users"], 1);
    assert_eq!(parsed["total_flagged_threads"], 3);
    assert_eq!(parsed["results"][0]["macro_id"], ok_user.to_string());
    assert_eq!(parsed["results"][1]["macro_id"], failed_user.to_string());
    assert_eq!(parsed["results"][1]["status"], "failed");

    let stderr = String::from_utf8(io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("1 user failed"), "{stderr}");
    assert!(!stderr.contains("alice@example.com"), "{stderr}");
    assert!(!stderr.contains("bob@example.com"), "{stderr}");
}

#[tokio::test]
async fn dry_run_block_pass_scans_without_writes_and_interrupted_execute_reports_resume_block() {
    let dry_store = FakeStore {
        table_blocks: block(100),
        ..FakeStore::default()
    };

    let dry_cli = Cli::try_parse_from(["backfill_attachment_flags", "--env", "local", "--json"])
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
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::DryRun,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::DEFAULT,
        },
        BackfillScope::Blocks(BlockPassConfig {
            start_block: block(0),
            end_block: None,
            blocks_per_batch: BlocksPerBatch::DEFAULT,
            pause: Duration::from_millis(200),
        }),
        &dry_store,
        true,
        &mut dry_io,
    )
    .await
    .expect("run dry-run blocks");

    assert_eq!(dry_outcome, Outcome::Success);
    assert_eq!(dry_store.write_call_count(), 0);
    assert!(dry_io.diagnostics.is_empty());
    let dry_stdout = String::from_utf8(dry_io.stdout).expect("utf-8 stdout");
    let parsed_dry: serde_json::Value = serde_json::from_str(&dry_stdout).expect("valid json");
    assert_eq!(parsed_dry["pass"], "blocks");
    assert_eq!(parsed_dry["mode"], "dry-run");
    assert_eq!(parsed_dry["unflagged_thread_updates"], 8);
    assert_eq!(parsed_dry["flagged_thread_updates"], 0);
    assert_eq!(parsed_dry["next_start_block"], 100);

    let fail_store = FakeStore {
        table_blocks: block(100),
        fail_block_at: Some(50),
        ..FakeStore::default()
    };
    let exec_cli = Cli::try_parse_from([
        "backfill_attachment_flags",
        "--env",
        "local",
        "--all-blocks",
        "--blocks-per-batch",
        "50",
        "--execute",
        "--yes",
        "--json",
    ])
    .expect("parse execute blocks cli");
    let mut exec_io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: Cursor::new(""),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let exec_outcome = run_with_io(
        &exec_cli,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::Execute,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::DEFAULT,
        },
        BackfillScope::Blocks(BlockPassConfig {
            start_block: block(0),
            end_block: None,
            blocks_per_batch: parse_blocks_per_batch("50").expect("50"),
            pause: Duration::from_millis(200),
        }),
        &fail_store,
        true,
        &mut exec_io,
    )
    .await
    .expect("run interrupted execute blocks");

    assert_eq!(exec_outcome, Outcome::PartialFailure);
    let exec_stdout = String::from_utf8(exec_io.stdout).expect("utf-8 stdout");
    let parsed_exec: serde_json::Value = serde_json::from_str(&exec_stdout).expect("valid json");
    assert_eq!(parsed_exec["completed"], false);
    assert_eq!(parsed_exec["next_start_block"], 50);
    let exec_stderr = String::from_utf8(exec_io.diagnostics).expect("utf-8 stderr");
    assert!(
        exec_stderr.contains("resume with --start-block 50"),
        "{exec_stderr}"
    );
}
