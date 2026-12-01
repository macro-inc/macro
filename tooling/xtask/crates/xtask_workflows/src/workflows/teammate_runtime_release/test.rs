//! The release script, and the bundle script it shares with the Agent runtime
//! rollout, against stand-ins: `git` names the checked-out commit, `nix`
//! builds a tiny runtime whose contents come from `STUB_RUNTIME` and runs
//! `nix shell`'s command directly, `zstd` adds a two-byte header
//! (`STUB_ZSTD` picks its second byte, as another zstd would compress the
//! same archive to other bytes), and `aws` keeps the bucket in a directory,
//! answering 403 for a missing key (the deploy key can't list the bucket) and
//! 412 to a conditional create of a key that exists.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const FIRST_SHA: &str = "4f5c7d69c7fc685164701f4ec0a0b9b1768430a6";
const LATER_SHA: &str = "9a1b2c3d4e5f60718293a4b5c6d7e8f901234567";
const VERSION: &str = "0.3.0";
const RELEASE: &str = "agent-runtime-bundles/releases/0.3.0.json";

fn stub(bin: &Path, name: &str, script: &str) {
    let path = bin.join(name);
    std::fs::write(
        &path,
        format!("#!/usr/bin/env bash\nset -euo pipefail\n{script}\n"),
    )
    .expect("write stub");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("executable");
}

struct Fixture {
    _temp: tempfile::TempDir,
    root: PathBuf,
    bin: PathBuf,
    bucket: PathBuf,
    aws_log: PathBuf,
    nix_log: PathBuf,
}

/// A checkout of `packages/teammate` at `version`, and an empty bucket.
fn fixture(version: &str) -> Fixture {
    let temp = tempfile::tempdir().expect("fixture directory");
    let root = temp.path().join("checkout");
    let bin = temp.path().join("bin");
    let bucket = temp.path().join("bucket");
    for directory in [&root, &bin, &bucket] {
        std::fs::create_dir_all(directory).expect("fixture directory");
    }
    std::fs::create_dir_all(root.join("packages/teammate")).expect("teammate directory");
    std::fs::write(
        root.join("packages/teammate/package.json"),
        format!(r#"{{"name":"@macro-inc/teammate","version":"{version}","muppetApi":5}}"#),
    )
    .expect("teammate package");
    stub(
        &bin,
        "git",
        r#"[ "$*" = 'rev-parse HEAD' ] || exit 2; echo "$STUB_HEAD""#,
    );
    stub(
        &bin,
        "nix",
        r#"case "$1" in
  build)
    while [ "$1" != --out-link ]; do shift; done
    out=$2; echo build >> "$STUB_NIX_LOG"
    teammate=$(jq -r .version packages/teammate/package.json)
    modules="$out/node_modules/@macro-inc"
    mkdir -p "$modules/teammate" "$modules/muppet" "$modules/sdk" "$modules/observability"
    printf '%s' "$STUB_RUNTIME" > "$out/node_modules/runtime.js"
    echo lock > "$out/bun.lock"; echo '{}' > "$out/template.json"
    printf '{"version":"%s","muppetApi":5}' "$teammate" > "$modules/teammate/package.json"
    echo '{"version":"0.0.0","apiLevel":5}' > "$modules/muppet/package.json"
    echo '{"version":"1.2.3"}' > "$modules/sdk/package.json"
    echo '{"version":"0.1.0"}' > "$modules/observability/package.json" ;;
  shell) while [ "$1" != -c ]; do shift; done; shift
         export PATH="$STUB_BIN:$PATH"; exec "$@" ;;
  *) exit 2 ;;
esac"#,
    );
    stub(
        &bin,
        "zstd",
        r#"case "$*" in
  "-q -T1 -10 "*) { printf 'Z%s' "${STUB_ZSTD:-1}"; cat "$4"; } > "$6" ;;
  "-q -d "*) tail -c +3 "$3" > "$5" ;;
  *) exit 2 ;;
esac"#,
    );
    stub(
        &bin,
        "aws",
        r#"printf '%s\n' "$*" >> "$STUB_AWS_LOG"
[ "$1" = s3api ] || exit 3
operation=$2; shift 2
key='' body='' condition='' out=''
while [ "$#" -gt 0 ]; do
  case "$1" in
    --bucket) shift 2 ;;
    --key) key=$2; shift 2 ;;
    --body) body=$2; shift 2 ;;
    --if-none-match) condition=$2; shift 2 ;;
    *) out=$1; shift ;;
  esac
