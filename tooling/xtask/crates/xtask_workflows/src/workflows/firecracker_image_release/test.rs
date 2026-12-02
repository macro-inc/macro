//! The release script against stand-ins: `git` names the checked-out
//! commit, `curl` answers GitHub's compare API with every commit following
//! the one before, `nix` evaluates the derivation `STUB_DRV`, builds three
//! tiny files whose kernel holds `STUB_KERNEL` and runs `nix shell`'s
//! command directly, `zstd` adds a prefix, and `aws` keeps the bucket in a
//! directory, answering 403 for a missing key (the deploy key can't list the
//! bucket) and 412 to a conditional create of a key that exists.
//! `STUB_RACE_FILE` makes the first create of a release key find that record
//! there, as if another run had just written it.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const FIRST_SHA: &str = "4f5c7d69c7fc685164701f4ec0a0b9b1768430a6";
const LATER_SHA: &str = "9a1b2c3d4e5f60718293a4b5c6d7e8f901234567";
const FIRST_DRV: &str = "/nix/store/aaaaaaaa-macro-box-firecracker.drv";
const LATER_DRV: &str = "/nix/store/bbbbbbbb-macro-box-firecracker.drv";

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
    nix_log: PathBuf,
}

/// A checkout at image version `version` baking teammate `0.2.0`, and an
/// empty bucket.
fn fixture(version: &str) -> Fixture {
    let temp = tempfile::tempdir().expect("fixture directory");
    let root = temp.path().join("checkout");
    let bin = temp.path().join("bin");
    let bucket = temp.path().join("bucket");
    for directory in [&root, &bin, &bucket] {
        std::fs::create_dir_all(directory).expect("fixture directory");
    }
    std::fs::create_dir_all(root.join("nix/macro-box")).expect("image directory");
    std::fs::create_dir_all(root.join("packages/teammate")).expect("teammate directory");
    std::fs::write(
        root.join("packages/teammate/package.json"),
        r#"{"name":"@macro-inc/teammate","version":"0.2.0"}"#,
    )
    .expect("teammate package");
    std::fs::write(temp.path().join("kvm"), "").expect("kvm stand-in");
    let fixture = Fixture {
        nix_log: temp.path().join("nix.log"),
        temp,
        root,
        bin,
        bucket,
    };
    set_version(&fixture, version);
    stub(
        &fixture.bin,
        "curl",
        r#"url=${@: -1}
[[ $url =~ /compare/([0-9a-z]+)\.\.\.([0-9a-z]+)$ ]] || exit 2
base=${BASH_REMATCH[1]} head=${BASH_REMATCH[2]}
if [ -n "${STUB_NOT_ON_MAIN:-}" ] && [ "$head" = main ]; then status=diverged
elif [ "$base" = "$head" ]; then status=identical
else status=ahead; fi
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
  eval) [ "$*" = 'eval --raw .#macro-box-firecracker.drvPath' ] || exit 2
        echo eval >> "$STUB_NIX_LOG"; printf '%s' "$STUB_DRV" ;;
  build)
    while [ "$1" != --out-link ]; do shift; done
    out=$2; echo build >> "$STUB_NIX_LOG"; mkdir -p "$out"
    printf '%s' "$STUB_KERNEL" > "$out/vmlinux"
    printf 'rootfs' > "$out/rootfs.ext4"; printf 'console=ttyS0' > "$out/boot_args" ;;
  shell) while [ "$1" != -c ]; do shift; done; shift
         export PATH="$STUB_BIN:$PATH"; exec "$@" ;;
  *) exit 2 ;;
