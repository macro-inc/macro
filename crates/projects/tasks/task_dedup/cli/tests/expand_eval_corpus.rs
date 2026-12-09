use std::path::PathBuf;
use std::process::Command;

use uuid::Uuid;

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("expand-eval-corpus-bin-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_expand_eval_corpus"))
}

#[test]
fn help_and_version_exit_zero_on_stdout() {
    let help = bin().arg("--help").output().expect("run --help");
    assert_eq!(help.status.code(), Some(0));
    let stdout = String::from_utf8(help.stdout).expect("UTF-8 stdout");
    assert!(stdout.contains("generate"));
    assert!(stdout.contains("mine"));
    assert!(stdout.contains("--json"));
    assert!(stdout.contains("--concurrency"));
    assert!(!stdout.contains("--env"));
    assert!(help.stderr.is_empty());

    let version = bin().arg("--version").output().expect("run --version");
    assert_eq!(version.status.code(), Some(0));
    assert!(!version.stdout.is_empty());
    assert!(version.stderr.is_empty());
}

#[test]
fn invalid_arguments_exit_two_with_empty_stdout() {
    for args in [
        &[][..],
        &["generate"],
        &["generate", "--per-scenario", "0", "--out", "out.json"],
        &["generate", "--concurrency", "0", "--out", "out.json"],
        &["generate", "--out", ""],
        &["mine", "--out", "out.json"],
        &["--env", "prod", "generate", "--out", "out.json"],
    ] {
        let output = bin().args(args).output().expect("run invalid args");
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(!output.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn missing_prod_fixture_exits_one_on_stderr_without_stdout_or_model_calls() {
    let dir = TempDir::new();
    let missing = dir.0.join("does-not-exist.json");
    let out = dir.0.join("mined.json");

    for extra in [&[][..], &["--json"][..]] {
        let output = bin()
            .args(["mine", "--prod"])
            .arg(&missing)
            .arg("--out")
            .arg(&out)
            .args(extra)
            .output()
            .expect("run missing prod fixture");
        assert_eq!(output.status.code(), Some(1), "{extra:?}");
        assert!(output.stdout.is_empty(), "{extra:?}");
        let stderr = String::from_utf8(output.stderr).expect("UTF-8 stderr");
        assert!(stderr.contains("Corpus expansion failed:"), "{stderr}");
        assert!(!out.exists());
    }
}

#[test]
fn empty_mine_subprocess_separates_stdout_and_stderr_in_human_and_json_modes() {
    let dir = TempDir::new();
    let empty = dir.0.join("empty.json");
    std::fs::write(&empty, br#"{"tasks":[],"pairs":[]}"#).expect("write empty fixture");

    // Human mode
    let human_out = dir.0.join("human.json");
    let human = bin()
        .args(["mine", "--prod"])
        .arg(&empty)
        .arg("--out")
        .arg(&human_out)
        .output()
        .expect("run empty mine human");
    assert_eq!(human.status.code(), Some(0));
    let stdout = String::from_utf8(human.stdout).expect("UTF-8 stdout");
    let stderr = String::from_utf8(human.stderr).expect("UTF-8 stderr");
    assert!(stdout.starts_with("Wrote 0 verified pair(s) from 0 task(s) to "));
    assert!(!stdout.contains("[mine]"));
    assert!(stderr.contains("[mine] loaded 0 real tasks"));
    assert!(stderr.contains("[mine] kept 0 verified pairs"));
    assert!(human_out.exists());

    // JSON mode
    let json_out = dir.0.join("json.json");
    let json = bin()
        .args(["mine", "--prod"])
        .arg(&empty)
        .arg("--out")
        .arg(&json_out)
        .arg("--json")
        .output()
        .expect("run empty mine json");
    assert_eq!(json.status.code(), Some(0));
    assert!(json.stdout.ends_with(b"\n"));
    assert_eq!(json.stdout.split(|byte| *byte == b'\n').count(), 2);
    let parsed: serde_json::Value =
        serde_json::from_slice(&json.stdout).expect("single JSON line on stdout");
    assert_eq!(parsed["mode"], "mine");
    assert_eq!(parsed["loaded_tasks"], 0);
    assert_eq!(parsed["pairs"], 0);
    let stderr = String::from_utf8(json.stderr).expect("UTF-8 stderr");
    assert!(stderr.contains("[mine] loaded 0 real tasks"));
    assert!(!stderr.contains("\"mode\""));
    assert!(json_out.exists());
}
