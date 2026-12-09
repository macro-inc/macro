//! The build script's publishing, against stand-ins: `nix` builds three tiny
//! files and runs `nix shell`'s command directly, `zstd` adds a prefix, and `aws`
//! keeps the bucket in a directory, answering 403 for a missing key (the
//! deploy key can't list the bucket) and 412 to a conditional create of a key
//! that exists.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const SOURCE_SHA: &str = "4f5c7d69c7fc685164701f4ec0a0b9b1768430a6";
const VERSION: &str = "macro-box/2026-11-25a";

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
    log: PathBuf,
}

/// A checkout whose build makes `kernel` as vmlinux, and an empty bucket.
fn fixture(kernel: &str) -> Fixture {
    let temp = tempfile::tempdir().expect("fixture directory");
    let root = temp.path().join("checkout");
    let bin = temp.path().join("bin");
    let bucket = temp.path().join("bucket");
    for directory in [&root, &bin, &bucket] {
        std::fs::create_dir_all(directory).expect("fixture directory");
    }
    std::fs::write(temp.path().join("kvm"), "").expect("kvm stand-in");
    stub(&bin, "git", r#"echo "$SOURCE_SHA""#);
    stub(
        &bin,
        "nix",
        &format!(
            r#"case "$1" in
  build) mkdir -p result-image; printf '%s' '{kernel}' > result-image/kernel
         ln -sf kernel result-image/vmlinux
         printf 'rootfs' > result-image/rootfs.ext4; printf 'console=ttyS0' > result-image/boot_args ;;
  shell) while [ "$1" != -c ]; do shift; done; shift
         export PATH="$STUB_BIN:$PATH"; exec "$@" ;;
esac"#
        ),
    );
    stub(
        &bin,
        "zstd",
        r#"if [[ "$#" != 4 || "$4" != '-c' ]]; then exit 1; fi
printf '%s' 'compressed:'; cat"#,
    );
    stub(
        &bin,
        "aws",
        r#"printf '%s\n' "$*" >> "$STUB_AWS_LOG"
key() { local url=$1; url=${url#s3://}; echo "$STUB_BUCKET/${url#*/}"; }
if [ "$1 $2" = 's3api get-object' ]; then
  target="$STUB_BUCKET/$6"
  reads=$(grep -c '^s3api get-object ' "$STUB_AWS_LOG")
  if [ ! -f "$target" ] || { [ "${STUB_INITIAL_GET_MISSING:-}" = 1 ] && [ "$reads" -eq 1 ]; }; then
    echo 'An error occurred (AccessDenied) when calling the GetObject operation: Forbidden' >&2; exit 254
  fi
  [ -z "${STUB_READBACK_FORBIDDEN:-}" ] || { echo "An error occurred (AccessDenied) when calling the GetObject operation: Access Denied" >&2; exit 254; }
  cp "$target" "$7"; exit 0
fi
if [ "$1 $2 $3" = "s3 cp --only-show-errors" ]; then
  [ -z "${STUB_UPLOAD_FORBIDDEN:-}" ] || { echo "An error occurred (AccessDenied) when calling the UploadPart operation: Access Denied" >&2; exit 1; }
  mkdir -p "$(dirname "$(key "$5")")"; cp "$4" "$(key "$5")"
  exit 0
fi
if [ "$1 $2" = "s3api put-object" ]; then
  [ -z "${STUB_PUT_FORBIDDEN:-}" ] || { echo "An error occurred (AccessDenied) when calling the PutObject operation: Access Denied" >&2; exit 254; }
  target="$STUB_BUCKET/$6"
  [ "$9 ${10}" = '--if-none-match *' ] || exit 2
  [ ! -f "$target" ] || { printf '\nAn error occurred (PreconditionFailed) when calling the PutObject operation (412): At least one of the pre-conditions you specified did not hold\n' >&2; exit 254; }
  mkdir -p "$(dirname "$target")"; cp "$8" "$target"; exit 0
fi
exit 3"#,
    );
    Fixture {
        log: temp.path().join("aws.log"),
        _temp: temp,
        root,
        bin,
        bucket,
    }
}

fn run(fixture: &Fixture, extra: &[(&str, &str)]) -> std::process::Output {
    std::fs::write(&fixture.log, "").expect("clear aws log");
    let mut command = std::process::Command::new("bash");
    command
        .args([
            "-c",
            "export PATH=\"$STUB_BIN:$PATH\"\nexec bash \"$STUB_SCRIPT\"",
        ])
        .current_dir(&fixture.root)
        .env("STUB_BIN", &fixture.bin)
        .env(
            "STUB_SCRIPT",
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src/workflows/scripts/firecracker_image_rollout_build.sh"),
        )
        .env("STUB_BUCKET", &fixture.bucket)
        .env("STUB_AWS_LOG", &fixture.log)
        .env(
            "KVM_DEVICE",
            fixture.bin.parent().expect("temp").join("kvm"),
        )
        .env("SOURCE_SHA", SOURCE_SHA)
        .env("IMAGE_VERSION", VERSION)
        .env("FILES_DIR", fixture.root.join("files"))
        .env("NIX_CACHE_URL", "s3://macro-nix-cache?region=us-east-1");
    for (name, value) in extra {
        command.env(name, value);
    }
    command.output().expect("run the build script")
}

fn published(fixture: &Fixture) -> Vec<String> {
    let directory = fixture.bucket.join("firecracker-images").join(VERSION);
    let mut names: Vec<String> = std::fs::read_dir(directory)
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

#[test]
fn a_new_version_compresses_symlinked_input_then_creates_its_manifest() {
    let fixture = fixture("kernel-1");
    let output = run(&fixture, &[]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    assert!(
        stdout.contains("published macro-box/2026-11-25a"),
        "{stdout}"
    );
    let mut expected = vec![
        format!("{}-vmlinux.zst", sha256_hex(b"kernel-1")),
        format!("{}-rootfs.ext4.zst", sha256_hex(b"rootfs")),
        format!("{}-boot_args.zst", sha256_hex(b"console=ttyS0")),
        "files.json".to_owned(),
    ];
    expected.sort();
    assert_eq!(published(&fixture), expected);
    let directory = fixture.bucket.join("firecracker-images").join(VERSION);
    let kernel = directory.join(format!("{}-vmlinux.zst", sha256_hex(b"kernel-1")));
    assert_eq!(
        std::fs::read(kernel).expect("published kernel"),
        b"compressed:kernel-1"
    );
    let log = std::fs::read_to_string(&fixture.log).expect("aws log");
    assert!(log.contains("--if-none-match *"), "{log}");
    // The manifest is created after every file.
    assert!(
        log.lines().last().expect("calls").contains("put-object"),
        "{log}"
    );
}

#[test]
fn the_same_build_again_finds_its_version_published_with_these_files() {
    let fixture = fixture("kernel-1");
    assert!(run(&fixture, &[]).status.success());
    let output = run(&fixture, &[("STUB_INITIAL_GET_MISSING", "1")]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    assert!(
        stdout.contains("already published with these files"),
        "{stdout}"
    );
}

#[test]
fn a_different_build_of_a_published_version_is_refused() {
    let fixture = fixture("kernel-1");
    assert!(run(&fixture, &[]).status.success());
    let manifest = fixture
        .bucket
        .join("firecracker-images")
        .join(VERSION)
        .join("files.json");
    let before = std::fs::read(&manifest).expect("manifest");
    std::fs::remove_dir_all(fixture.root.join("result-image")).expect("clean build");
    stub(
        &fixture.bin,
        "nix",
        r#"case "$1" in
  build) mkdir -p result-image; printf 'kernel-2' > result-image/vmlinux
         printf 'rootfs' > result-image/rootfs.ext4; printf 'console=ttyS0' > result-image/boot_args ;;
  shell) while [ "$1" != -c ]; do shift; done; shift
         export PATH="$STUB_BIN:$PATH"; exec "$@" ;;
esac"#,
    );

    let output = run(&fixture, &[("STUB_INITIAL_GET_MISSING", "1")]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!output.status.success(), "{stdout}");
    assert!(
        stdout.contains("already published with other files"),
        "{stdout}"
    );
    // The published manifest still names the first build's files.
    assert_eq!(std::fs::read(&manifest).expect("manifest"), before);
}

#[test]
fn a_refused_publish_says_what_aws_answered() {
    let fixture = fixture("kernel-1");
    let output = run(&fixture, &[("STUB_PUT_FORBIDDEN", "1")]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!output.status.success(), "{stdout}");
    assert!(stdout.contains("AWS said:"), "{stdout}");
    assert!(stdout.contains("Access Denied"), "{stdout}");
    assert!(!published(&fixture).contains(&"files.json".to_owned()));
}

#[test]
fn a_published_manifest_that_cannot_be_read_fails_the_retry() {
    let fixture = fixture("kernel-1");
    assert!(run(&fixture, &[]).status.success());

    let output = run(
        &fixture,
        &[
            ("STUB_INITIAL_GET_MISSING", "1"),
            ("STUB_READBACK_FORBIDDEN", "1"),
        ],
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!output.status.success(), "{stdout}");
    assert!(
        stdout.contains("GetObject operation: Access Denied"),
        "{stdout}"
    );
    assert!(
        stdout.contains("is published but its files.json can't be read"),
        "{stdout}"
    );
}

#[test]
fn a_failed_object_upload_does_not_publish_a_manifest() {
    let fixture = fixture("kernel-1");
    let output = run(&fixture, &[("STUB_UPLOAD_FORBIDDEN", "1")]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!output.status.success(), "{stdout}");
    assert!(
        stdout.contains("UploadPart operation: Access Denied"),
        "{stdout}"
    );
    assert!(stdout.contains("uploading vmlinux failed"), "{stdout}");
    let log = std::fs::read_to_string(&fixture.log).expect("aws log");
    assert!(!log.contains("put-object"), "{log}");
}

#[test]
fn reuses_the_published_manifest_without_building_or_uploading() {
    let fixture = fixture("kernel-1");
    assert!(run(&fixture, &[]).status.success());
    std::fs::remove_dir_all(fixture.root.join("result-image")).expect("clean build");
    let manifest = fixture.root.join("files/files.json");
    let before = std::fs::read(&manifest).expect("first manifest");
    std::fs::remove_file(&manifest).expect("clean manifest");

    let output = run(&fixture, &[]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    assert!(stdout.contains("reusing macro-box/2026-11-25a"), "{stdout}");
    assert!(!fixture.root.join("result-image").exists());
    assert_eq!(std::fs::read(manifest).expect("reused manifest"), before);
    let log = std::fs::read_to_string(&fixture.log).expect("aws log");
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.starts_with("s3api get-object "), "{log}");
}

#[test]
fn rejects_a_published_version_from_another_commit() {
    let fixture = fixture("kernel-1");
    assert!(run(&fixture, &[]).status.success());
    std::fs::remove_dir_all(fixture.root.join("result-image")).expect("clean build");

    let output = run(
        &fixture,
        &[("SOURCE_SHA", "0000000000000000000000000000000000000001")],
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!output.status.success(), "{stdout}");
    assert!(
        stdout.contains("has a different published source commit"),
        "{stdout}"
    );
    assert!(!fixture.root.join("result-image").exists());
}

#[test]
fn rejects_invalid_file_metadata_in_a_published_manifest() {
    let fixture = fixture("kernel-1");
    assert!(run(&fixture, &[]).status.success());
    let path = fixture
        .bucket
        .join("firecracker-images")
        .join(VERSION)
        .join("files.json");
    let valid: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).expect("manifest")).expect("parse manifest");

    for (field, value) in [
        ("name", serde_json::json!("unexpected")),
        ("sha256", serde_json::json!("1234")),
        ("bytes", serde_json::json!(0)),
    ] {
        let mut invalid = valid.clone();
        invalid["files"][0][field] = value;
        std::fs::write(
            &path,
            serde_json::to_vec(&invalid).expect("serialize manifest"),
        )
        .expect("write manifest");

        let output = run(&fixture, &[]);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(!output.status.success(), "{field}: {stdout}");
        assert!(
            stdout.contains("has an invalid published manifest"),
            "{field}: {stdout}"
        );
    }
}