done
target="$STUB_BUCKET/$key"
case "$operation" in
  get-object)
    reads=$(grep -c '^s3api get-object ' "$STUB_AWS_LOG")
    if [ ! -f "$target" ] || { [ "${STUB_INITIAL_GET_MISSING:-}" = 1 ] && [ "$reads" -eq 1 ]; }; then
      echo 'An error occurred (AccessDenied) when calling the GetObject operation: Forbidden' >&2; exit 254
    fi
    cp "$target" "$out" ;;
  put-object)
    [ "$condition" = '*' ] || exit 2
    [ -z "${STUB_PUT_FORBIDDEN:-}" ] || { echo 'An error occurred (AccessDenied) when calling the PutObject operation: Access Denied' >&2; exit 254; }
    [ ! -f "$target" ] || { printf '\nAn error occurred (PreconditionFailed) when calling the PutObject operation (412): At least one of the pre-conditions you specified did not hold\n' >&2; exit 254; }
    mkdir -p "$(dirname "$target")"; cp "$body" "$target" ;;
  *) exit 3 ;;
esac"#,
    );
    Fixture {
        aws_log: temp.path().join("aws.log"),
        nix_log: temp.path().join("nix.log"),
        _temp: temp,
        root,
        bin,
        bucket,
    }
}

fn script_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/workflows/scripts")
        .join(name)
}

/// Run the bundle script followed by `script`, as the workflow step does.
fn run_script(
    fixture: &Fixture,
    script: &str,
    head: &str,
    extra: &[(&str, &str)],
) -> std::process::Output {
    std::fs::write(&fixture.aws_log, "").expect("clear aws log");
    std::fs::write(&fixture.nix_log, "").expect("clear nix log");
    let combined = fixture.bin.parent().expect("temp").join("step.sh");
    std::fs::write(
        &combined,
        [
            std::fs::read_to_string(script_path("agent_runtime_bundle.sh")).expect("bundle script"),
            std::fs::read_to_string(script_path(script)).expect("script"),
        ]
        .concat(),
    )
    .expect("write step script");
    let mut command = std::process::Command::new("bash");
    command
        .args([
            "-c",
            "export PATH=\"$STUB_BIN:$PATH\"\nexec bash \"$STUB_SCRIPT\"",
        ])
        .current_dir(&fixture.root)
        .env_remove("BASH_ENV")
        .env("STUB_BIN", &fixture.bin)
        .env("STUB_SCRIPT", &combined)
        .env("STUB_BUCKET", &fixture.bucket)
        .env("STUB_AWS_LOG", &fixture.aws_log)
        .env("STUB_NIX_LOG", &fixture.nix_log)
        .env("STUB_HEAD", head)
        .env("STUB_RUNTIME", "runtime-1")
        .env("GITHUB_REF", "refs/heads/main")
        .env("GITHUB_SHA", head)
        .env("ARTIFACT_DIR", fixture.root.join("artifact"))
        .env("NIX_CACHE_URL", "s3://macro-nix-cache?region=us-east-1");
    for (name, value) in extra {
        command.env(name, value);
    }
    command.output().expect("run the step script")
}

fn release_run(fixture: &Fixture, head: &str, extra: &[(&str, &str)]) -> std::process::Output {
    run_script(fixture, "teammate_runtime_release.sh", head, extra)
}

fn stdout(output: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn object(fixture: &Fixture, key: &str) -> Option<Vec<u8>> {
    std::fs::read(fixture.bucket.join(key)).ok()
}

fn json(fixture: &Fixture, key: &str) -> serde_json::Value {
    serde_json::from_slice(&object(fixture, key).expect("published object")).expect("json")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let output = std::process::Command::new("sha256sum")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child.stdin.take().expect("stdin").write_all(bytes)?;
            child.wait_with_output()
        })
        .expect("sha256sum");
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .expect("digest")
        .to_owned()
}

fn builds(fixture: &Fixture) -> usize {
    std::fs::read_to_string(&fixture.nix_log)
        .expect("nix log")
        .lines()
        .count()
}

