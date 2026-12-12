use super::*;
use sha2::Digest;
use std::os::unix::process::CommandExt;

#[test]
fn vendored_profile_is_the_pinned_one() {
    let digest = sha2::Sha256::digest(DOCKER_DEFAULT.as_bytes());
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(hex, DOCKER_DEFAULT_SHA256);
    let readme = include_str!("../../seccomp/README.md");
    assert!(
        readme.contains(DOCKER_DEFAULT_SHA256),
        "seccomp/README.md names the hash"
    );
}

#[test]
fn kernel_versions_parse() {
    assert_eq!(
        kernel_version("6.12.40-63.114.amzn2023.x86_64"),
        Some((6, 12))
    );
    assert_eq!(kernel_version("4.8"), Some((4, 8)));
    assert_eq!(kernel_version("six"), None);
}

#[test]
fn capability_rules_never_apply() {
    let target = Target {
        arch: "amd64",
        kernel: (6, 12),
    };
    let admin = Condition {
        caps: vec!["CAP_SYS_ADMIN".into()],
        ..Condition::default()
    };
    assert!(!admin.included(&target));
    assert!(!admin.excluded(&target));
    let other_arch = Condition {
        arches: vec!["s390x".into()],
        ..Condition::default()
    };
    assert!(!other_arch.included(&target));
    assert!(!other_arch.excluded(&target));
    let new_kernel = Condition {
        min_kernel: Some("7.1".into()),
        ..Condition::default()
    };
    assert!(!new_kernel.included(&target));
}

#[test]
fn unsupported_actions_fail_compilation() {
    let profile = r#"{"defaultAction":"SCMP_ACT_ERRNO","archMap":[],"syscalls":[
        {"names":["getpid"],"action":"SCMP_ACT_NOTIFY"}]}"#;
    let target = Target {
        arch: "amd64",
        kernel: (6, 12),
    };
    assert!(compile_profile(profile, &target).is_err());
    let allow_all = r#"{"defaultAction":"SCMP_ACT_ALLOW","archMap":[],"syscalls":[]}"#;
    assert!(compile_profile(allow_all, &target).is_err());
}

/// Probes run in a child under the filter. Each failed expectation sets one
/// bit of the child's answer, which comes back as the spawn's error.
const PROBE_BASE: i32 = 0x4000;

fn errno() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

#[test]
fn compiled_filter_refuses_what_a_sandbox_must_not_do() {
    let filter = compile().expect("the vendored profile compiles");
    let bpf = filter.bpf().to_vec();
    assert_eq!(bpf.len() % 8, 0, "whole sock_filter records");
    let len = u16::try_from(bpf.len() / 8).expect("a short program");
    let mut command = std::process::Command::new("/proc/self/exe");
    // SAFETY: the closure makes raw syscalls only, which are
    // async-signal-safe, and touches no lock or allocation.
    unsafe {
        command.pre_exec(move || {
            let program = libc::sock_fprog {
                len,
                filter: bpf.as_ptr().cast_mut().cast(),
            };
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0
                || libc::prctl(
                    libc::PR_SET_SECCOMP,
                    libc::SECCOMP_MODE_FILTER,
                    &program as *const libc::sock_fprog,
                ) != 0
            {
                return Err(std::io::Error::from_raw_os_error(PROBE_BASE - 1));
            }
            let mut failed = 0;
            let mut expect = |bit: u32, result: libc::c_long, want: i32| {
                if result != -1 || errno() != want {
                    failed |= 1 << bit;
                }
            };
            expect(
                0,
                libc::syscall(libc::SYS_unshare, libc::CLONE_NEWUSER),
                libc::EPERM,
            );
            expect(
                1,
                libc::syscall(
                    libc::SYS_clone,
                    libc::CLONE_NEWNET | libc::SIGCHLD,
                    0,
                    0,
                    0,
                    0,
                ),
                libc::EPERM,
            );
            expect(
                2,
                libc::syscall(libc::SYS_ptrace, libc::PTRACE_TRACEME, 0, 0, 0),
                libc::EPERM,
            );
            expect(
                3,
                libc::syscall(libc::SYS_mount, 0, 0, 0, 0, 0),
                libc::EPERM,
            );
            expect(
                4,
                libc::syscall(libc::SYS_io_uring_setup, 1, 0),
                libc::EPERM,
            );
            expect(
                5,
                libc::syscall(libc::SYS_keyctl, 0, 0, 0, 0, 0),
                libc::EPERM,
            );
            expect(6, libc::syscall(libc::SYS_bpf, 0, 0, 0), libc::EPERM);
            expect(7, libc::syscall(libc::SYS_clone3, 0, 0), libc::ENOSYS);
            expect(8, libc::syscall(libc::SYS_setns, -1, 0), libc::EPERM);
            expect(
                9,
                libc::syscall(libc::SYS_personality, 0xffff_ffff_u64),
                libc::EPERM,
            );
            // What a program needs still works.
            if libc::syscall(libc::SYS_getpid) <= 0 {
                failed |= 1 << 10;
            }
            Err(std::io::Error::from_raw_os_error(PROBE_BASE + failed))
        });
    }
    let answer = command.spawn().expect_err("the probe never execs");
    assert_eq!(
        answer.raw_os_error(),
        Some(PROBE_BASE),
        "probes that failed: {:#b}",
        answer.raw_os_error().unwrap_or(0) - PROBE_BASE
    );
}
