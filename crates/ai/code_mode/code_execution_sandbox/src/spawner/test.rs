use super::*;

fn args(items: &[&str]) -> Vec<OsString> {
    items.iter().map(OsString::from).collect()
}

#[test]
fn a_request_round_trips() {
    let bytes = encode(
        SLOT_BASE + 3,
        &args(&["--unshare-all", "--", "/sandbox/bin/init"]),
    );
    let (uid, argv) = decode(&bytes).expect("decodes");
    assert_eq!(uid, SLOT_BASE + 3);
    let argv: Vec<&str> = argv.iter().map(|arg| arg.to_str().unwrap()).collect();
    assert_eq!(argv, ["--unshare-all", "--", "/sandbox/bin/init"]);
}

/// The spawner gives a sandbox a slot's uid and nothing else: not root, not
/// the service's own, not past the slots.
#[test]
fn only_a_slots_uid_is_spawned() {
    for uid in [0, 10001, SLOT_BASE - 1, SLOT_BASE + SLOTS, u32::MAX] {
        assert!(decode(&encode(uid, &args(&["x"]))).is_err(), "{uid}");
    }
    assert!(decode(&encode(SLOT_BASE, &args(&["x"]))).is_ok());
    assert!(decode(&encode(SLOT_BASE + SLOTS - 1, &args(&["x"]))).is_ok());
}

#[test]
fn malformed_requests_are_refused() {
    assert!(decode(&[]).is_err(), "no uid");
    let mut unterminated = SLOT_BASE.to_le_bytes().to_vec();
    unterminated.extend_from_slice(b"--x");
    assert!(decode(&unterminated).is_err(), "no final NUL");
    let mut huge = encode(SLOT_BASE, &args(&["x"]));
    huge.resize(MAX_REQUEST + 1, b'a');
    assert!(decode(&huge).is_err(), "too large");
}

/// The one file the spawner's child writes with its capabilities is a
/// sandbox cgroup's `cgroup.procs`.
#[test]
fn only_a_sandbox_cgroups_procs_is_written() {
    assert!(is_sandbox_procs(
        b"/sys/fs/cgroup/sandboxes/sb-0193c2a1-7b2e-7c1d-9a4b-2f6e1d0c3b5a/cgroup.procs"
    ));
    for link in [
        "/sys/fs/cgroup/cgroup.procs",
        "/sys/fs/cgroup/sandboxes/cgroup.procs",
        "/sys/fs/cgroup/service/cgroup.procs",
        "/sys/fs/cgroup/sandboxes/sb-/cgroup.procs",
        "/sys/fs/cgroup/sandboxes/sb-1/../../cgroup.procs",
        "/sys/fs/cgroup/sandboxes/sb-1/memory.max",
        "/proc/123/uid_map",
    ] {
        assert!(!is_sandbox_procs(link.as_bytes()), "{link}");
    }
}
