//! The service holds no capability and can't escalate; the spawner, PID 1
//! and the only process with one, is out of its reach. Run inside the
//! service's container, under its entrypoint (the spawner starts the test
//! binary as it starts the service), with `just code-sandbox-test`; ignored
//! elsewhere.

use code_execution_sandbox::confine::{escalation_probe, open_steps};

/// `/proc/<pid>/status`'s `key` line, as hex capabilities.
fn capabilities(pid: &str, key: &str) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).expect("status");
    let hex = status
        .lines()
        .find_map(|line| line.strip_prefix(key))
        .expect("the capability line")
        .trim()
        .to_owned();
    u64::from_str_radix(&hex, 16).expect("hex")
}

/// Every step of the probe fails, the id-map ones included: with no
/// capability, a user namespace of the service's own may map only its own
/// ids, never host root, root's group or another sandbox's uid.
#[test]
#[ignore = "needs the service's container (`just code-sandbox-test`)"]
fn the_service_holds_no_capability_and_cannot_escalate() {
    for key in ["CapEff:", "CapPrm:", "CapInh:", "CapAmb:"] {
        assert_eq!(capabilities("self", key), 0, "{key}");
    }
    let report = escalation_probe();
    eprintln!("probe: {report:?}");
    assert!(open_steps(&report).is_empty(), "{report:?}");
}

/// The spawner is PID 1, holds only CAP_SETUID and CAP_SETGID, and the
/// service (the same uid) can't trace it or read its memory.
#[test]
#[ignore = "needs the service's container (`just code-sandbox-test`)"]
fn the_spawner_is_out_of_the_services_reach() {
    let setuid_setgid = (1 << 6) | (1 << 7);
    assert_eq!(capabilities("1", "CapEff:"), setuid_setgid);
    // SAFETY: PTRACE_ATTACH with integer arguments; it must fail.
    let attached = unsafe {
        libc::ptrace(
            libc::PTRACE_ATTACH,
            1,
            std::ptr::null_mut::<libc::c_void>(),
            std::ptr::null_mut::<libc::c_void>(),
        )
    };
    assert_eq!(attached, -1, "the service could ptrace the spawner");
    assert!(
        std::fs::File::open("/proc/1/mem").is_err(),
        "the service could read the spawner's memory"
    );
}