esac"#,
    );
    stub(&fixture.bin, "zstd", r#"printf 'compressed:'; cat"#);
    stub(
        &fixture.bin,
        "aws",
        r#"if [ "$1" = s3 ] && [ "$2" = cp ]; then
  [[ $5 =~ ^s3://[^/]+/(.*)$ ]] || exit 2
  mkdir -p "$(dirname "$STUB_BUCKET/${BASH_REMATCH[1]}")"; cp "$4" "$STUB_BUCKET/${BASH_REMATCH[1]}"; exit 0
fi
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
    if [ -n "${STUB_RACE_FILE:-}" ] && [ ! -e "$STUB_RACE_FILE.used" ] && [[ $key == firecracker-images/releases/* ]]; then
      touch "$STUB_RACE_FILE.used"; mkdir -p "$(dirname "$target")"; cp "$STUB_RACE_FILE" "$target"
    fi
    [ ! -f "$target" ] || { printf '\nAn error occurred (PreconditionFailed) when calling the PutObject operation (412): At least one of the pre-conditions you specified did not hold\n' >&2; exit 254; }
    mkdir -p "$(dirname "$target")"; cp "$body" "$target" ;;
  *) exit 3 ;;
esac"#,
    );
    fixture
}

fn set_version(fixture: &Fixture, version: &str) {
    std::fs::write(
        fixture.root.join("nix/macro-box/version.json"),
        format!(r#"{{"version":"{version}"}}"#),
    )
    .expect("version file");
}

/// Run the release script from `head`, built from `drv` with `kernel`.
fn run(
    fixture: &Fixture,
    head: &str,
    drv: &str,
    kernel: &str,
    extra: &[(&str, &str)],
) -> std::process::Output {
    std::fs::write(&fixture.nix_log, "").expect("clear nix log");
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/workflows/scripts/firecracker_image_release.sh");
    let mut command = std::process::Command::new("bash");
    command
        .args([
            "-c",
            "export PATH=\"$STUB_BIN:$PATH\"\nexec bash \"$STUB_SCRIPT\"",
        ])
        .current_dir(&fixture.root)
        .env_remove("BASH_ENV")
        .env("STUB_BIN", &fixture.bin)
        .env("STUB_SCRIPT", &script)
        .env("STUB_BUCKET", &fixture.bucket)
        .env("STUB_NIX_LOG", &fixture.nix_log)
        .env("STUB_HEAD", head)
        .env("STUB_DRV", drv)
        .env("STUB_KERNEL", kernel)
        .env("KVM_DEVICE", fixture.temp.path().join("kvm"))
        .env("GITHUB_REF", "refs/heads/main")
        .env("GITHUB_SHA", head)
        .env("GITHUB_REPOSITORY", "macro-inc/macro")
        .env("GITHUB_API_URL", "https://api.github.example")
        .env("GH_TOKEN", "test-token")
        .env("NIX_CACHE_URL", "s3://macro-nix-cache?region=us-east-1");
    for (name, value) in extra {
        command.env(name, value);
    }
    command.output().expect("run the release script")
}

fn printed(output: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn released(fixture: &Fixture, head: &str, drv: &str, kernel: &str) -> String {
    let output = run(fixture, head, drv, kernel, &[]);
    let text = printed(&output);
    assert!(output.status.success(), "{text}");
    text
}

fn releases(fixture: &Fixture) -> Vec<String> {
    let mut names: Vec<String> =
        std::fs::read_dir(fixture.bucket.join("firecracker-images/releases"))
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

fn json(fixture: &Fixture, key: &str) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(fixture.bucket.join(key)).expect("published object"))
        .expect("json")
}

fn builds(fixture: &Fixture) -> usize {
    std::fs::read_to_string(&fixture.nix_log)
        .expect("nix log")
        .lines()
        .filter(|line| *line == "build")
        .count()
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
fn the_first_release_takes_the_version_as_written_with_its_files_beside_it() {
    let fixture = fixture("1.0.0");
    let printed = released(&fixture, FIRST_SHA, FIRST_DRV, "kernel-1");
    assert!(printed.contains("Released guest image 1.0.0"), "{printed}");

    let record = json(&fixture, "firecracker-images/releases/1.0.0.json");
    assert_eq!(record["version"], "1.0.0");
    assert_eq!(record["sourceSha"], FIRST_SHA);
    assert_eq!(record["drvPath"], FIRST_DRV);
    assert_eq!(record["runtimeVersion"], "0.2.0");
    let kernel = sha256_hex(b"kernel-1");
    let vmlinux = record["files"]
        .as_array()
        .expect("files")
        .iter()
        .find(|file| file["name"] == "vmlinux")
        .expect("vmlinux");
    assert_eq!(vmlinux["sha256"], kernel.as_str());
    assert_eq!(vmlinux["bytes"], 8);
    assert_eq!(
        std::fs::read(fixture.bucket.join(format!(
            "firecracker-images/macro-box/1.0.0/{kernel}-vmlinux.zst"
        )))
        .expect("kernel file"),
        b"compressed:kernel-1"
    );
    // The image rollout's manifest, to pin a computer to it by hand.
    let manifest = json(&fixture, "firecracker-images/macro-box/1.0.0/files.json");
    assert_eq!(manifest["source_sha"], FIRST_SHA);
    assert_eq!(manifest["files"], record["files"]);
}

#[test]
fn an_unchanged_derivation_is_not_built_and_unchanged_files_are_not_released() {
    let fixture = fixture("1.0.0");
    released(&fixture, FIRST_SHA, FIRST_DRV, "kernel-1");

    let printed = released(&fixture, LATER_SHA, FIRST_DRV, "kernel-1");
    assert!(printed.contains("same derivation"), "{printed}");
    assert_eq!(builds(&fixture), 0);

    let printed = released(&fixture, LATER_SHA, LATER_DRV, "kernel-1");
    assert!(printed.contains("same files"), "{printed}");
    assert_eq!(builds(&fixture), 1);
    assert_eq!(releases(&fixture), vec!["1.0.0.json"]);
}

#[test]
fn a_changed_image_takes_the_next_patch_and_a_new_minor_starts_as_written() {
    let fixture = fixture("1.0.0");
    released(&fixture, FIRST_SHA, FIRST_DRV, "kernel-1");
    released(&fixture, LATER_SHA, LATER_DRV, "kernel-2");
    assert_eq!(releases(&fixture), vec!["1.0.0.json", "1.0.1.json"]);
    assert_eq!(
        json(&fixture, "firecracker-images/releases/1.0.1.json")["sourceSha"],
        LATER_SHA
    );

    set_version(&fixture, "1.1.0");
    released(
        &fixture,
        LATER_SHA,
        "/nix/store/cccccccc-macro-box-firecracker.drv",
        "kernel-3",
    );
    assert_eq!(
        releases(&fixture),
        vec!["1.0.0.json", "1.0.1.json", "1.1.0.json"]
    );
}

#[test]
fn a_patch_another_run_took_first_moves_this_release_to_the_next() {
    let fixture = fixture("1.0.0");
    let race = fixture.temp.path().join("race.json");
    std::fs::write(
        &race,
        format!(
            r#"{{"version":"1.0.0","sourceSha":"{FIRST_SHA}","drvPath":"{FIRST_DRV}","runtimeVersion":"0.2.0","files":[{{"name":"vmlinux","sha256":"{a}","bytes":1}},{{"name":"rootfs.ext4","sha256":"{a}","bytes":1}},{{"name":"boot_args","sha256":"{a}","bytes":1}}]}}"#,
            a = "a".repeat(64)
        ),
    )
    .expect("race record");

    let output = run(
        &fixture,
        LATER_SHA,
        LATER_DRV,
        "kernel-2",
        &[("STUB_RACE_FILE", race.to_str().expect("path"))],
    );

    let text = printed(&output);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("Patch 1.0.0 was taken"), "{text}");
    assert_eq!(releases(&fixture), vec!["1.0.0.json", "1.0.1.json"]);
    assert_eq!(
        json(&fixture, "firecracker-images/releases/1.0.1.json")["sourceSha"],
        LATER_SHA
    );
}

#[test]
fn only_mains_history_and_plain_versions_are_released() {
    let fixture = fixture("1.0.0");
    let output = run(
        &fixture,
        FIRST_SHA,
        FIRST_DRV,
        "kernel-1",
        &[("STUB_NOT_ON_MAIN", "1")],
    );
    assert!(!output.status.success());
    assert!(printed(&output).contains("is not on main"));

    for version in ["1.0", "1.0.0-rc.1", "01.0.0"] {
        set_version(&fixture, version);
        let output = run(&fixture, FIRST_SHA, FIRST_DRV, "kernel-1", &[]);
        assert!(!output.status.success(), "{version}");
        assert!(
            printed(&output).contains("must be major.minor.patch"),
            "{version}"
        );
    }
    assert!(releases(&fixture).is_empty());
}
