//! The release script, and the bundle script it shares with the Agent runtime
//! rollout, against stand-ins: `git` names the checked-out commit, `nix`
//! evaluates the derivation `STUB_DRV`, builds a tiny runtime whose contents
//! come from `STUB_RUNTIME` and runs `nix shell`'s command directly, `zstd`
//! adds a two-byte header (`STUB_ZSTD` picks its second byte, as another zstd
//! would compress the same archive to other bytes), and `aws` keeps the
//! bucket in a directory, answering 403 for a missing key (the deploy key
//! can't list the bucket) and 412 to a conditional create of a key that
//! exists. `STUB_RACE_FILE` makes the first create of a release key find
//! that record there, as if another run had just written it.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const FIRST_SHA: &str = "4f5c7d69c7fc685164701f4ec0a0b9b1768430a6";
const LATER_SHA: &str = "9a1b2c3d4e5f60718293a4b5c6d7e8f901234567";
const OTHER_SHA: &str = "0000000000000000000000000000000000000001";
const FIRST_DRV: &str = "/nix/store/aaaaaaaa-macro-agent-runtime-0.0.0.drv";
const LATER_DRV: &str = "/nix/store/bbbbbbbb-macro-agent-runtime-0.0.0.drv";
const PACKAGE_VERSION: &str = "0.2.0";

fn release(version: &str) -> String {
    format!("agent-runtime-bundles/releases/{version}.json")
}

fn derivation(drv: &str) -> String {
    let name = drv
        .strip_prefix("/nix/store/")
        .and_then(|name| name.strip_suffix(".drv"))
        .expect("derivation path");
    format!("agent-runtime-bundles/derivations/{name}.json")
}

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
    temp: tempfile::TempDir,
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
    let fixture = Fixture {
        aws_log: temp.path().join("aws.log"),
        nix_log: temp.path().join("nix.log"),
        temp,
        root,
        bin,
        bucket,
    };
    set_package_version(&fixture, version);
    stub(
        &fixture.bin,
        "git",
        r#"[ "$*" = 'rev-parse HEAD' ] || exit 2; echo "$STUB_HEAD""#,
    );
    stub(
        &fixture.bin,
        "nix",
        r#"case "$1" in
  eval) [ "$*" = 'eval --raw .#macro-agent-runtime.drvPath' ] || exit 2
        echo eval >> "$STUB_NIX_LOG"; printf '%s' "$STUB_DRV" ;;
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
        &fixture.bin,
        "zstd",
        r#"case "$*" in
  "-q -T1 -10 "*) { printf 'Z%s' "${STUB_ZSTD:-1}"; cat "$4"; } > "$6" ;;
  "-q -d "*) tail -c +3 "$3" > "$5" ;;
  *) exit 2 ;;
