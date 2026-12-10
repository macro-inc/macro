use std::io::Cursor;
use std::num::NonZeroUsize;
use std::sync::Mutex;

use clap::Parser as _;
use futures::stream;
use macro_env::Environment;
use rootcause::Report;
use uuid::Uuid;

use crate::core::{
    BatchSize, BulkDeleteItem, CleanupRequest, MappingStore, Outcome, SfsDeleter, SfsItemOutcome,
};
use crate::inbound::Cli;

use super::{CliIo, run_execute_with_io};

#[derive(Default)]
struct CountingSfsDeleter {
    bulk_calls: Mutex<usize>,
}

impl CountingSfsDeleter {
    fn call_count(&self) -> usize {
        *self.bulk_calls.lock().expect("lock bulk calls")
    }
}

impl SfsDeleter for CountingSfsDeleter {
    async fn bulk_delete(&self, uuids: &[Uuid]) -> Result<Vec<BulkDeleteItem>, Report> {
        *self.bulk_calls.lock().expect("lock bulk calls") += 1;
        Ok(uuids
            .iter()
            .copied()
            .map(|file_id| BulkDeleteItem {
                file_id,
                outcome: SfsItemOutcome::Deleted,
            })
            .collect())
    }

    async fn delete_one(&self, _uuid: Uuid) -> SfsItemOutcome {
        SfsItemOutcome::Deleted
    }
}

#[derive(Default)]
struct CountingMappingStore {
    delete_calls: Mutex<usize>,
}

impl CountingMappingStore {
    fn call_count(&self) -> usize {
        *self.delete_calls.lock().expect("lock delete calls")
    }
}

impl MappingStore for CountingMappingStore {
    async fn bulk_delete_mappings(&self, destination_urls: &[String]) -> Result<u64, Report> {
        *self.delete_calls.lock().expect("lock delete calls") += 1;
        Ok(u64::try_from(destination_urls.len()).expect("usize fits u64"))
    }

    async fn delete_mapping(&self, _destination_url: &str) -> Result<u64, Report> {
        *self.delete_calls.lock().expect("lock delete calls") += 1;
        Ok(1)
    }
}

fn sample_request(env: Environment) -> CleanupRequest {
    CleanupRequest {
        environment: env,
        database: Some("127.0.0.1:5432/macrodb".to_owned()),
        sfs_url: "http://localhost:8100".to_owned(),
        destination_url_prefix: "http://localhost:8100/file/".to_owned(),
        uuids_file: "/tmp/unused_sfs_uuids.txt".to_owned(),
        batch_size: BatchSize::DEFAULT,
        concurrency: NonZeroUsize::new(5).expect("non-zero"),
        total_uuids: 2,
    }
}

#[tokio::test]
async fn execute_refuses_on_non_tty_or_eof_without_deleting_anything() {
    let u1 = Uuid::now_v7();
    let u2 = Uuid::now_v7();
    let sfs = CountingSfsDeleter::default();
    let mappings = CountingMappingStore::default();
    let cli = Cli::try_parse_from([
        "cleanup_unused_sfs",
        "--env",
        "local",
        "--execute",
        "--json",
    ])
    .expect("parse cli");

    // Non-TTY refuses before prompting or deleting.
    let mut non_tty_io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: Cursor::new("yes\n"),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_execute_with_io(
        &cli,
        sample_request(Environment::Local),
        &sfs,
        &mappings,
        stream::iter([Ok(u1), Ok(u2)]),
        true,
        &mut non_tty_io,
    )
    .await
    .expect("run non-tty");
    assert_eq!(outcome, Outcome::Refused);
    assert!(non_tty_io.stdout.is_empty());
    assert_eq!(sfs.call_count(), 0);
    assert_eq!(mappings.call_count(), 0);

    // Interactive EOF refuses before deleting and displays target summary on stderr.
    let mut eof_io = CliIo {
        stdin_is_terminal: true,
        stderr_is_terminal: true,
        input: Cursor::new(""),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_execute_with_io(
        &cli,
        sample_request(Environment::Local),
        &sfs,
        &mappings,
        stream::iter([Ok(u1), Ok(u2)]),
        true,
        &mut eof_io,
    )
    .await
    .expect("run eof");
    assert_eq!(outcome, Outcome::Refused);
    assert!(eof_io.stdout.is_empty());
    let stderr = String::from_utf8(eof_io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("127.0.0.1:5432/macrodb"), "{stderr}");
    assert!(stderr.contains("http://localhost:8100/file/"), "{stderr}");
    assert!(stderr.contains("2 UUIDs"), "{stderr}");
    assert_eq!(sfs.call_count(), 0);
    assert_eq!(mappings.call_count(), 0);
}

#[tokio::test]
async fn confirmed_execute_deletes_and_renders_json_on_stdout() {
    let u1 = Uuid::now_v7();
    let u2 = Uuid::now_v7();
    let sfs = CountingSfsDeleter::default();
    let mappings = CountingMappingStore::default();
    let cli = Cli::try_parse_from([
        "cleanup_unused_sfs",
        "--env",
        "local",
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

    let outcome = run_execute_with_io(
        &cli,
        sample_request(Environment::Local),
        &sfs,
        &mappings,
        stream::iter([Ok(u1), Ok(u2)]),
        true,
        &mut io,
    )
    .await
    .expect("run confirmed execute");

    assert_eq!(outcome, Outcome::Success);
    assert_eq!(sfs.call_count(), 1);
    assert_eq!(mappings.call_count(), 1);

    let stdout = String::from_utf8(io.stdout).expect("utf-8 stdout");
    assert_eq!(stdout.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    assert_eq!(parsed["mode"], "execute");
    assert_eq!(parsed["sfs_deleted"], 2);
    assert_eq!(parsed["db_deleted"], 2);

    let stderr = String::from_utf8(io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("Progress: 2/2 processed"), "{stderr}");
}
