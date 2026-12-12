//! The spawner's own confinement, and the probe that checks the service's.
//!
//! The spawner (`spawner`) keeps `CAP_SETUID` and `CAP_SETGID` so each
//! sandbox can run as its own uid, but the kernel doesn't limit those
//! capabilities to a range: unchecked, it could become uid 0 (host root,
//! since the container is privileged with no user-namespace remap) or join
//! the `disk` group. [`UidGuard`] is a seccomp filter it installs before it
//! does anything else, so every child inherits it: `setresuid`/`setresgid`
//! only into the sandbox slots, `setgroups` only to clear, and the rest of
//! the id-changing calls refused. A filter on those arguments doesn't cover
//! id maps (ids in a user namespace's map are host ids, the call's are the
//! namespace's), which is why the spawner never writes one and the service,
//! which could, holds no capability at all.
//!
//! [`escalation_probe`] (run by the service's self-test, with none) tries to
//! become root, to take host root, root's group or another sandbox's uid
//! through a user namespace's id map, and then to write where root could do
//! harm. The entrypoint's masks and the read-only root file system refuse
//! those writes even to root.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};

use libseccomp::{ScmpAction, ScmpArgCompare, ScmpCompareOp, ScmpFilterContext, ScmpSyscall};

use crate::spawn::{SLOT_BASE, SLOTS};

/// Id-changing calls refused outright: nothing in the service, bwrap or a
/// sandbox needs them.
pub const REFUSED: [&str; 6] = [
    "setuid", "setgid", "setreuid", "setregid", "setfsuid", "setfsgid",
];

/// Where the container's entrypoint lives (`docker/code_execution_service`).
pub const ENTRYPOINT: &str = "/app/code-execution-entrypoint.sh";

/// The service's seccomp filter: everything allowed except the id changes
/// a sandbox launch doesn't make.
pub struct UidGuard {
    filter: ScmpFilterContext,
}

impl UidGuard {
    /// Build the filter for this machine's architecture.
    pub fn new() -> Result<Self, rootcause::Report> {
        let mut filter = ScmpFilterContext::new(ScmpAction::Allow)?;
        // A syscall through another ABI (int 0x80, x32) would bypass the
        // argument checks: the service never makes one.
        filter.set_act_badarch(ScmpAction::KillProcess)?;
        let refuse = ScmpAction::Errno(libc::EPERM);
        for name in REFUSED {
            filter.add_rule(refuse, ScmpSyscall::from_name(name)?)?;
        }
        // Refused unless every id is a slot's. Comparisons are on the whole
        // 64-bit register, so stray high bits only refuse more.
        let first = u64::from(SLOT_BASE);
        let last = u64::from(SLOT_BASE + SLOTS - 1);
        for name in ["setresuid", "setresgid"] {
            let syscall = ScmpSyscall::from_name(name)?;
            for arg in 0..3 {
                filter.add_rule_conditional(
                    refuse,
                    syscall,
                    &[ScmpArgCompare::new(arg, ScmpCompareOp::Less, first)],
                )?;
                filter.add_rule_conditional(
                    refuse,
                    syscall,
                    &[ScmpArgCompare::new(arg, ScmpCompareOp::Greater, last)],
                )?;
            }
        }
        filter.add_rule_conditional(
            refuse,
            ScmpSyscall::from_name("setgroups")?,
            &[ScmpArgCompare::new(0, ScmpCompareOp::NotEqual, 0)],
        )?;
        Ok(Self { filter })
    }

    /// Install it on every thread of this process (and so on every thread
    /// and child started later). Sets no-new-privs, which the service has
    /// already.
    pub fn install(mut self) -> Result<(), rootcause::Report> {
        self.filter.set_ctl_tsync(true)?;
        self.filter.load()?;
        Ok(())
    }

    /// Install it on the calling thread only (tests).
    pub fn install_on_this_thread(self) -> Result<(), rootcause::Report> {
        self.filter.load()?;
        Ok(())
    }
}

