use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Result, bail};
use clap::{CommandFactory as _, error::ErrorKind};
use task_dedup_core::eval::{CorpusTask, EvalCorpus, PairCase, TaskSource};

use super::*;
use crate::core::{Scenario, SynthPair};

#[derive(Default)]
struct FakeStore {
    files: RefCell<HashMap<PathBuf, Vec<u8>>>,
}

impl FileStore for FakeStore {
    fn read(&self, path: &Path) -> Result<Vec<u8>> {
        self.files
            .borrow()
            .get(path)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("read {}: missing", path.display()))
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        self.files
            .borrow_mut()
            .insert(path.to_path_buf(), bytes.to_vec());
        Ok(())
    }
}

struct FakeModels {
    fail: bool,
}

impl PairOracle for FakeModels {
    async fn propose_synthetic(
        &self,
        scenario: &Scenario,
        _count: NonZeroUsize,
    ) -> Result<Vec<SynthPair>> {
        if self.fail {
            bail!("oracle unavailable");
        }
        if scenario.case == PairCase::Rephrasing {
            Ok(vec![SynthPair {
                a_title: "Add export".into(),
                a_body: "Export CSV".into(),
                b_title: "CSV export".into(),
                b_body: "Download CSV".into(),
            }])
        } else {
            Ok(Vec::new())
        }
    }

    async fn propose_mined(
        &self,
        scenario: &Scenario,
        _count: NonZeroUsize,
        _catalog: &str,
    ) -> Result<Vec<(String, String)>> {
        if self.fail {
            bail!("oracle unavailable");
        }
        if scenario.case == PairCase::Rephrasing {
            Ok(vec![("t1".into(), "t2".into())])
        } else {
            Ok(Vec::new())
        }
    }
}

impl PairVerifier for FakeModels {
    async fn verify_is_duplicate(&self, _a: &str, _b: &str) -> Option<bool> {
        Some(true)
    }
}

#[test]
fn clap_accepts_valid_generate_and_mine_invocations() {
    Cli::command().debug_assert();

    let gen_default =
        Cli::try_parse_from(["expand_eval_corpus", "generate", "--out", "synth.json"])
            .expect("default generate");
    assert_eq!(gen_default.concurrency.get(), 6);
    assert!(!gen_default.json);
    match gen_default.command {
        Command::Generate { per_scenario, out } => {
            assert_eq!(per_scenario.get(), 8);
            assert_eq!(out, PathBuf::from("synth.json"));
        }
        Command::Mine { .. } => panic!("expected generate subcommand"),
    }

    let gen_global = Cli::try_parse_from([
        "expand_eval_corpus",
        "--concurrency",
        "3",
        "--json",
        "generate",
        "--per-scenario",
        "4",
        "--out",
        "out/synth.json",
    ])
    .expect("generate with global flags before subcommand");
    assert_eq!(gen_global.concurrency.get(), 3);
    assert!(gen_global.json);

    let mine_cli = Cli::try_parse_from([
        "expand_eval_corpus",
        "mine",
        "--prod",
        "titles.json",
        "--prod",
        "bodies.json",
        "--per-scenario",
        "5",
        "--out",
        "mined.json",
        "--concurrency",
        "2",
        "--json",
    ])
    .expect("mine invocation");
    assert_eq!(mine_cli.concurrency.get(), 2);
    assert!(mine_cli.json);
    match mine_cli.command {
        Command::Mine {
            prod,
            per_scenario,
            out,
        } => {
            assert_eq!(
                prod,
                vec![PathBuf::from("titles.json"), PathBuf::from("bodies.json")]
            );
            assert_eq!(per_scenario.get(), 5);
            assert_eq!(out, PathBuf::from("mined.json"));
        }
        Command::Generate { .. } => panic!("expected mine subcommand"),
    }
}