#[test]
fn a_new_version_publishes_its_bundle_then_its_release() {
    let fixture = fixture(VERSION);
    let output = release_run(&fixture, FIRST_SHA, &[]);
    assert!(output.status.success(), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("Released teammate runtime 0.3.0"),
        "{}",
        stdout(&output)
    );

    let bundle = object(
        &fixture,
        &format!("agent-runtime-bundles/{FIRST_SHA}/runtime.tar.zst"),
    )
    .expect("bundle");
    let digest = sha256_hex(&bundle);
    let manifest = json(
        &fixture,
        &format!("agent-runtime-bundles/{FIRST_SHA}/manifest.json"),
    );
    assert_eq!(manifest["version"], FIRST_SHA);
    assert_eq!(manifest["digest"], digest.as_str());
    assert_eq!(
        json(&fixture, RELEASE),
        serde_json::json!({
            "version": VERSION,
            "sourceSha": FIRST_SHA,
            "digest": digest,
            "muppetApi": 5,
            "major": 0,
            "packages": {
                "teammate": VERSION,
                "muppet": "0.0.0",
                "sdk": "1.2.3",
                "observability": "0.1.0",
            },
        })
    );
    // The release is created last, and only if absent.
    let log = std::fs::read_to_string(&fixture.aws_log).expect("aws log");
    let last = log.lines().last().expect("calls");
    assert!(
        last.contains("put-object") && last.contains(RELEASE) && last.contains("--if-none-match *"),
        "{log}"
    );
}

#[test]
fn a_retry_of_the_releasing_commit_builds_nothing() {
    let fixture = fixture(VERSION);
    assert!(release_run(&fixture, FIRST_SHA, &[]).status.success());
    let before = object(&fixture, RELEASE);

    let output = release_run(&fixture, FIRST_SHA, &[]);
    assert!(output.status.success(), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("already released from this commit"),
        "{}",
        stdout(&output)
    );
    assert_eq!(builds(&fixture), 0);
    assert_eq!(object(&fixture, RELEASE), before);
}

#[test]
fn a_later_commit_with_the_same_runtime_keeps_the_first_release() {
    let fixture = fixture(VERSION);
    assert!(release_run(&fixture, FIRST_SHA, &[]).status.success());
    let before = object(&fixture, RELEASE);

    let output = release_run(&fixture, LATER_SHA, &[]);
    assert!(output.status.success(), "{}", stdout(&output));
    assert!(
        stdout(&output).contains(&format!(
            "already released from {FIRST_SHA} with this runtime"
        )),
        "{}",
        stdout(&output)
    );
    assert_eq!(object(&fixture, RELEASE), before);
    assert!(
        object(
            &fixture,
            &format!("agent-runtime-bundles/{LATER_SHA}/runtime.tar.zst")
        )
        .is_none()
    );
}

