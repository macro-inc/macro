use super::*;

#[test]
fn file_names_are_single_safe_components() {
    for good in [
        "main.ts",
        "module_config.json",
        "step_0.ts",
        "context.global.ts",
        "imports.json",
        "a-b.ts",
    ] {
        assert!(valid_file_name(good), "{good}");
    }
    for bad in [
        "",
        ".main.ts",
        "../main.ts",
        "a/b.ts",
        "/etc/passwd",
        "main ts",
        "-x",
        "é.ts",
    ] {
        assert!(!valid_file_name(bad), "{bad}");
    }
}

#[test]
fn relays_name_a_port_and_an_egress_socket() {
    assert_eq!(
        parse_relay("18080=/sandbox/egress/sdk.sock"),
        Ok((18080, PathBuf::from("/sandbox/egress/sdk.sock")))
    );
    assert!(parse_relay("18080=/tmp/x.sock").is_err());
    assert!(parse_relay("port=/sandbox/egress/sdk.sock").is_err());
}

#[test]
fn files_are_written_once_and_never_outside() {
    let dir = tempfile::tempdir().expect("tempdir");
    let files = BTreeMap::from([("main.ts".to_owned(), "export {}".to_owned())]);
    write_files(dir.path(), &files).expect("written");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("main.ts")).expect("read"),
        "export {}"
    );
    assert!(write_files(dir.path(), &files).is_err(), "never overwrites");
    let escape = BTreeMap::from([("../x.ts".to_owned(), String::new())]);
    assert!(write_files(dir.path(), &escape).is_err());
}

#[test]
fn status_lines_are_stable() {
    assert_eq!(
        serde_json::to_string(&Status::Ready { landlock_abi: 6 }).expect("json"),
        r#"{"ready":{"landlock_abi":6}}"#
    );
    assert_eq!(
        serde_json::to_string(&Status::Exit {
            status: ExitStatus::Signal(9),
            scratch_bytes: 4096
        })
        .expect("json"),
        r#"{"exit":{"status":{"signal":9},"scratch_bytes":4096}}"#
    );
}

#[test]
fn seeding_copies_files_and_directories_within_a_budget() {
    let template = tempfile::tempdir().expect("tempdir");
    let cache = tempfile::tempdir().expect("tempdir");
    std::fs::write(template.path().join("check_cache_v2"), b"abc").expect("write");
    std::fs::create_dir(template.path().join("npm")).expect("mkdir");
    std::fs::write(template.path().join("npm/registry.json"), b"{}").expect("write");
    std::os::unix::fs::symlink("/etc/passwd", template.path().join("link")).expect("symlink");
    let mut budget = 100;
    seed(template.path(), cache.path(), 0, &mut budget).expect("seeded");
    assert_eq!(
        std::fs::read(cache.path().join("check_cache_v2")).expect("read"),
        b"abc"
    );
    assert_eq!(
        std::fs::read(cache.path().join("npm/registry.json")).expect("read"),
        b"{}"
    );
    assert!(!cache.path().join("link").exists(), "symlinks are skipped");
    assert_eq!(budget, 95);

    let over = tempfile::tempdir().expect("tempdir");
    let mut small = 4;
    assert!(seed(template.path(), over.path(), 0, &mut small).is_err());
}