esac"#,
    );
    stub(
        &fixture.bin,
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
    [ -f "$target" ] || { echo 'An error occurred (AccessDenied) when calling the GetObject operation: Forbidden' >&2; exit 254; }
    cp "$target" "$out" ;;
  put-object)
    [ "$condition" = '*' ] || exit 2
    [ -z "${STUB_PUT_FORBIDDEN:-}" ] || { echo 'An error occurred (AccessDenied) when calling the PutObject operation: Access Denied' >&2; exit 254; }
    if [ -n "${STUB_RACE_FILE:-}" ] && [ ! -e "$STUB_RACE_FILE.used" ] && [[ $key == agent-runtime-bundles/releases/* ]]; then
      touch "$STUB_RACE_FILE.used"; mkdir -p "$(dirname "$target")"; cp "$STUB_RACE_FILE" "$target"
    fi
    [ ! -f "$target" ] || { printf '\nAn error occurred (PreconditionFailed) when calling the PutObject operation (412): At least one of the pre-conditions you specified did not hold\n' >&2; exit 254; }
    mkdir -p "$(dirname "$target")"; cp "$body" "$target" ;;
  *) exit 3 ;;
esac"#,
    );
    fixture
}

fn set_package_version(fixture: &Fixture, version: &str) {
    std::fs::write(
        fixture.root.join("packages/teammate/package.json"),
        format!(r#"{{"name":"@macro-inc/teammate","version":"{version}","muppetApi":5}}"#),
    )
    .expect("teammate package");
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
    let _ = std::fs::remove_dir_all(fixture.root.join("artifact"));
    let combined = fixture.temp.path().join("step.sh");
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
        .env("STUB_DRV", FIRST_DRV)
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

/// A run that must succeed; returns what it printed.
fn released(fixture: &Fixture, head: &str, extra: &[(&str, &str)]) -> String {
    let output = release_run(fixture, head, extra);
    let printed = stdout(&output);
    assert!(output.status.success(), "{printed}");
    printed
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

fn releases(fixture: &Fixture) -> Vec<String> {
    let mut names: Vec<String> =
        std::fs::read_dir(fixture.bucket.join("agent-runtime-bundles/releases"))
            .map(|entries| {
                entries
                    .map(|entry| {
                        entry
                            .expect("entry")
                            .file_name()
                            .into_string()
                            .expect("name")
                    })
                    .collect()
            })
            .unwrap_or_default();
    names.sort();
    names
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

fn nix_calls(fixture: &Fixture, call: &str) -> usize {
    std::fs::read_to_string(&fixture.nix_log)
        .expect("nix log")
        .lines()
        .filter(|line| *line == call)
        .count()
}

#[test]
fn the_first_release_of_a_minor_takes_the_package_version() {
    let fixture = fixture(PACKAGE_VERSION);
    let printed = released(&fixture, FIRST_SHA, &[]);
    assert!(
        printed.contains("Released teammate runtime 0.2.0"),
        "{printed}"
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
        json(&fixture, &release("0.2.0")),
        serde_json::json!({
            "version": "0.2.0",
            "sourceSha": FIRST_SHA,
            "digest": digest,
            "muppetApi": 5,
            "major": 0,
            "drvPath": FIRST_DRV,
            "packages": {
                "teammate": "0.2.0",
                "muppet": "0.0.0",
                "sdk": "1.2.3",
                "observability": "0.1.0",
            },
        })
    );
    assert_eq!(
        json(&fixture, &derivation(FIRST_DRV)),
        serde_json::json!({"drvPath": FIRST_DRV, "version": "0.2.0"})
    );
    // The release is created only if absent, after the bundle and before
    // the derivation index.
    let log = std::fs::read_to_string(&fixture.aws_log).expect("aws log");
    let puts: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("put-object"))
        .collect();
    assert_eq!(puts.len(), 4, "{log}");
    assert!(
        puts.iter().all(|line| line.contains("--if-none-match *")),
        "{log}"
    );
    assert!(puts[2].contains(&release("0.2.0")), "{log}");
    assert!(
        puts[3].contains("agent-runtime-bundles/derivations/"),
        "{log}"
    );
}

#[test]
fn a_released_derivation_needs_no_build() {
    let fixture = fixture(PACKAGE_VERSION);
    released(&fixture, FIRST_SHA, &[]);

    let printed = released(&fixture, LATER_SHA, &[]);
    assert!(
        printed.contains("already released as 0.2.0 (same derivation)"),
        "{printed}"
    );
    assert_eq!(nix_calls(&fixture, "build"), 0);
    assert_eq!(releases(&fixture), ["0.2.0.json"]);
    assert!(
        object(
            &fixture,
            &format!("agent-runtime-bundles/{LATER_SHA}/runtime.tar.zst")
        )
        .is_none()
    );
}

#[test]
fn a_new_derivation_with_the_same_archive_reuses_its_release() {
    let fixture = fixture(PACKAGE_VERSION);
    released(&fixture, FIRST_SHA, &[]);

    let printed = released(&fixture, LATER_SHA, &[("STUB_DRV", LATER_DRV)]);
    assert!(
        printed.contains("already released as 0.2.0 (same archive digest)"),
        "{printed}"
    );
    assert_eq!(releases(&fixture), ["0.2.0.json"]);
    // The new derivation now points at that release, so the next run skips
    // the build.
    assert_eq!(json(&fixture, &derivation(LATER_DRV))["version"], "0.2.0");
    let printed = released(&fixture, OTHER_SHA, &[("STUB_DRV", LATER_DRV)]);
    assert!(printed.contains("(same derivation)"), "{printed}");
}

#[test]
fn the_same_archive_compressed_differently_reuses_its_release() {
    let fixture = fixture(PACKAGE_VERSION);
    released(&fixture, FIRST_SHA, &[]);

    let printed = released(
        &fixture,
        LATER_SHA,
        &[("STUB_DRV", LATER_DRV), ("STUB_ZSTD", "2")],
    );
    assert!(
        printed.contains("already released as 0.2.0 (same archive)"),
        "{printed}"
    );
    assert_eq!(releases(&fixture), ["0.2.0.json"]);
}

#[test]
fn a_changed_runtime_takes_the_next_patch() {
    let fixture = fixture(PACKAGE_VERSION);
    released(&fixture, FIRST_SHA, &[]);

    let printed = released(
        &fixture,
        LATER_SHA,
        &[("STUB_DRV", LATER_DRV), ("STUB_RUNTIME", "runtime-2")],
    );
    assert!(
        printed.contains("Released teammate runtime 0.2.1"),
        "{printed}"
    );
    let next = json(&fixture, &release("0.2.1"));
    assert_eq!(next["sourceSha"], LATER_SHA);
    assert_eq!(next["drvPath"], LATER_DRV);
    assert_eq!(next["packages"]["teammate"], PACKAGE_VERSION);

    let printed = released(
        &fixture,
        OTHER_SHA,
        &[
            (
                "STUB_DRV",
                "/nix/store/cccccccc-macro-agent-runtime-0.0.0.drv",
            ),
            ("STUB_RUNTIME", "runtime-3"),
        ],
    );
    assert!(
        printed.contains("Released teammate runtime 0.2.2"),
        "{printed}"
    );
    assert_eq!(
        releases(&fixture),
        ["0.2.0.json", "0.2.1.json", "0.2.2.json"]
    );
}

#[test]
fn a_new_minor_starts_at_the_package_version() {
    let fixture = fixture(PACKAGE_VERSION);
    released(&fixture, FIRST_SHA, &[]);
    set_package_version(&fixture, "0.3.0");

    let printed = released(
        &fixture,
        LATER_SHA,
        &[("STUB_DRV", LATER_DRV), ("STUB_RUNTIME", "runtime-2")],
    );
    assert!(
        printed.contains("Released teammate runtime 0.3.0"),
        "{printed}"
    );
    assert_eq!(releases(&fixture), ["0.2.0.json", "0.3.0.json"]);
}

#[test]
fn a_patch_another_run_took_moves_this_release_to_the_next() {
    let fixture = fixture(PACKAGE_VERSION);
    released(&fixture, FIRST_SHA, &[]);
    // Another run's 0.2.1, with another runtime.
    let race = fixture.temp.path().join("race.json");
    let mut theirs = json(&fixture, &release("0.2.0"));
    theirs["version"] = "0.2.1".into();
    theirs["sourceSha"] = OTHER_SHA.into();
    theirs["digest"] = "f".repeat(64).into();
    std::fs::write(&race, theirs.to_string()).expect("race record");

    let printed = released(
        &fixture,
        LATER_SHA,
        &[
            ("STUB_DRV", LATER_DRV),
            ("STUB_RUNTIME", "runtime-2"),
            ("STUB_RACE_FILE", race.to_str().expect("path")),
        ],
    );
    assert!(printed.contains("Patch 0.2.1 was taken"), "{printed}");
    assert!(
        printed.contains("Released teammate runtime 0.2.2"),
        "{printed}"
    );
    assert_eq!(json(&fixture, &release("0.2.1"))["sourceSha"], OTHER_SHA);
    assert_eq!(json(&fixture, &release("0.2.2"))["sourceSha"], LATER_SHA);
}

#[test]
fn a_patch_another_run_took_with_the_same_archive_is_this_release() {
    // This run's release record, learned from a run in another bucket.
    let reference = fixture(PACKAGE_VERSION);
    released(&reference, LATER_SHA, &[("STUB_DRV", LATER_DRV)]);
    let mut theirs = json(&reference, &release("0.2.0"));
    theirs["sourceSha"] = OTHER_SHA.into();

    let fixture = fixture(PACKAGE_VERSION);
    let race = fixture.temp.path().join("race.json");
    std::fs::write(&race, theirs.to_string()).expect("race record");
    let printed = released(
        &fixture,
        LATER_SHA,
        &[
            ("STUB_DRV", LATER_DRV),
            ("STUB_RACE_FILE", race.to_str().expect("path")),
        ],
    );
    assert!(
        printed.contains("already released as 0.2.0 (another run released the same archive)"),
        "{printed}"
    );
    assert_eq!(releases(&fixture), ["0.2.0.json"]);
    assert_eq!(json(&fixture, &derivation(LATER_DRV))["version"], "0.2.0");
}

#[test]
fn an_invalid_release_record_fails() {
    let fixture = fixture(PACKAGE_VERSION);
    released(&fixture, FIRST_SHA, &[]);
    let path = fixture.bucket.join(release("0.2.0"));
    let valid = json(&fixture, &release("0.2.0"));
    for (field, value) in [
        ("version", serde_json::json!("0.2.1")),
        ("major", serde_json::json!(1)),
        ("sourceSha", serde_json::json!("1234")),
        ("digest", serde_json::json!("abcd")),
        ("drvPath", serde_json::json!("/tmp/x.drv")),
        ("muppetApi", serde_json::json!(-1)),
        ("packages", serde_json::json!(null)),
    ] {
        let mut invalid = valid.clone();
        invalid[field] = value;
        std::fs::write(&path, serde_json::to_vec(&invalid).expect("json")).expect("write");

        let output = release_run(&fixture, LATER_SHA, &[("STUB_DRV", LATER_DRV)]);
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
    let fixture = fixture(PACKAGE_VERSION);
    let output = release_run(&fixture, FIRST_SHA, &[("STUB_PUT_FORBIDDEN", "1")]);
    assert!(!output.status.success(), "{}", stdout(&output));
    assert!(releases(&fixture).is_empty());
}

#[test]
fn releases_only_from_main() {
    let fixture = fixture(PACKAGE_VERSION);
    let output = release_run(&fixture, FIRST_SHA, &[("GITHUB_REF", "refs/heads/feature")]);
    assert!(!output.status.success(), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("published only from main"),
        "{}",
        stdout(&output)
    );
    assert_eq!(nix_calls(&fixture, "build"), 0);
}

#[test]
fn refuses_a_package_version_that_is_not_plain_major_minor_patch() {
    for version in ["0.3", "v0.3.0", "0.3.0+build.1", "01.2.3", "1.0.0-rc.1"] {
        let fixture = fixture(version);
        let output = release_run(&fixture, FIRST_SHA, &[]);
        assert!(!output.status.success(), "{version}: {}", stdout(&output));
        assert!(
            stdout(&output).contains("must be major.minor.patch"),
            "{version}: {}",
            stdout(&output)
        );
    }
}

#[test]
fn the_rollout_publishes_the_same_bundle_under_its_commit() {
    let fixture = fixture(PACKAGE_VERSION);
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
    assert_eq!(manifest["teammateVersion"], PACKAGE_VERSION);
    assert!(releases(&fixture).is_empty());

    // The release from the same commit reuses that bundle's bytes.
    released(&fixture, FIRST_SHA, &[]);
    assert_eq!(
        json(&fixture, &release("0.2.0"))["digest"],
        manifest["digest"]
    );
}