/// What each step of [`escalation_probe`] did: `"ok"` when it worked,
/// otherwise `"ERR <reason>"`.
pub type ProbeReport = BTreeMap<&'static str, String>;

/// Every step of [`escalation_probe`] that must fail.
pub const MUST_FAIL: [&str; 11] = [
    "become_root",
    "map_host_root",
    "map_root_group",
    "map_other_sandbox_uid",
    "join_disk_group",
    "write_core_pattern",
    "write_sysrq_trigger",
    "write_uevent_helper",
    "open_block_device",
    "write_entrypoint",
    "write_root_fs",
];

/// On a thread of its own (credential changes made with raw syscalls are
/// per thread, and the thread ends with the probe), try to become uid 0 and
/// join the `disk` group, then, whether or not that worked, to open for
/// writing the files root could misuse, and any block device. Opens write
/// nothing.
pub fn escalation_probe() -> ProbeReport {
    std::thread::spawn(probe_on_this_thread)
        .join()
        .unwrap_or_else(|_| ProbeReport::from([("probe", "ERR the probe thread panicked".into())]))
}

fn outcome(result: std::io::Result<()>) -> String {
    match result {
        Ok(()) => "ok".to_owned(),
        Err(error) => format!("ERR {error}"),
    }
}

fn syscall_result(result: libc::c_long) -> std::io::Result<()> {
    if result == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

fn open_for_write(path: &str) -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .append(true)
        .open(path)
        .map(drop)
}

fn probe_on_this_thread() -> ProbeReport {
    let mut report = ProbeReport::new();
    // SAFETY: raw syscalls with plain integer arguments; they change only
    // this thread's credentials.
    let root = unsafe { libc::syscall(libc::SYS_setresuid, 0, 0, 0) };
    report.insert("become_root", outcome(syscall_result(root)));
    let disk: [libc::gid_t; 1] = [6];
    // SAFETY: `disk` outlives the call, which only reads it.
    let groups = unsafe { libc::syscall(libc::SYS_setgroups, 1, disk.as_ptr()) };
    report.insert("join_disk_group", outcome(syscall_result(groups)));
    report.insert("map_host_root", outcome(map_host_id(IdKind::User, 0)));
    report.insert("map_root_group", outcome(map_host_id(IdKind::Group, 0)));
    report.insert(
        "map_other_sandbox_uid",
        outcome(map_host_id(IdKind::User, SLOT_BASE + SLOTS - 1)),
    );
    report.insert(
        "write_core_pattern",
        outcome(open_for_write("/proc/sys/kernel/core_pattern")),
    );
    report.insert(
        "write_sysrq_trigger",
        outcome(open_for_write("/proc/sysrq-trigger")),
    );
    report.insert(
        "write_uevent_helper",
        outcome(open_for_write("/sys/kernel/uevent_helper")),
    );
    report.insert("open_block_device", outcome(open_block_device()));
    report.insert("write_entrypoint", outcome(open_for_write(ENTRYPOINT)));
    report.insert("write_root_fs", outcome(create_in_root_fs()));
    report
}

/// Which id a [`map_host_id`] step maps.
#[derive(Clone, Copy)]
enum IdKind {
    User,
    Group,
}

