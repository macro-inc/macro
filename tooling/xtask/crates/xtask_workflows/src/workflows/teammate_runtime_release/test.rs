//! The release script, and the bundle script it shares with the Agent runtime
//! rollout, against stand-ins: `git` names the checked-out commit, `nix`
//! evaluates the derivation `STUB_DRV`, builds a tiny runtime whose contents
//! come from `STUB_RUNTIME` and runs `nix shell`'s command directly, `zstd`
//! adds a two-byte header (`STUB_ZSTD` picks its second byte, as another zstd
//! would compress the same archive to other bytes), and `aws` keeps the
//! bucket in a directory, answering 403 for a missing key (the deploy key
//! can't list the bucket) and 412 to a conditional create of a key that
//! exists (`STUB_GET_DENIED` refuses reads under a key prefix). `STUB_RACE_FILE` makes the first create of a release key find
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

const CONTRACT: &str = "agent-runtime-bundles/contracts/0.json";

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
    std::fs::create_dir_all(root.join("packages/starter-agent")).expect("starter directory");
    let fixture = Fixture {
        aws_log: temp.path().join("aws.log"),
        nix_log: temp.path().join("nix.log"),
        temp,
        root,
        bin,
        bucket,
    };
    set_package_version(&fixture, version);
    set_template_dependencies(&fixture, r#"{"@macro-inc/teammate":"workspace:*"}"#);
    // GitHub's compare API over `STUB_HISTORY`, main's commits oldest
    // first (`main` is the last); without it every commit follows every
    // other.
    stub(
        &fixture.bin,
        "curl",
        r#"url=${@: -1}
[[ $url =~ ^https://api\.github\.example/repos/macro-inc/macro/compare/([0-9a-z]+)\.\.\.([0-9a-z]+)$ ]] || exit 2
base=${BASH_REMATCH[1]} head=${BASH_REMATCH[2]}
echo "$base...$head" >> "$STUB_COMPARE_LOG"
if [ -z "${STUB_HISTORY:-}" ]; then
  [ "$base" = "$head" ] && status=identical || status=ahead
else
  read -ra history <<< "$STUB_HISTORY"
  [ "$head" != main ] || head=${history[-1]}
  index() { local i; for i in "${!history[@]}"; do [ "${history[$i]}" != "$1" ] || { echo "$i"; return; }; done; echo -1; }
  b=$(index "$base") h=$(index "$head")
  if [ "$b" -lt 0 ] || [ "$h" -lt 0 ]; then status=diverged
  elif [ "$b" -eq "$h" ]; then status=identical
  elif [ "$b" -lt "$h" ]; then status=ahead
  else status=behind; fi
fi
printf '{"status":"%s"}' "$status""#,
    );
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
    echo lock > "$out/bun.lock"; echo '{}' > "$out/template.json"; mkdir -p "$out/transpiler-cache"
    printf '{"version":"%s","muppetApi":5}' "$teammate" > "$modules/teammate/package.json"
    if [ -n "${STUB_MUPPET_PACKAGE:-}" ]; then printf '%s' "$STUB_MUPPET_PACKAGE"
    else echo '{"version":"0.0.0","apiLevel":5}'; fi > "$modules/muppet/package.json"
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
  "-q -T0 -10 "*) { printf 'Z%s' "${STUB_ZSTD:-1}"; cat "$4"; } > "$6" ;;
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
    # STUB_GET_DENIED: a key prefix whose reads are refused, as for a key
    # that exists but the deploy key may not read.
    if [ -n "${STUB_GET_DENIED:-}" ] && [[ $key == "$STUB_GET_DENIED"* ]]; then
      echo 'An error occurred (AccessDenied) when calling the GetObject operation: Forbidden' >&2; exit 254
    fi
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
    set_teammate_package(fixture, version, "5");
}

/// packages/teammate/package.json with `version` and `muppetApi` (JSON).
fn set_teammate_package(fixture: &Fixture, version: &str, muppet_api: &str) {
    std::fs::write(
        fixture.root.join("packages/teammate/package.json"),
        format!(
            r#"{{"name":"@macro-inc/teammate","version":"{version}","muppetApi":{muppet_api}}}"#
        ),
    )
    .expect("teammate package");
}

/// The starter template's `dependencies` (JSON).
fn set_template_dependencies(fixture: &Fixture, dependencies: &str) {
    std::fs::write(
        fixture.root.join("packages/starter-agent/package.json"),
        format!(r#"{{"name":"starter-agent","dependencies":{dependencies}}}"#),
    )
    .expect("starter package");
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
            std::fs::read_to_string(script_path("agent_runtime_pack.sh")).expect("pack script"),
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
        .env("STUB_COMPARE_LOG", fixture.temp.path().join("compare.log"))
        .env("STUB_HEAD", head)
        .env("STUB_DRV", FIRST_DRV)
        .env("STUB_RUNTIME", "runtime-1")
        .env("GITHUB_REF", "refs/heads/main")
        .env("GITHUB_SHA", head)
        .env("GITHUB_REPOSITORY", "macro-inc/macro")
        .env("GITHUB_API_URL", "https://api.github.example")
        .env("GH_TOKEN", "test-token")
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

const SECOND_DRV: &str = "/nix/store/cccccccc-macro-agent-runtime-0.0.0.drv";

/// A run releasing runtime `runtime` (built from `drv`) from `head`.
fn release_runtime(fixture: &Fixture, head: &str, drv: &str, runtime: &str) -> String {
    released(
        fixture,
        head,
        &[("STUB_DRV", drv), ("STUB_RUNTIME", runtime)],
    )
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
    let record = json(&fixture, &release("0.2.0"));
    let contract = record["templateContract"]
        .as_str()
        .expect("contract")
        .to_owned();
    assert_eq!(contract.len(), 64);
    assert_eq!(
        record,
        serde_json::json!({
            "version": "0.2.0",
            "sourceSha": FIRST_SHA,
            "digest": digest,
            "muppetApi": 5,
            "major": 0,
            "drvPath": FIRST_DRV,
            "templateContract": contract,
            "packages": {
                "teammate": "0.2.0",
                "muppet": "0.0.0",
                "sdk": "1.2.3",
                "observability": "0.1.0",
            },
        })
    );
    assert_eq!(
        json(&fixture, CONTRACT),
        serde_json::json!({"major": 0, "templateContract": contract})
    );
    // Every object is created only if absent, the release last.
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
    // The contract is pinned after the bundle, just before the release.
    assert!(puts[0].contains("runtime.tar.zst"), "{log}");
    assert!(puts[2].contains(CONTRACT), "{log}");
    assert!(puts[3].contains(&release("0.2.0")), "{log}");
}

#[test]
fn the_newest_release_of_the_same_derivation_needs_no_build() {
    let fixture = fixture(PACKAGE_VERSION);
    released(&fixture, FIRST_SHA, &[]);

    let printed = released(&fixture, LATER_SHA, &[]);
    assert!(
        printed.contains("already the newest release of 0.2, 0.2.0 (same derivation"),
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
fn a_new_derivation_with_the_newest_archive_reuses_it() {
    let fixture = fixture(PACKAGE_VERSION);
    released(&fixture, FIRST_SHA, &[]);

    let printed = released(&fixture, LATER_SHA, &[("STUB_DRV", LATER_DRV)]);
    assert!(
        printed.contains("already the newest release of 0.2, 0.2.0 (same archive digest)"),
        "{printed}"
    );
    assert_eq!(releases(&fixture), ["0.2.0.json"]);
}

#[test]
fn the_newest_archive_compressed_differently_is_reused() {
    let fixture = fixture(PACKAGE_VERSION);
    released(&fixture, FIRST_SHA, &[]);

    let printed = released(
        &fixture,
        LATER_SHA,
        &[("STUB_DRV", LATER_DRV), ("STUB_ZSTD", "2")],
    );
    assert!(printed.contains("0.2.0 (same archive)"), "{printed}");
    assert_eq!(releases(&fixture), ["0.2.0.json"]);
}

#[test]
fn a_changed_runtime_takes_the_next_patch() {
    let fixture = fixture(PACKAGE_VERSION);
    released(&fixture, FIRST_SHA, &[]);

    let printed = release_runtime(&fixture, LATER_SHA, LATER_DRV, "runtime-2");
    assert!(
        printed.contains("Released teammate runtime 0.2.1"),
        "{printed}"
    );
    let next = json(&fixture, &release("0.2.1"));
    assert_eq!(next["sourceSha"], LATER_SHA);
    assert_eq!(next["drvPath"], LATER_DRV);
    assert_eq!(next["packages"]["teammate"], PACKAGE_VERSION);
}

#[test]
fn a_revert_to_an_older_runtime_is_released_again_as_the_newest() {
    let fixture = fixture(PACKAGE_VERSION);
    release_runtime(&fixture, FIRST_SHA, FIRST_DRV, "runtime-1");
    release_runtime(&fixture, LATER_SHA, LATER_DRV, "runtime-2");

    // The revert builds runtime A again: same derivation, same archive.
    let printed = release_runtime(&fixture, OTHER_SHA, FIRST_DRV, "runtime-1");
    assert!(
        printed.contains("Released teammate runtime 0.2.2"),
        "{printed}"
    );
    assert_eq!(
        releases(&fixture),
        ["0.2.0.json", "0.2.1.json", "0.2.2.json"]
    );
    let revert = json(&fixture, &release("0.2.2"));
    assert_eq!(revert["sourceSha"], OTHER_SHA);
    assert_eq!(
        revert["digest"],
        json(&fixture, &release("0.2.0"))["digest"]
    );

    // Now it is the newest: the next run of it builds nothing.
    let printed = release_runtime(&fixture, OTHER_SHA, FIRST_DRV, "runtime-1");
    assert!(printed.contains("0.2.2 (same derivation"), "{printed}");
}

#[test]
fn finds_the_newest_of_many_patches() {
    let fixture = fixture(PACKAGE_VERSION);
    for (index, runtime) in ["a", "b", "c", "d", "e", "f"].into_iter().enumerate() {
        let drv = format!("/nix/store/{index}{index}{index}-macro-agent-runtime-0.0.0.drv");
        let sha = format!("{:040x}", index + 1);
        let printed = release_runtime(&fixture, &sha, &drv, runtime);
        assert!(
            printed.contains(&format!("Released teammate runtime 0.2.{index}")),
            "{printed}"
        );
    }
    let printed = release_runtime(
        &fixture,
        LATER_SHA,
        "/nix/store/555-macro-agent-runtime-0.0.0.drv",
        "f",
    );
    assert!(printed.contains("0.2.5 (same derivation"), "{printed}");
}

#[test]
fn a_new_minor_starts_at_the_package_version() {
    let fixture = fixture(PACKAGE_VERSION);
    released(&fixture, FIRST_SHA, &[]);
    set_package_version(&fixture, "0.3.0");

    let printed = release_runtime(&fixture, LATER_SHA, LATER_DRV, "runtime-2");
    assert!(
        printed.contains("Released teammate runtime 0.3.0"),
        "{printed}"
    );
    assert_eq!(releases(&fixture), ["0.2.0.json", "0.3.0.json"]);
}

#[test]
fn a_contract_change_without_a_new_major_is_refused() {
    let fixture = fixture(PACKAGE_VERSION);
    released(&fixture, FIRST_SHA, &[]);

    // A new minor with another template dependency set, as when two pull
    // requests each changed the contract under one major.
    set_package_version(&fixture, "0.3.0");
    set_template_dependencies(
        &fixture,
        r#"{"@macro-inc/teammate":"workspace:*","zod":"4"}"#,
    );
    let output = release_run(
        &fixture,
        LATER_SHA,
        &[("STUB_DRV", LATER_DRV), ("STUB_RUNTIME", "runtime-2")],
    );
    let printed = stdout(&output);
    assert!(!output.status.success(), "{printed}");
    assert!(
        printed.contains("the template contract changed without a major bump")
            && printed.contains("set \"version\" to 1.0.0"),
        "{printed}"
    );
    assert_eq!(nix_calls(&fixture, "build"), 0);

    // So is another muppetApi.
    set_template_dependencies(&fixture, r#"{"@macro-inc/teammate":"workspace:*"}"#);
    set_teammate_package(&fixture, "0.3.0", "6");
    let output = release_run(&fixture, LATER_SHA, &[("STUB_DRV", LATER_DRV)]);
    assert!(!output.status.success(), "{}", stdout(&output));

    // A new major takes the new contract.
    set_teammate_package(&fixture, "1.0.0", "6");
    let printed = release_runtime(&fixture, LATER_SHA, SECOND_DRV, "runtime-2");
    assert!(
        printed.contains("Released teammate runtime 1.0.0"),
        "{printed}"
    );
    assert!(object(&fixture, "agent-runtime-bundles/contracts/1.json").is_some());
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
        printed.contains("0.2.0 (another run released the same archive)"),
        "{printed}"
    );
    assert_eq!(releases(&fixture), ["0.2.0.json"]);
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
        ("templateContract", serde_json::json!(null)),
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
fn an_invalid_record_is_refused_before_it_is_written() {
    let fixture = fixture(PACKAGE_VERSION);
    let output = release_run(
        &fixture,
        FIRST_SHA,
        &[("STUB_MUPPET_PACKAGE", r#"{"version":"0.0.0"}"#)],
    );
    let printed = stdout(&output);
    assert!(!output.status.success(), "{printed}");
    assert!(
        printed.contains("0.2.0.json is not a valid release record"),
        "{printed}"
    );
    assert!(releases(&fixture).is_empty());
    let log = std::fs::read_to_string(&fixture.aws_log).expect("aws log");
    assert!(!log.contains("put-object"), "{log}");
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
fn main_moving_on_with_an_unrelated_commit_still_releases() {
    let fixture = fixture(PACKAGE_VERSION);
    let history = format!("{FIRST_SHA} {LATER_SHA} {OTHER_SHA}");
    released(&fixture, FIRST_SHA, &[("STUB_HISTORY", &history)]);

    // LATER_SHA changed the runtime; OTHER_SHA, an unrelated commit, landed
    // while its run waited.
    let printed = released(
        &fixture,
        LATER_SHA,
        &[
            ("STUB_HISTORY", &history),
            ("STUB_DRV", LATER_DRV),
            ("STUB_RUNTIME", "runtime-2"),
        ],
    );
    assert!(
        printed.contains("Released teammate runtime 0.2.1"),
        "{printed}"
    );
}

#[test]
fn an_old_run_after_a_newer_release_is_refused() {
    let fixture = fixture(PACKAGE_VERSION);
    let history = format!("{FIRST_SHA} {LATER_SHA}");
    released(&fixture, FIRST_SHA, &[("STUB_HISTORY", &history)]);
    release_runtime(&fixture, LATER_SHA, LATER_DRV, "runtime-2");

    // A re-run of FIRST_SHA's run, after LATER_SHA released 0.2.1.
    let output = release_run(
        &fixture,
        FIRST_SHA,
        &[("STUB_HISTORY", &history), ("STUB_DRV", SECOND_DRV)],
    );
    let printed = stdout(&output);
    assert!(!output.status.success(), "{printed}");
    assert!(
        printed.contains(&format!(
            "{FIRST_SHA} is not a descendant of {LATER_SHA}, which released 0.2.1"
        )),
        "{printed}"
    );
    assert_eq!(nix_calls(&fixture, "build"), 0);
    assert_eq!(releases(&fixture), ["0.2.0.json", "0.2.1.json"]);
}

#[test]
fn a_commit_off_main_is_refused() {
    let fixture = fixture(PACKAGE_VERSION);
    let output = release_run(
        &fixture,
        FIRST_SHA,
        &[("STUB_HISTORY", &format!("{LATER_SHA} {OTHER_SHA}"))],
    );
    let printed = stdout(&output);
    assert!(!output.status.success(), "{printed}");
    assert!(
        printed.contains(&format!("{FIRST_SHA} is not on main")),
        "{printed}"
    );
    assert_eq!(nix_calls(&fixture, "eval"), 0);
    assert!(releases(&fixture).is_empty());
}

#[test]
fn an_unreadable_pinned_contract_is_never_taken_as_no_contract() {
    let fixture = fixture(PACKAGE_VERSION);
    released(&fixture, FIRST_SHA, &[]);

    // Another contract under major 0, while the pinned contract can't be
    // read: the first check sees no contract, but its create finds one.
    set_package_version(&fixture, "0.3.0");
    set_template_dependencies(
        &fixture,
        r#"{"@macro-inc/teammate":"workspace:*","zod":"4"}"#,
    );
    let output = release_run(
        &fixture,
        LATER_SHA,
        &[
            ("STUB_DRV", LATER_DRV),
            ("STUB_RUNTIME", "runtime-2"),
            ("STUB_GET_DENIED", "agent-runtime-bundles/contracts/"),
        ],
    );
    let printed = stdout(&output);
    assert!(!output.status.success(), "{printed}");
    assert!(
        printed.contains("agent-runtime-bundles/contracts/0.json exists but can't be read"),
        "{printed}"
    );
    assert_eq!(releases(&fixture), ["0.2.0.json"]);
}

#[test]
fn a_failed_publish_pins_no_contract() {
    let fixture = fixture(PACKAGE_VERSION);
    let output = release_run(&fixture, FIRST_SHA, &[("STUB_PUT_FORBIDDEN", "1")]);
    assert!(!output.status.success(), "{}", stdout(&output));
    assert!(object(&fixture, CONTRACT).is_none());
    let log = std::fs::read_to_string(&fixture.aws_log).expect("aws log");
    assert!(
        !log.lines()
            .any(|line| line.contains("put-object") && line.contains(CONTRACT)),
        "{log}"
    );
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
