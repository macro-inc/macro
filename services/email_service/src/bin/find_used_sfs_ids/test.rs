use std::collections::HashSet;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Mutex;

use clap::Parser as _;
use macro_env::Environment;
use rootcause::Report;
use uuid::Uuid;

use crate::core::{
    FetchBatchSize, FindUsedSfsRequest, MessageBody, MessageScanStore, Outcome, PrefetchBatches,
    ProgressBatchSize, ScanArtifactStore, default_sfs_domain_for_environment,
};
use crate::inbound::Cli;

use super::{CliIo, run_with_io};

struct SingleMessageDb {
    message_id: Uuid,
    sfs_uuid: Uuid,
}

impl SingleMessageDb {
    fn new() -> Self {
        Self {
            message_id: Uuid::now_v7(),
            sfs_uuid: Uuid::parse_str("4e369509-666f-4d00-a321-4a7f0faa1304").expect("valid uuid"),
        }
    }
}

impl MessageScanStore for SingleMessageDb {
    async fn fetch_all_message_ids(&self) -> Result<Vec<Uuid>, Report> {
        Ok(vec![self.message_id])
    }

    async fn fetch_message_bodies_batch(
        &self,
        _message_ids: &[Uuid],
    ) -> Result<Vec<MessageBody>, Report> {
        Ok(vec![MessageBody {
            id: self.message_id,
            body_html_sanitized: Some(format!(
                r#"<img src="http://localhost:8100/file/{}">"#,
                self.sfs_uuid
            )),
        }])
    }
}

#[derive(Default)]
struct CountingArtifactStore {
    reset_calls: Mutex<usize>,
    written_uuids: Mutex<Vec<Uuid>>,
}

impl CountingArtifactStore {
    fn reset_call_count(&self) -> usize {
        *self.reset_calls.lock().expect("lock reset_calls")
    }
}

impl ScanArtifactStore for CountingArtifactStore {
    async fn load_cached_message_ids(&self) -> Result<Option<Vec<Uuid>>, Report> {
        Ok(None)
    }

    async fn save_message_ids(&self, _ids: &[Uuid]) -> Result<(), Report> {
        Ok(())
    }

    async fn load_existing_used_uuids(&self) -> Result<HashSet<Uuid>, Report> {
        Ok(HashSet::new())
    }

    async fn load_processed_message_ids(&self) -> Result<HashSet<Uuid>, Report> {
        Ok(HashSet::new())
    }

    async fn reset_outputs_for_overwrite(&self) -> Result<(), Report> {
        *self.reset_calls.lock().expect("lock reset_calls") += 1;
        Ok(())
    }

    async fn append_used_uuids(&self, uuids: &[Uuid]) -> Result<(), Report> {
        self.written_uuids
            .lock()
            .expect("lock written_uuids")
            .extend_from_slice(uuids);
        Ok(())
    }

    async fn append_processed_message_ids(&self, _ids: &[Uuid]) -> Result<(), Report> {
        Ok(())
    }
}

fn sample_request(overwrite: bool, replacing_existing_output: bool) -> FindUsedSfsRequest {
    FindUsedSfsRequest {
        environment: Environment::Local,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        sfs_domain: default_sfs_domain_for_environment(Environment::Local).expect("local domain"),
        message_ids_file: PathBuf::from("message_ids.txt"),
        used_uuids_file: PathBuf::from("used_sfs_uuids.txt"),
        processed_file: PathBuf::from("message_ids.processed"),
        fetch_batch_size: FetchBatchSize::DEFAULT,
        progress_batch_size: ProgressBatchSize::DEFAULT,
        prefetch_batches: PrefetchBatches::DEFAULT,
        overwrite,
        replacing_existing_output,
    }
}

#[tokio::test]
async fn overwrite_on_existing_output_refuses_non_tty_and_eof_without_modifying_files() {
    let db = SingleMessageDb::new();
    let artifacts = CountingArtifactStore::default();
    let cli = Cli::try_parse_from([
        "find_used_sfs_ids",
        "--env",
        "local",
        "--overwrite",
        "--json",
    ])
    .expect("parse cli");

    // Non-TTY refuses before prompting or resetting output.
    let mut non_tty_io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: Cursor::new("yes\n"),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(
        &cli,
        sample_request(true, true),
        &db,
        &artifacts,
        true,
        &mut non_tty_io,
    )
    .await
    .expect("run non-tty");
    assert_eq!(outcome, Outcome::Refused);
    assert!(non_tty_io.stdout.is_empty());
    assert_eq!(artifacts.reset_call_count(), 0);

    // Interactive EOF refuses before resetting output and shows sanitized details on stderr.
    let mut eof_io = CliIo {
        stdin_is_terminal: true,
        stderr_is_terminal: true,
        input: Cursor::new(""),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(
        &cli,
        sample_request(true, true),
        &db,
        &artifacts,
        true,
        &mut eof_io,
    )
    .await
    .expect("run eof");
    assert_eq!(outcome, Outcome::Refused);
    assert!(eof_io.stdout.is_empty());
    let stderr = String::from_utf8(eof_io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("127.0.0.1:5432/macrodb"), "{stderr}");
    assert!(stderr.contains("localhost:8100"), "{stderr}");
    assert!(stderr.contains("used_sfs_uuids.txt"), "{stderr}");
    assert_eq!(artifacts.reset_call_count(), 0);
}

#[tokio::test]
async fn confirmed_overwrite_and_new_output_render_single_line_json_on_stdout() {
    let db = SingleMessageDb::new();
    let artifacts = CountingArtifactStore::default();
    let cli = Cli::try_parse_from([
        "find_used_sfs_ids",
        "--env",
        "local",
        "--overwrite",
        "--json",
    ])
    .expect("parse cli");

    let mut confirmed_io = CliIo {
        stdin_is_terminal: true,
        stderr_is_terminal: true,
        input: Cursor::new("yes\n"),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(
        &cli,
        sample_request(true, true),
        &db,
        &artifacts,
        true,
        &mut confirmed_io,
    )
    .await
    .expect("run confirmed overwrite");
    assert_eq!(outcome, Outcome::Success);
    assert_eq!(artifacts.reset_call_count(), 1);

    let stdout = String::from_utf8(confirmed_io.stdout).expect("utf-8 stdout");
    assert_eq!(stdout.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    assert_eq!(parsed["environment"], "local");
    assert_eq!(parsed["sfs_domain"], "localhost:8100");
    assert_eq!(parsed["messages_processed"], 1);
    assert_eq!(parsed["new_uuids_found"], 1);
    assert_eq!(parsed["total_unique_uuids"], 1);

    let stderr = String::from_utf8(confirmed_io.diagnostics).expect("utf-8 stderr");
    assert!(
        stderr.contains("Progress: 1/1 messages processed"),
        "{stderr}"
    );
}