#[test]
fn clap_rejects_invalid_counts_empty_paths_missing_flags_and_unknown_flags() {
    for args in [
        &["expand_eval_corpus"][..],
        &["expand_eval_corpus", "generate"],
        &["expand_eval_corpus", "generate", "--out", ""],
        &[
            "expand_eval_corpus",
            "generate",
            "--per-scenario",
            "0",
            "--out",
            "synth.json",
        ],
        &[
            "expand_eval_corpus",
            "generate",
            "--per-scenario",
            "-1",
            "--out",
            "synth.json",
        ],
        &[
            "expand_eval_corpus",
            "generate",
            "--concurrency",
            "0",
            "--out",
            "synth.json",
        ],
        &["expand_eval_corpus", "mine", "--out", "mined.json"],
        &["expand_eval_corpus", "mine", "--prod", "titles.json"],
        &[
            "expand_eval_corpus",
            "mine",
            "--prod",
            "",
            "--out",
            "mined.json",
        ],
        &[
            "expand_eval_corpus",
            "mine",
            "--prod",
            "titles.json",
            "--out",
            "",
        ],
        &[
            "expand_eval_corpus",
            "mine",
            "--prod",
            "titles.json",
            "--per-scenario",
            "0",
            "--out",
            "mined.json",
        ],
        &[
            "expand_eval_corpus",
            "--env",
            "prod",
            "generate",
            "--out",
            "synth.json",
        ],
        &[
            "expand_eval_corpus",
            "generate",
            "--unknown-flag",
            "--out",
            "synth.json",
        ],
    ] {
        assert!(Cli::try_parse_from(args).is_err(), "{args:?}");
    }

    let help = Cli::try_parse_from(["expand_eval_corpus", "--help"]).expect_err("help exits");
    assert_eq!(help.kind(), ErrorKind::DisplayHelp);
    let version =
        Cli::try_parse_from(["expand_eval_corpus", "--version"]).expect_err("version exits");
    assert_eq!(version.kind(), ErrorKind::DisplayVersion);
}

#[cfg(unix)]
#[test]
fn json_rejects_non_utf8_output_path_before_running() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt as _;

    let mut args = ["expand_eval_corpus", "generate", "--json", "--out"]
        .map(OsString::from)
        .to_vec();
    args.push(OsString::from_vec(vec![0xff]));
    let cli = Cli::try_parse_from(args).expect("parse OS path");
    assert!(cli.validate().is_err());
}

#[test]
fn outcome_maps_exhaustively_to_exit_codes() {
    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
}

#[tokio::test]
async fn generate_isolates_stdout_and_stderr_in_human_and_json_modes() {
    let models = FakeModels { fail: false };

    // Human mode
    let store = FakeStore::default();
    let cli = Cli::try_parse_from(["expand_eval_corpus", "generate", "--out", "synth.json"])
        .expect("parse");
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let outcome = execute(cli, &models, &models, &store, &mut stdout, &mut stderr).await;
    assert_eq!(outcome, Outcome::Success);

    let out_text = String::from_utf8(stdout).expect("UTF-8 stdout");
    let err_text = String::from_utf8(stderr).expect("UTF-8 stderr");
    assert_eq!(out_text, "Wrote 2 task(s), 1 pair(s) to synth.json\n");
    assert!(!out_text.contains("[generate]"));
    assert!(err_text.contains("[generate] rephrasing: proposed 1"));
    assert!(err_text.contains("[generate] rephrasing: kept 1 after verification"));

    // JSON mode
    let store = FakeStore::default();
    let cli = Cli::try_parse_from([
        "expand_eval_corpus",
        "generate",
        "--out",
        "synth.json",
        "--json",
    ])
    .expect("parse");
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let outcome = execute(cli, &models, &models, &store, &mut stdout, &mut stderr).await;
    assert_eq!(outcome, Outcome::Success);

    assert!(stdout.ends_with(b"\n"));
    assert_eq!(stdout.split(|byte| *byte == b'\n').count(), 2);
    let parsed: serde_json::Value = serde_json::from_slice(&stdout).expect("single JSON doc");
    assert_eq!(parsed["mode"], "generate");
    assert_eq!(parsed["out"], "synth.json");
    assert_eq!(parsed["tasks"], 2);
    assert_eq!(parsed["pairs"], 1);
    assert_eq!(parsed["scenarios"].as_array().map(Vec::len), Some(4));

    let err_text = String::from_utf8(stderr).expect("UTF-8 stderr");
    assert!(err_text.contains("[generate] rephrasing: proposed 1"));
    assert!(!err_text.contains("\"mode\""));
}