#[test]
fn the_same_runtime_compressed_differently_is_still_the_same_runtime() {
    let fixture = fixture(VERSION);
    assert!(release_run(&fixture, FIRST_SHA, &[]).status.success());

    let output = release_run(&fixture, LATER_SHA, &[("STUB_ZSTD", "2")]);
    assert!(output.status.success(), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("with this runtime"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn a_changed_runtime_under_a_released_version_fails_and_says_to_bump_it() {
    let fixture = fixture(VERSION);
    assert!(release_run(&fixture, FIRST_SHA, &[]).status.success());
    let before = object(&fixture, RELEASE);

    let output = release_run(&fixture, LATER_SHA, &[("STUB_RUNTIME", "runtime-2")]);
    assert!(!output.status.success(), "{}", stdout(&output));
    assert!(
        stdout(&output).contains(&format!(
            "teammate runtime 0.3.0 is already released from {FIRST_SHA}, and {LATER_SHA} builds a different runtime"
        )),
        "{}",
        stdout(&output)
    );
    assert!(
        stdout(&output).contains("Bump \"version\" in packages/teammate/package.json"),
        "{}",
        stdout(&output)
    );
    assert_eq!(object(&fixture, RELEASE), before);
}

#[test]
fn losing_the_race_to_a_run_with_the_same_runtime_succeeds() {
    let fixture = fixture(VERSION);
    assert!(release_run(&fixture, FIRST_SHA, &[]).status.success());
    let before = object(&fixture, RELEASE);

    // The first read misses the release, as if the other run had not
    // created it yet; the conditional create then finds it.
    let output = release_run(&fixture, LATER_SHA, &[("STUB_INITIAL_GET_MISSING", "1")]);
    assert!(output.status.success(), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("with this runtime"),
        "{}",
        stdout(&output)
    );
    assert_eq!(object(&fixture, RELEASE), before);
}

#[test]
fn losing_the_race_to_a_run_with_another_runtime_fails() {
    let fixture = fixture(VERSION);
    assert!(release_run(&fixture, FIRST_SHA, &[]).status.success());

    let output = release_run(
        &fixture,
        LATER_SHA,
        &[
            ("STUB_INITIAL_GET_MISSING", "1"),
            ("STUB_RUNTIME", "runtime-2"),
        ],
    );
    assert!(!output.status.success(), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("builds a different runtime"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn an_invalid_release_record_fails() {
    let fixture = fixture(VERSION);
    assert!(release_run(&fixture, FIRST_SHA, &[]).status.success());
    let path = fixture.bucket.join(RELEASE);
    let valid = json(&fixture, RELEASE);
    for (field, value) in [
        ("version", serde_json::json!("0.3.1")),
        ("major", serde_json::json!(1)),
        ("sourceSha", serde_json::json!("1234")),
        ("digest", serde_json::json!("abcd")),
        ("muppetApi", serde_json::json!(-1)),
        ("packages", serde_json::json!(null)),
    ] {
        let mut invalid = valid.clone();
        invalid[field] = value;
        std::fs::write(&path, serde_json::to_vec(&invalid).expect("json")).expect("write");

        let output = release_run(&fixture, LATER_SHA, &[]);
        assert!(!output.status.success(), "{field}: {}", stdout(&output));
        assert!(
            stdout(&output).contains("is not a valid release record"),
            "{field}: {}",
            stdout(&output)
        );
    }
}

#[test]
fn a_refused_publish_creates_no_release() {
    let fixture = fixture(VERSION);
    let output = release_run(&fixture, FIRST_SHA, &[("STUB_PUT_FORBIDDEN", "1")]);
    assert!(!output.status.success(), "{}", stdout(&output));
    assert!(object(&fixture, RELEASE).is_none());
}

#[test]
fn releases_only_from_main() {
    let fixture = fixture(VERSION);
    let output = release_run(&fixture, FIRST_SHA, &[("GITHUB_REF", "refs/heads/feature")]);
    assert!(!output.status.success(), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("published only from main"),
        "{}",
        stdout(&output)
    );
    assert_eq!(builds(&fixture), 0);
}

#[test]
fn rejects_a_version_that_is_not_semver() {
    for version in ["0.3", "v0.3.0", "0.3.0+build.1", "01.2.3"] {
        let fixture = fixture(version);
        let output = release_run(&fixture, FIRST_SHA, &[]);
        assert!(!output.status.success(), "{version}: {}", stdout(&output));
        assert!(
            stdout(&output).contains("is not a SemVer version without build metadata"),
            "{version}: {}",
            stdout(&output)
        );
    }
}

#[test]
fn a_prerelease_version_is_released_under_its_full_name() {
    let fixture = fixture("1.0.0-rc.1");
    let output = release_run(&fixture, FIRST_SHA, &[]);
    assert!(output.status.success(), "{}", stdout(&output));
    let release = json(&fixture, "agent-runtime-bundles/releases/1.0.0-rc.1.json");
    assert_eq!(release["major"], 1);
}

#[test]
fn the_rollout_publishes_the_same_bundle_under_its_commit() {
    let fixture = fixture(VERSION);
    let output = run_script(
        &fixture,
        "agent_runtime_rollout_build.sh",
        FIRST_SHA,
        &[("ENVIRONMENT", "dev"), ("SOURCE_SHA", FIRST_SHA)],
    );
    assert!(output.status.success(), "{}", stdout(&output));
    let manifest = json(
        &fixture,
        &format!("agent-runtime-bundles/{FIRST_SHA}/manifest.json"),
    );
    assert_eq!(manifest["teammateVersion"], VERSION);
    assert!(object(&fixture, RELEASE).is_none());

    // The release from the same commit reuses that bundle's bytes.
    let output = release_run(&fixture, FIRST_SHA, &[]);
    assert!(output.status.success(), "{}", stdout(&output));
    assert_eq!(json(&fixture, RELEASE)["digest"], manifest["digest"]);
}
