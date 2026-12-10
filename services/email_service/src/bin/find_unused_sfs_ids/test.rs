use std::collections::{BTreeSet, HashSet};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Mutex;

use clap::Parser as _;
use macro_env::Environment;
use rootcause::Report;
use uuid::Uuid;

use crate::core::{
    ExtractionConcurrency, FindUnusedSfsRequest, MappingCatalogStore, Outcome, UnusedArtifactStore,
};
use crate::inbound::Cli;

use super::{CliIo, run_with_io};

struct StaticCatalogStore;

impl MappingCatalogStore for StaticCatalogStore {
    async fn fetch_all_mapping_destinations(&self) -> Result<Vec<String>, Report> {
        Ok(Vec::new())
    }
}

struct CountingArtifactStore {
    used: HashSet<Uuid>,
    cached: BTreeSet<Uuid>,
    write_calls: Mutex<usize>,
}

impl CountingArtifactStore {
    fn new() -> Self {
        let u1 = Uuid::parse_str("11111111-1111-4111-8111-111111111111").expect("u1");
        let u2 = Uuid::parse_str("22222222-2222-4222-8222-222222222222").expect("u2");
        Self {
            used: HashSet::from([u1]),
            cached: BTreeSet::from([u1, u2]),
            write_calls: Mutex::new(0),
        }
    }

    fn write_call_count(&self) -> usize {
        *self.write_calls.lock().expect("lock write_calls")
    }
}

impl UnusedArtifactStore for CountingArtifactStore {
    async fn load_used_uuids(&self) -> Result<HashSet<Uuid>, Report> {
        Ok(self.used.clone())
    }

    async fn load_cached_mapping_uuids(&self) -> Result<Option<BTreeSet<Uuid>>, Report> {
        Ok(Some(self.cached.clone()))
    }

    async fn save_mapping_uuids(&self, _uuids: &[Uuid]) -> Result<(), Report> {
        Ok(())
    }

    async fn write_unused_uuids(&self, _uuids: &[Uuid], _overwrite: bool) -> Result<(), Report> {
        *self.write_calls.lock().expect("lock write_calls") += 1;
        Ok(())
    }
}

fn sample_request(overwrite: bool, replacing_existing_output: bool) -> FindUnusedSfsRequest {
    FindUnusedSfsRequest {
        environment: Environment::Local,
        database: Some("127.0.0.1:5432/macrodb".to_owned()),
        used_uuids_file: PathBuf::from("used_sfs_uuids.txt"),
        all_mappings_file: PathBuf::from("all_sfs_mappings.txt"),
        unused_uuids_file: PathBuf::from("unused_sfs_uuids.txt"),
        extraction_concurrency: ExtractionConcurrency::DEFAULT,
        overwrite,
        replacing_existing_output,
    }
}

#[tokio::test]
async fn overwrite_on_existing_output_refuses_non_tty_and_eof_without_modifying_files() {
    let catalog = StaticCatalogStore;
    let artifacts = CountingArtifactStore::new();
    let cli = Cli::try_parse_from([
        "find_unused_sfs_ids",
        "--env",
        "local",
        "--overwrite",
        "--json",
    ])
    .expect("parse cli");

    // Non-TTY refuses before prompting or writing output.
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
        &catalog,
        &artifacts,
        true,
        true,
        &mut non_tty_io,
    )
    .await
    .expect("run non-tty");
    assert_eq!(outcome, Outcome::Refused);
    assert!(non_tty_io.stdout.is_empty());
    assert_eq!(artifacts.write_call_count(), 0);

    // Interactive EOF refuses before writing output and shows sanitized details on stderr.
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
        &catalog,
        &artifacts,
        true,
        true,
        &mut eof_io,
    )
    .await
    .expect("run eof");
    assert_eq!(outcome, Outcome::Refused);
    assert!(eof_io.stdout.is_empty());
    let stderr = String::from_utf8(eof_io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("127.0.0.1:5432/macrodb"), "{stderr}");
    assert!(stderr.contains("unused_sfs_uuids.txt"), "{stderr}");
    assert_eq!(artifacts.write_call_count(), 0);
}

#[tokio::test]
async fn confirmed_overwrite_renders_single_line_json_on_stdout() {
    let catalog = StaticCatalogStore;
    let artifacts = CountingArtifactStore::new();
    let cli = Cli::try_parse_from([
        "find_unused_sfs_ids",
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
        &catalog,
        &artifacts,
        true,
        true,
        &mut confirmed_io,
    )
    .await
    .expect("run confirmed overwrite");
    assert_eq!(outcome, Outcome::Success);
    assert_eq!(artifacts.write_call_count(), 1);

    let stdout = String::from_utf8(confirmed_io.stdout).expect("utf-8 stdout");
    assert_eq!(stdout.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    assert_eq!(parsed["environment"], "local");
    assert_eq!(parsed["cache_reused"], true);
    assert_eq!(parsed["total_used_uuids"], 1);
    assert_eq!(parsed["total_mapping_uuids"], 2);
    assert_eq!(parsed["unused_uuids"], 1);
}