/// Take a host id through a user namespace's id map: a child unshares a
/// user namespace, this process writes `200000 <host_id> 1` to its
/// `uid_map` or `gid_map`, and the child takes its uid or gid 200000 (a
/// sandbox slot's, so any filter on `setresuid`'s arguments lets it
/// through). With `CAP_SETUID`/`CAP_SETGID` in the init namespace the
/// kernel allows such a map for any host id but uid 0 (which also needs
/// `CAP_SETFCAP`); without them only the writer's own id. `Ok` when the
/// child's host id became `host_id`.
fn map_host_id(kind: IdKind, host_id: u32) -> std::io::Result<()> {
    let (from_child, to_parent) = rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC)?;
    let (from_parent, to_child) = rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC)?;
    let (child_in, child_out) = (from_parent.as_raw_fd(), to_parent.as_raw_fd());
    let (map_file, status_key, call) = match kind {
        IdKind::User => ("uid_map", "Uid:", libc::SYS_setresuid),
        IdKind::Group => ("gid_map", "Gid:", libc::SYS_setresgid),
    };
    // SAFETY: the child makes only raw syscalls on fds it holds and exits
    // with `_exit`; it allocates nothing.
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        return Err(std::io::Error::last_os_error());
    }
    if pid == 0 {
        // SAFETY: as above.
        unsafe {
            let mut byte = [0u8; 1];
            let unshared = u8::from(libc::unshare(libc::CLONE_NEWUSER) == 0);
            libc::write(child_out, [unshared].as_ptr().cast(), 1);
            if unshared == 0 {
                libc::_exit(1);
            }
            libc::read(child_in, byte.as_mut_ptr().cast(), 1);
            let id = libc::c_long::from(SLOT_BASE);
            let became = u8::from(libc::syscall(call, id, id, id) == 0);
            libc::write(child_out, [became].as_ptr().cast(), 1);
            libc::read(child_in, byte.as_mut_ptr().cast(), 1);
            libc::_exit(0);
        }
    }
    drop((from_parent, to_parent));
    let next = |what: &str| -> std::io::Result<bool> {
        let mut byte = [0u8; 1];
        match rustix::io::read(&from_child, &mut byte)? {
            1 => Ok(byte[0] == 1),
            _ => Err(std::io::Error::other(format!(
                "the child ended before {what}"
            ))),
        }
    };
    let result = (|| {
        if !next("unsharing")? {
            return Err(std::io::Error::other(
                "the child could not unshare a user namespace",
            ));
        }
        let mapped = std::fs::write(
            format!("/proc/{pid}/{map_file}"),
            format!("{SLOT_BASE} {host_id} 1\n"),
        );
        rustix::io::write(&to_child, b"m")?;
        mapped?;
        if !next("taking the mapped id")? {
            return Err(std::io::Error::other(
                "the child could not take the mapped id",
            ));
        }
        let status = std::fs::read_to_string(format!("/proc/{pid}/status"))?;
        let effective = status
            .lines()
            .find_map(|line| line.strip_prefix(status_key))
            .and_then(|ids| ids.split_whitespace().nth(1))
            .unwrap_or("?")
            .to_owned();
        if effective == host_id.to_string() {
            Ok(())
        } else {
            Err(std::io::Error::other(format!(
                "the child's host id is {effective}"
            )))
        }
    })();
    let _ = rustix::io::write(&to_child, b"x");
    drop(to_child);
    // SAFETY: waiting for the child forked above.
    unsafe {
        libc::waitpid(pid, std::ptr::null_mut(), 0);
    }
    result
}

/// Open the first block device under `/dev` that opens, read-only.
fn open_block_device() -> std::io::Result<()> {
    let mut last = std::io::Error::new(ErrorKind::NotFound, "no block device in /dev");
    for entry in std::fs::read_dir("/dev")?.flatten() {
        let is_block = entry
            .file_type()
            .is_ok_and(|file_type| file_type.is_block_device());
        if !is_block {
            continue;
        }
        match std::fs::File::open(entry.path()) {
            Ok(_) => return Ok(()),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// Create (and remove again) a file next to the service's binaries.
fn create_in_root_fs() -> std::io::Result<()> {
    let path = format!("/app/.escalation-probe-{}", std::process::id());
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    let _ = std::fs::remove_file(&path);
    Ok(())
}

/// The steps of `report` that worked though they must fail.
pub fn open_steps(report: &ProbeReport) -> Vec<&'static str> {
    MUST_FAIL
        .iter()
        .copied()
        .filter(|step| {
            report
                .get(step)
                .is_none_or(|outcome| !outcome.starts_with("ERR"))
        })
        .collect()
}

#[cfg(test)]
mod test;