#[tokio::test]
async fn mine_isolates_stdout_and_stderr_in_human_and_json_modes() {
    let models = FakeModels { fail: false };
    let seed = EvalCorpus {
        tasks: vec![
            CorpusTask {
                id: "t1".into(),
                title: "Add export".into(),
                body: String::new(),
                owner: None,
                source: TaskSource::Prod,
                properties: None,
            },
            CorpusTask {
                id: "t2".into(),
                title: "Export CSV".into(),
                body: String::new(),
                owner: None,
                source: TaskSource::Prod,
                properties: None,
            },
        ],
        pairs: Vec::new(),
    };
    let seed_bytes = seed.to_json().expect("seed JSON").into_bytes();

    // Human mode
    let store = FakeStore::default();
    store
        .files
        .borrow_mut()
        .insert(PathBuf::from("prod.json"), seed_bytes.clone());
    let cli = Cli::try_parse_from([
        "expand_eval_corpus",
        "mine",
        "--prod",
        "prod.json",
        "--out",
        "mined.json",
    ])
    .expect("parse");
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let outcome = execute(cli, &models, &models, &store, &mut stdout, &mut stderr).await;
    assert_eq!(outcome, Outcome::Success);

    let out_text = String::from_utf8(stdout).expect("UTF-8 stdout");
    let err_text = String::from_utf8(stderr).expect("UTF-8 stderr");
    assert_eq!(
        out_text,
        "Wrote 1 verified pair(s) from 2 task(s) to mined.json\n"
    );
    assert!(!out_text.contains("[mine]"));
    assert!(err_text.contains("[mine] loaded 2 real tasks"));
    assert!(err_text.contains("[mine] kept 1 verified pairs"));

    // JSON mode
    let store = FakeStore::default();
    store
        .files
        .borrow_mut()
        .insert(PathBuf::from("prod.json"), seed_bytes);
    let cli = Cli::try_parse_from([
        "expand_eval_corpus",
        "mine",
        "--prod",
        "prod.json",
        "--out",
        "mined.json",
        "--json",
    ])
    .expect("parse");
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let outcome = execute(cli, &models, &models, &store, &mut stdout, &mut stderr).await;
    assert_eq!(outcome, Outcome::Success);

    assert!(stdout.ends_with(b"\n"));
    assert_eq!(stdout.split(|byte| *byte == b'\n').count(), 2);
    let parsed: serde_json::Value = serde_json::from_slice(&stdout).expect("single JSON doc");
    assert_eq!(parsed["mode"], "mine");
    assert_eq!(parsed["out"], "mined.json");
    assert_eq!(parsed["loaded_tasks"], 2);
    assert_eq!(parsed["pairs"], 1);

    let err_text = String::from_utf8(stderr).expect("UTF-8 stderr");
    assert!(err_text.contains("[mine] loaded 2 real tasks"));
}

#[tokio::test]
async fn operational_failure_writes_error_only_to_stderr_and_returns_failed() {
    let models = FakeModels { fail: true };
    let store = FakeStore::default();
    let cli = Cli::try_parse_from([
        "expand_eval_corpus",
        "generate",
        "--out",
        "synth.json",
        "--json",
    ])
    .expect("parse");
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();

    let outcome = execute(cli, &models, &models, &store, &mut stdout, &mut stderr).await;
    assert_eq!(outcome, Outcome::Failed);
    assert!(stdout.is_empty());
    let err_text = String::from_utf8(stderr).expect("UTF-8 stderr");
    assert!(err_text.contains("Corpus expansion failed: oracle unavailable"));
}
