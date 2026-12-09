//! The release workflow's steps, and the bundle script they share with the
//! Agent runtime rollout, against stand-ins: `git` names the checked-out
//! commit, `nix` evaluates the derivation `STUB_DRV`, builds a tiny runtime
//! whose contents come from `STUB_RUNTIME` and runs `nix shell`'s command
//! directly, `zstd` adds a two-byte header, `aws` keeps the bucket in a
//! directory, and `teammates_admin` logs its arguments and the bundle it was
//! handed. What the CLI decides is tested in `hosted_runtimes`
//! (`domain::runtime_publish`).

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const FIRST_SHA: &str = "4f5c7d69c7fc685164701f4ec0a0b9b1768430a6";
const FIRST_DRV: &str = "/nix/store/aaaaaaaa-macro-agent-runtime-0.0.0.drv";
const PACKAGE_VERSION: &str = "0.2.0";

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
    output: PathBuf,
    cli_log: PathBuf,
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
        output: temp.path().join("github_output"),
        cli_log: temp.path().join("cli.log"),
        temp,
        root,
        bin,
        bucket,
    };
    set_package_version(&fixture, version);
    set_template_dependencies(&fixture, r#"{"@macro-inc/teammate":"workspace:*"}"#);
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
    // The CLI: its arguments, then the files of any `--bundle` it got.
    stub(
        &fixture.bin,
        "teammates_admin",
        r#"printf '%s\n' "$*" >> "$STUB_CLI_LOG"
while [ "$#" -gt 0 ]; do
  if [ "$1" = --bundle ]; then ls "$2" >> "$STUB_CLI_LOG"; fi
  shift
done
echo build=true >> "$GITHUB_OUTPUT""#,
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
    std::fs::write(&fixture.output, "").expect("clear the step outputs");
    std::fs::write(&fixture.cli_log, "").expect("clear the CLI log");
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
        .env("STUB_HEAD", head)
        .env("STUB_DRV", FIRST_DRV)
        .env("STUB_RUNTIME", "runtime-1")
        .env("GITHUB_REF", "refs/heads/main")
        .env("GITHUB_SHA", head)
        .env("GITHUB_REPOSITORY", "macro-inc/macro")
        .env("GITHUB_API_URL", "https://api.github.example")
        .env("GH_TOKEN", "test-token")
        .env("ARTIFACT_DIR", fixture.root.join("artifact"))
        .env("CLI_DIR", &fixture.bin)
        .env("GITHUB_OUTPUT", &fixture.output)
        .env("STUB_CLI_LOG", &fixture.cli_log)
        .env("NIX_CACHE_URL", "s3://macro-nix-cache?region=us-east-1");
    for (name, value) in extra {
        command.env(name, value);
    }
    command.output().expect("run the step script")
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

fn nix_calls(fixture: &Fixture, call: &str) -> usize {
    std::fs::read_to_string(&fixture.nix_log)
        .expect("nix log")
        .lines()
        .filter(|line| *line == call)
        .count()
}

fn outputs(fixture: &Fixture) -> Vec<String> {
    std::fs::read_to_string(&fixture.output)
        .expect("step outputs")
        .lines()
        .map(str::to_owned)
        .collect()
}

fn cli_log(fixture: &Fixture) -> Vec<String> {
    std::fs::read_to_string(&fixture.cli_log)
        .expect("CLI log")
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The template contract the plan step hands on.
fn planned_contract(fixture: &Fixture) -> String {
    let output = run_script(fixture, "teammate_runtime_release_plan.sh", FIRST_SHA, &[]);
    assert!(output.status.success(), "{}", stdout(&output));
    outputs(fixture)
        .iter()
        .find_map(|line| line.strip_prefix("contract="))
        .expect("a contract output")
        .to_owned()
}

#[test]
fn the_plan_evaluates_the_derivation_and_asks_the_cli_without_building() {
    let fixture = fixture(PACKAGE_VERSION);

    let contract = planned_contract(&fixture);

    assert_eq!(contract.len(), 64);
    assert!(contract.bytes().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(
        outputs(&fixture),
        vec![
            format!("drv={FIRST_DRV}"),
            format!("contract={contract}"),
            "build=true".to_owned(),
        ]
    );
    assert_eq!(
        cli_log(&fixture),
        vec![format!(
            "--env prod runtime publish --source {FIRST_SHA} --drv {FIRST_DRV} --template-contract {contract}"
        )]
    );
    assert_eq!(nix_calls(&fixture, "eval"), 1);
    assert_eq!(nix_calls(&fixture, "build"), 0);
    assert!(
        std::fs::read_to_string(&fixture.aws_log)
            .expect("aws log")
            .is_empty(),
        "the plan reaches the bucket only through the CLI"
    );
}

#[test]
fn the_contract_is_the_template_dependencies_and_muppet_api() {
    let fixture = fixture(PACKAGE_VERSION);
    let first = planned_contract(&fixture);
    // The package version is not part of it.
    set_package_version(&fixture, "0.3.0");
    assert_eq!(planned_contract(&fixture), first);
    set_template_dependencies(
        &fixture,
        r#"{"@macro-inc/teammate":"workspace:*","zod":"4"}"#,
    );
    let dependencies = planned_contract(&fixture);
    assert_ne!(dependencies, first);
    set_teammate_package(&fixture, "0.3.0", "6");
    assert_ne!(planned_contract(&fixture), dependencies);
}

#[test]
fn the_publish_step_builds_and_hands_the_cli_the_bundle() {
    let fixture = fixture(PACKAGE_VERSION);
    let contract = "c".repeat(64);

    let output = run_script(
        &fixture,
        "teammate_runtime_release_publish.sh",
        FIRST_SHA,
        &[("DRV", FIRST_DRV), ("CONTRACT", &contract)],
    );

    assert!(output.status.success(), "{}", stdout(&output));
    assert_eq!(nix_calls(&fixture, "build"), 1);
    assert_eq!(
        cli_log(&fixture),
        vec![
            format!(
                "--env prod runtime publish --source {FIRST_SHA} --drv {FIRST_DRV} --template-contract {contract} --bundle {} --yes",
                fixture.root.join("artifact").display()
            ),
            "manifest.json".to_owned(),
            "runtime.tar".to_owned(),
            "runtime.tar.zst".to_owned(),
        ]
    );
    let manifest: serde_json::Value = serde_json::from_slice(
        &std::fs::read(fixture.root.join("artifact/manifest.json")).expect("manifest"),
    )
    .expect("json");
    assert_eq!(manifest["version"], FIRST_SHA);
    assert_eq!(manifest["teammateVersion"], PACKAGE_VERSION);
    assert!(
        std::fs::read_to_string(&fixture.aws_log)
            .expect("aws log")
            .is_empty(),
        "the bundle reaches the bucket only through the CLI"
    );
}

#[test]
fn the_rollout_publishes_its_bundle_under_its_commit() {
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
    assert!(
        object(
            &fixture,
            &format!("agent-runtime-bundles/{FIRST_SHA}/runtime.tar.zst")
        )
        .is_some()
    );
}
