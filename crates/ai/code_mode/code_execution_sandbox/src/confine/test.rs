use super::*;

fn errno(result: libc::c_long) -> Option<i32> {
    (result != 0).then(|| std::io::Error::last_os_error().raw_os_error().unwrap_or(0))
}

/// Calls the kernel allows any process (its own ids) are refused, on a
/// thread of their own so the filter goes with it.
#[test]
fn the_guard_refuses_id_changes_outside_the_slots() {
    std::thread::spawn(|| {
        UidGuard::new()
            .expect("filter")
            .install_on_this_thread()
            .expect("load");
        // SAFETY: plain id syscalls on this thread.
        let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
        // SAFETY: as above.
        unsafe {
            assert_eq!(
                errno(libc::syscall(libc::SYS_setresuid, uid, uid, uid)),
                Some(libc::EPERM)
            );
            assert_eq!(
                errno(libc::syscall(libc::SYS_setresgid, gid, gid, gid)),
                Some(libc::EPERM)
            );
            assert_eq!(
                errno(libc::syscall(libc::SYS_setuid, uid)),
                Some(libc::EPERM)
            );
            assert_eq!(
                errno(libc::syscall(libc::SYS_setgid, gid)),
                Some(libc::EPERM)
            );
            assert_eq!(
                errno(libc::syscall(libc::SYS_setreuid, uid, uid)),
                Some(libc::EPERM)
            );
            assert_eq!(
                errno(libc::syscall(libc::SYS_setfsuid, uid)),
                Some(libc::EPERM)
            );
            // Reads are untouched.
            assert_eq!(libc::getuid(), uid);
        }
    })
    .join()
    .expect("probe thread");
}

#[test]
fn a_step_that_worked_is_open() {
    let mut report: ProbeReport = MUST_FAIL
        .iter()
        .map(|step| (*step, "ERR Permission denied".to_owned()))
        .collect();
    assert!(open_steps(&report).is_empty());
    report.insert("write_core_pattern", "ok".to_owned());
    report.remove("open_block_device");
    assert_eq!(
        open_steps(&report),
        ["write_core_pattern", "open_block_device"]
    );
}