/// Runs a workflow script with `bin` first on PATH and `vars` in its environment.
fn run_script(script: &str, bin: &Path, vars: &[(&str, &str)]) -> std::process::Output {
    let mut command = std::process::Command::new("bash");
    command
        .args([
            "-c",
            "export PATH=\"$STUB_BIN:$PATH\"\nexec bash \"$STUB_SCRIPT\"",
        ])
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("STUB_BIN", bin)
        .env(
            "STUB_SCRIPT",
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src/workflows/scripts")
                .join(script),
        );
    for (name, value) in vars {
        command.env(name, value);
    }
    command.output().expect("run the script")
}

/// A downloaded `teammates_admin` that logs each call and the credentials it
/// was given, a Doppler that answers `STUB_DOPPLER_KEY` for the config asked
/// (logged), and the image's `files.json`, in a fresh directory.
fn roll_out_fixture() -> (tempfile::TempDir, String) {
    let temp = tempfile::tempdir().expect("fixture directory");
    stub(
        temp.path(),
        "teammates_admin",
        r#"printf '%s|key=%s|doppler=%s\n' "$*" "$TEAMMATES_OPERATOR_KEY" "${DOPPLER_TOKEN:-none}" >> "$CLI_DIR/calls"
[ "$3 $4" != "images wait-staged" ] || [ -z "${STUB_NOT_STAGED:-}" ] || { echo 'not staged in time' >&2; exit 1; }"#,
    );
    stub(
        temp.path(),
        "curl",
        r#"[[ "$*" == *"Authorization: Bearer doppler-token"* ]] || exit 22
url=${@: -1}; config=${url#*config=}; echo "${config%%&*}" >> "$CLI_DIR/doppler"
printf '{"TEAMMATES_OPERATOR_KEY":"%s"}' "$STUB_DOPPLER_KEY""#,
    );
    let sha = "1".repeat(64);
    let files: Vec<_> = ["vmlinux", "rootfs.ext4", "boot_args"]
        .into_iter()
        .map(|name| serde_json::json!({"name": name, "sha256": sha, "bytes": 1}))
        .collect();
    let manifest = serde_json::json!({"source_sha": SOURCE_SHA, "files": files});
    std::fs::write(temp.path().join("files.json"), manifest.to_string()).expect("write manifest");
    let binary = temp.path().join("teammates_admin");
    let digest = sha256_hex(&std::fs::read(&binary).expect("read binary fixture"));
    std::fs::set_permissions(binary, std::fs::Permissions::from_mode(0o644))
        .expect("strip the executable bit as artifact download does");
    (temp, digest)
}

fn roll_out(directory: &Path, digest: &str, extra: &[(&str, &str)]) -> std::process::Output {
    let directory = directory.to_str().expect("utf-8 path");
    let mut vars = vec![
        ("ENVIRONMENT", "dev"),
        ("CLI_DIR", directory),
        ("FILES_DIR", directory),
        ("CLI_SHA256", digest),
        ("DOPPLER_TOKEN", "doppler-token"),
        ("STUB_DOPPLER_KEY", "operator-key"),
        ("RUNNER_TEMP", directory),
        ("IMAGE_VERSION", VERSION),
        ("STAGE_TIMEOUT_MINUTES", "180"),
        ("RUN_URL", "https://example.invalid/run/1"),
        ("GITHUB_STEP_SUMMARY", "/dev/null"),
    ];
    vars.extend_from_slice(extra);
    run_script(
        "firecracker_image_rollout_run.sh",
        Path::new(directory),
        &vars,
    )
}

fn calls(directory: &Path) -> Vec<String> {
    std::fs::read_to_string(directory.join("calls"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn the_roll_out_publishes_waits_for_staging_then_sets_both_families_with_only_the_operator_key() {
    let (temp, digest) = roll_out_fixture();
    let output = roll_out(temp.path(), &digest, &[]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        std::fs::read_to_string(temp.path().join("doppler")).expect("doppler asked"),
        "dev\n"
    );
    let manifest = temp.path().join("files.json");
    assert_eq!(
        calls(temp.path()),
        [
            format!(
                "--env dev images publish --version {VERSION} --manifest {} --by https://example.invalid/run/1 --yes|key=operator-key|doppler=none",
                manifest.display()
            ),
            format!(
                "--env dev images wait-staged {VERSION} --timeout-minutes 180|key=operator-key|doppler=none"
            ),
            format!(
                "--env dev images set-desired agent {VERSION} --by https://example.invalid/run/1 --yes|key=operator-key|doppler=none"
            ),
            format!(
                "--env dev images set-desired regular {VERSION} --by https://example.invalid/run/1 --yes|key=operator-key|doppler=none"
            ),
        ]
    );
}

#[test]
fn a_prod_roll_out_reads_the_prd_key() {
    let (temp, digest) = roll_out_fixture();
    let output = roll_out(temp.path(), &digest, &[("ENVIRONMENT", "prod")]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        std::fs::read_to_string(temp.path().join("doppler")).expect("doppler asked"),
        "prd\n"
    );
    assert!(
        calls(temp.path())
            .iter()
            .all(|call| call.starts_with("--env prod images ")),
        "{:?}",
        calls(temp.path())
    );
}

#[test]
fn an_image_the_hosts_did_not_stage_is_never_set_desired() {
    let (temp, digest) = roll_out_fixture();
    let output = roll_out(temp.path(), &digest, &[("STUB_NOT_STAGED", "1")]);
    assert!(!output.status.success(), "{output:?}");
    let made = calls(temp.path());
    assert_eq!(made.len(), 2, "{made:?}");
    assert!(
        made.iter().all(|call| !call.contains("set-desired")),
        "{made:?}"
    );
}

#[test]
fn the_roll_out_refuses_without_the_operator_key_or_a_verified_cli() {
    let (temp, digest) = roll_out_fixture();
    let mismatch = sha256_hex(b"other bytes");
    for (extra, message) in [
        (
            vec![("STUB_DOPPLER_KEY", "")],
            "agent-harness-service/dev has no TEAMMATES_OPERATOR_KEY in Doppler",
        ),
        (
            vec![("DOPPLER_TOKEN", "wrong")],
            "agent-harness-service/dev's operator key could not be read from Doppler",
        ),
        (
            vec![("CLI_SHA256", "xyz")],
            "the rollout CLI checksum is missing or invalid",
        ),
        (
            vec![("CLI_SHA256", mismatch.as_str())],
            "the rollout CLI checksum could not be verified",
        ),
        (
            vec![("ENVIRONMENT", "staging")],
            "environment must be dev or prod, not 'staging'",
        ),
    ] {
        let output = roll_out(temp.path(), &digest, &extra);
        assert!(!output.status.success(), "{extra:?}");
        assert!(
            String::from_utf8_lossy(&output.stdout).contains(message),
            "{extra:?}: {output:?}"
        );
        assert!(calls(temp.path()).is_empty(), "{extra:?}");
    }
}

fn resolved(extra: &[(&str, &str)]) -> String {
    let temp = tempfile::tempdir().expect("fixture directory");
    let out = temp.path().join("output");
    let out_text = out.to_str().expect("utf-8 path");
    let mut vars = vec![("GITHUB_OUTPUT", out_text), ("GITHUB_SHA", SOURCE_SHA)];
    vars.extend_from_slice(extra);
    let output = run_script("firecracker_image_rollout_resolve.sh", temp.path(), &vars);
    assert!(output.status.success(), "{output:?}");
    std::fs::read_to_string(out).expect("read outputs")
}

#[test]
fn a_dispatch_rolls_out_its_inputs_and_the_schedule_rolls_todays_main_out_to_dev() {
    assert_eq!(
        resolved(&[
            ("EVENT_NAME", "workflow_dispatch"),
            ("INPUT_ENVIRONMENT", "prod"),
            ("INPUT_SOURCE_SHA", "2".repeat(40).as_str()),
            ("INPUT_IMAGE_VERSION", VERSION),
        ]),
        format!(
            "environment=prod\nsource_sha={}\nimage_version={VERSION}\n",
            "2".repeat(40)
        )
    );

    let scheduled = resolved(&[("EVENT_NAME", "schedule")]);
    let lines: Vec<&str> = scheduled.lines().collect();
    assert_eq!(
        lines[..2],
        ["environment=dev", &format!("source_sha={SOURCE_SHA}")]
    );
    let version = lines[2]
        .strip_prefix("image_version=macro-box/")
        .expect("version");
    let date = version.strip_suffix('n').expect("the schedule's letter");
    let parts: Vec<&str> = date.split('-').collect();
    assert_eq!(
        parts.iter().map(|part| part.len()).collect::<Vec<_>>(),
        [4, 2, 2],
        "{version}"
    );
    assert!(
        parts
            .iter()
            .all(|part| part.bytes().all(|byte| byte.is_ascii_digit())),
        "{version}"
    );
}

#[test]
fn the_roll_out_job_has_no_database_or_aws_access_and_reads_its_key_from_doppler() {
    let yaml = super::firecracker_image_rollout()
        .to_string()
        .expect("render rollout workflow");
    let workflow: serde_yaml::Value = serde_yaml::from_str(&yaml).expect("parse rollout workflow");
    assert!(
        workflow["on"]["schedule"]
            .as_sequence()
            .is_some_and(|crons| !crons.is_empty())
    );

    let rollout = yaml.split("\n  roll-out:\n").nth(1).expect("rollout job");
    assert!(rollout.contains("DOPPLER_TOKEN: ${{ secrets.DOPPLER_TOKEN }}"));
    assert!(rollout.contains("CLI_SHA256: ${{ needs.build.outputs.cli_sha256 }}"));
    for forbidden in [
        "environment:",
        "secretsmanager",
        "macro-db",
        "AWS_",
        "DATABASE",
        "cargo ",
    ] {
        assert!(!rollout.contains(forbidden), "{forbidden}");
    }
    assert!(!rollout.contains("actions/checkout@"));
}

#[test]
fn the_image_is_built_only_after_the_teammate_checks_pass_at_its_commit() {
    let yaml = super::firecracker_image_rollout()
        .to_string()
        .expect("render rollout workflow");
    let workflow: serde_yaml::Value = serde_yaml::from_str(&yaml).expect("parse rollout workflow");
    let jobs = &workflow["jobs"];

    let needs: Vec<&str> = jobs["build"]["needs"]
        .as_sequence()
        .expect("build needs")
        .iter()
        .map(|job| job.as_str().expect("job name"))
        .collect();
    assert_eq!(needs, ["validate", "check-teammate"]);

    let steps = jobs["check-teammate"]["steps"]
        .as_sequence()
        .expect("check steps");
    let image_checkout = steps
        .iter()
        .position(|step| {
            step["with"]["ref"].as_str() == Some("${{ needs.validate.outputs.source_sha }}")
        })
        .expect("checks out the image's commit");
    let check = steps
        .iter()
        .position(|step| {
            step["run"].as_str() == Some("bun run check")
                && step["working-directory"].as_str() == Some("packages/teammate")
        })
        .expect("runs the teammate check");
    assert!(image_checkout < check);
}

/// Runs the cache push in `root` against a `nix` stand-in: the store holds
/// `before` before the build and `after` after it, `built` of them were built
/// here (the rest substituted), and `nix copy` logs what it was given.
fn push(before: &[&str], after: &[&str], built: &[&str], image: Option<&str>) -> String {
    let temp = tempfile::tempdir().expect("fixture directory");
    let root = temp.path().join("checkout");
    let bin = temp.path().join("bin");
    let runner = temp.path().join("runner");
    for directory in [&root, &bin, &runner] {
        std::fs::create_dir_all(directory).expect("fixture directory");
    }
    std::fs::write(runner.join("store-before"), before.join("\n") + "\n").expect("snapshot");
    if let Some(image) = image {
        std::os::unix::fs::symlink(image, root.join("result-image")).expect("image link");
    }
    let info: serde_json::Map<String, serde_json::Value> = after
        .iter()
        .map(|path| {
            (
                (*path).to_owned(),
                serde_json::json!({ "ultimate": built.contains(path) }),
            )
        })
        .collect();
    std::fs::write(
        temp.path().join("path-info.json"),
        serde_json::Value::Object(info).to_string(),
    )
    .expect("path info");
    std::fs::write(temp.path().join("store-after"), after.join("\n") + "\n").expect("store");
    stub(
        &bin,
        "nix",
        r#"case "$1 $2" in
  "path-info --all") cat "$STUB_DIR/store-after" ;;
  "path-info --json") cat >/dev/null; cat "$STUB_DIR/path-info.json" ;;
  "copy --stdin") cat > "$STUB_DIR/copied"; printf '%s\n' "$4" > "$STUB_DIR/copied-to" ;;
  *) exit 3 ;;
esac"#,
    );
    stub(&bin, "realpath", r#"readlink "$2""#);
    let output = std::process::Command::new("bash")
        .args([
            "-c",
            "export PATH=\"$STUB_BIN:$PATH\"\nexec bash \"$STUB_SCRIPT\"",
        ])
        // CI's dev shell sets `BASH_ENV`, which would put the real
        // `realpath` back in front of the stand-in.
        .env_remove("BASH_ENV")
        .current_dir(&root)
        .env("STUB_BIN", &bin)
        .env("STUB_DIR", temp.path())
        .env(
            "STUB_SCRIPT",
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src/workflows/scripts/firecracker_image_cache_push.sh"),
        )
        .env("RUNNER_TEMP", &runner)
        .env("NIX_CACHE_URL", "s3://macro-nix-cache?region=us-east-1")
        .env("NIX_CACHE_SIGNING_KEY", "cache-key:secret")
        .output()
        .expect("run the push script");
    assert!(output.status.success(), "{output:?}");
    assert!(
        !runner.join("nix-cache-signing-key").exists(),
        "the key is removed"
    );
    std::fs::read_to_string(temp.path().join("copied")).unwrap_or_default()
}

#[test]
fn the_cache_push_sends_only_what_the_build_built_and_never_the_image() {
    let copied = push(
        &["/nix/store/a-old"],
        &[
            "/nix/store/a-old",
            "/nix/store/b-substituted",
            "/nix/store/c-built",
            "/nix/store/d-image",
        ],
        &["/nix/store/c-built", "/nix/store/d-image"],
        Some("/nix/store/d-image"),
    );

    assert_eq!(copied, "/nix/store/c-built\n");
}

#[test]
fn the_cache_push_after_a_cancelled_build_sends_what_it_finished() {
    // No image link: the build never finished.
    let copied = push(
        &[],
        &["/nix/store/c-built", "/nix/store/e-built"],
        &["/nix/store/c-built", "/nix/store/e-built"],
        None,
    );

    assert_eq!(copied, "/nix/store/c-built\n/nix/store/e-built\n");
}

#[test]
fn the_build_job_pushes_to_the_nix_cache_even_when_its_build_fails() {
    let yaml = super::firecracker_image_rollout()
        .to_string()
        .expect("render rollout workflow");
    let workflow: serde_yaml::Value = serde_yaml::from_str(&yaml).expect("parse rollout workflow");
    let steps = workflow["jobs"]["build"]["steps"]
        .as_sequence()
        .expect("build steps");
    let position = |name: &str| {
        steps
            .iter()
            .position(|step| step["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("{name}"))
    };
    let snapshot = position("Record the store before the build");
    let build = position("Build, hash and publish the image");
    let push = position("Push what the build built to the nix cache");
    assert!(snapshot < build && build < push);
    assert_eq!(steps[push]["if"].as_str(), Some("always()"));
}

#[test]
fn the_rollout_cli_is_built_with_the_operator_commands() {
    // Without `operator` the binary is only the guest daemon: no `--env`, no
    // `images`, and the roll-out job fails on its first call.
    let workflow: serde_yaml::Value =
        serde_yaml::from_str(&super::firecracker_image_rollout().to_string().unwrap()).unwrap();
    let build = workflow["jobs"]
        .as_mapping()
        .unwrap()
        .values()
        .flat_map(|job| job["steps"].as_sequence().into_iter().flatten())
        .find(|step| step["name"].as_str() == Some("Build the rollout CLI"))
        .expect("a step builds the rollout CLI");
    assert_eq!(build["env"]["CLI_DEFAULT_FEATURES"].as_str(), Some("false"));
    assert_eq!(build["env"]["CLI_FEATURE"].as_str(), Some("operator"));
}

/// A private repository refuses a fetch without a credential, and the
/// checkout keeps none: `validate` sends the job's token when it fetches
/// main's history.
#[test]
fn validate_fetches_main_with_the_job_token() {
    let program = format!(
        "git init -q\ngit remote add origin \"$TEST_URL\"\n{}",
        include_str!("../scripts/firecracker_image_rollout_validate.sh")
    );
    assert_eq!(
        crate::workflows::steps::test::authorization_sent(
            &program,
            &[
                ("ENVIRONMENT", "dev"),
                ("IMAGE_VERSION", "macro-box/2026-11-24a"),
                ("SOURCE_SHA", "aee4f581307959e81aa25037175675219f3c9ab6"),
            ],
        ),
        [crate::workflows::steps::test::TEST_TOKEN_AUTHORIZATION]
    );
}
