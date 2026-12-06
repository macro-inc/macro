use super::*;

const DIGEST_A: &str = "4f5c7d69c7fc685164701f4ec0a0b9b1768430a64f5c7d69c7fc685164701f4e";
const DIGEST_B: &str = "9a1b2c3d4e5f60718293a4b5c6d7e8f9012345679a1b2c3d4e5f607182930000";

fn version(text: &str) -> Version {
    Version::parse(text).expect("version")
}

#[test]
fn a_release_is_laid_out_as_the_workflow_lays_it_out() {
    let source = &DIGEST_A[..40];
    assert_eq!(
        Layout::new(source, &version("2.3.4")),
        Layout {
            archive: format!("agent-runtime-bundles/{source}/runtime.tar.zst"),
            manifest: format!("agent-runtime-bundles/{source}/manifest.json"),
            contract: "agent-runtime-bundles/contracts/2.json".to_owned(),
            release: "agent-runtime-bundles/releases/2.3.4.json".to_owned(),
        }
    );
}

#[test]
fn the_first_release_of_a_minor_is_the_package_version() {
    assert_eq!(
        next_release(&version("0.4.2"), None, DIGEST_A),
        Release::New(version("0.4.2"))
    );
}

#[test]
fn the_same_archive_is_the_newest_release_again() {
    assert_eq!(
        next_release(
            &version("0.4.0"),
            Some((&version("0.4.7"), DIGEST_A)),
            DIGEST_A
        ),
        Release::Existing(version("0.4.7"))
    );
}

#[test]
fn another_archive_is_the_next_patch() {
    assert_eq!(
        next_release(
            &version("0.4.0"),
            Some((&version("0.4.7"), DIGEST_A)),
            DIGEST_B
        ),
        Release::New(version("0.4.8"))
    );
}

#[test]
fn the_newest_release_is_of_the_package_minor() {
    let released = released_versions([
        "agent-runtime-bundles/releases/0.4.1.json",
        "agent-runtime-bundles/releases/0.4.10.json",
        "agent-runtime-bundles/releases/0.4.9.json",
        "agent-runtime-bundles/releases/0.5.0.json",
        "agent-runtime-bundles/releases/1.0.0.json",
    ]);
    assert_eq!(
        newest_of_minor(&version("0.4.0"), &released),
        Some(version("0.4.10"))
    );
    assert_eq!(newest_of_minor(&version("0.6.0"), &released), None);
}

#[test]
fn keys_that_name_no_release_are_skipped() {
    assert_eq!(
        released_versions([
            "agent-runtime-bundles/releases/notes.txt",
            "agent-runtime-bundles/releases/1.0.0-rc.1.json",
            "agent-runtime-bundles/releases/1.0.0+build.json",
            "agent-runtime-bundles/releases/latest.json",
            "agent-runtime-bundles/releases/1.2.3.json",
        ]),
        vec![version("1.2.3")]
    );
}

#[test]
fn nix_build_json_names_both_halves_in_order() {
    let printed = r#"[{"drvPath":"/nix/store/aaaa-base.drv","outputs":{"out":"/nix/store/bbbb-base"}},{"drvPath":"/nix/store/cccc-sources.drv","outputs":{"out":"/nix/store/dddd-sources"}}]"#;
    assert_eq!(
        built_outputs(printed).expect("paths"),
        [
            "/nix/store/bbbb-base".to_owned(),
            "/nix/store/dddd-sources".to_owned()
        ]
    );
    assert!(built_outputs::<2>("[]").is_err());
}

/// Write `files` (path, contents) under `root`, then make it read-only as
/// the store is.
fn store_dir(root: &Path, files: &[(&str, &str)]) {
    for (path, contents) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(path, contents).expect("file");
    }
    assert!(
        Command::new("chmod")
            .args(["-R", "a+rX,a-w"])
            .arg(root)
            .status()
            .expect("chmod")
            .success()
    );
}

/// Every path under `root` with its mode and contents.
fn listing(root: &Path) -> Vec<String> {
    let output = Command::new("find")
        .arg(".")
        .args(["-printf", "%m %p\n"])
        .current_dir(root)
        .output()
        .expect("find");
    let mut lines: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| {
            let path = root.join(line.split_once(' ').expect("mode").1);
            match std::fs::read_to_string(&path) {
                Ok(contents) => format!("{line} {contents}"),
                Err(_) => line.to_owned(),
            }
        })
        .collect();
    lines.sort();
    lines
}

fn assemble(base: &Path, sources: &Path, tree: &Path) {
    let output = Command::new("bash")
        .args(["-c", &format!("set -euo pipefail\n{ASSEMBLE}"), "assemble"])
        .args([base, sources, tree])
        .output()
        .expect("bash");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn the_sources_are_laid_over_the_base_as_the_derivation_lays_them() {
    let temp = tempfile::tempdir().expect("temp");
    let base = temp.path().join("base");
    let first = temp.path().join("first");
    let second = temp.path().join("second");
    let tree = temp.path().join("tree");
    store_dir(
        &base,
        &[
            ("node_modules/left-pad/index.js", "pad"),
            ("node_modules/@macro-inc/sdk/package.json", "sdk"),
        ],
    );
    store_dir(
        &first,
        &[
            ("bun.lock", "lock"),
            ("node_modules/@macro-inc/teammate/a.ts", "a"),
            ("node_modules/@macro-inc/teammate/old.ts", "old"),
        ],
    );
    store_dir(
        &second,
        &[
            ("bun.lock", "lock 2"),
            ("node_modules/@macro-inc/teammate/a.ts", "a 2"),
        ],
    );
    assemble(&base, &first, &tree);
    assemble(&base, &second, &tree);
    assert_eq!(
        listing(&tree),
        vec![
            "444 ./bun.lock lock 2",
            "444 ./node_modules/@macro-inc/sdk/package.json sdk",
            "444 ./node_modules/@macro-inc/teammate/a.ts a 2",
            "444 ./node_modules/left-pad/index.js pad",
            "555 .",
            "555 ./node_modules",
            "555 ./node_modules/@macro-inc",
            "555 ./node_modules/@macro-inc/sdk",
            "555 ./node_modules/@macro-inc/teammate",
            "555 ./node_modules/left-pad",
        ]
    );
    assert!(
        Command::new("chmod")
            .args(["-R", "u+w"])
            .arg(temp.path())
            .status()
            .expect("chmod")
            .success()
    );
}

#[test]
fn a_new_stack_gets_a_default_channel_following_the_newest_release() {
    let sql = channel_sql(3);
    assert!(sql.contains("SELECT 'local', 3, true, true"), "{sql}");
    assert!(
        sql.contains("WHERE NOT EXISTS (SELECT 1 FROM release_channel WHERE is_default)"),
        "{sql}"
    );
}

#[test]
fn the_default_channel_is_described_for_the_release_major() {
    assert_eq!(
        describe_channel("local|0|true|false", 0),
        "default channel `local` rolls it to running teammates"
    );
    assert!(
        describe_channel("local|0|true|false", 1)
            .starts_with("WARNING: default channel `local` tracks major 0")
    );
    assert!(describe_channel("local|0|true|true", 0).contains("is paused"));
    assert!(describe_channel("local|0|false|false", 0).contains("does not follow"));
    assert!(describe_channel("", 0).starts_with("WARNING: no default release channel"));
}
