//! Running a command in its own systemd scope, and reading that scope's
//! cgroup when it is done.
//!
//! With a user systemd (Linux desktops and devboxes), mj re-runs itself as
//! `systemd-run --user --scope ... -- mj <same args>`. The scope gives the
//! command a cgroup of its own, with no CPU or memory limits, whose
//! `memory.peak`, `cpu.stat`, `io.stat` and pressure files cover every process
//! the command starts. The inner mj reads them just before it exits, because
//! the scope disappears with its last process. The unit name
//! (`mj-<key>-<id>.scope`) is what joins a run to profiles labelled by cgroup.
//!
//! The inner mj writes one byte to a pipe the outer one holds, so the outer
//! one can tell "systemd-run could not start the scope" (no byte; it then runs
//! the command itself) from "the command ran and failed" (pass its status on).

use std::ffi::OsString;
use std::io::{PipeReader, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::path::Path;
use std::process::Command;

use crate::host::Pressure;
use crate::key::Key;
use crate::parsers;
use crate::run;

/// Environment variable holding the pipe fd the inner mj signals on.
pub const READY_FD_ENV: &str = "MJ_SCOPE_READY_FD";
/// Environment variable holding the scope's unit name, for the inner mj.
pub const UNIT_ENV: &str = "MJ_SCOPE_UNIT";

const CGROUP_ROOT: &str = "/sys/fs/cgroup";

/// Whether this machine can give a command its own user scope: cgroup v2,
/// a user systemd bus and `systemd-run` on the PATH.
pub fn is_available(env: impl Fn(&str) -> Option<String>) -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    if !Path::new(CGROUP_ROOT).join("cgroup.controllers").exists() {
        return false;
    }

    let has_user_bus = env("DBUS_SESSION_BUS_ADDRESS").is_some()
        || env("XDG_RUNTIME_DIR")
            .is_some_and(|directory| Path::new(&directory).join("bus").exists());
    has_user_bus && find_on_path(&env, "systemd-run")
}

/// The cgroup of the user's systemd instance is named `user@<uid>.service`.
pub const USER_INSTANCE_PREFIX: &str = "user@";

/// Limit files that, set on an enclosing cgroup, a new scope would escape.
const LIMIT_FILES: [&str; 3] = ["memory.max", "memory.high", "cpu.max"];

/// The first CPU or memory limit on this process's cgroup or the cgroups
/// above it, up to the user's systemd instance, e.g.
/// `.../app.slice/run-x.scope memory.max=4294967296`.
///
/// A scope started by `systemd-run --user` lands in `app.slice`, outside the
/// caller's cgroup, so it would drop such a limit (a build capped with
/// `systemd-run -p MemoryMax=...`). mj runs the command plainly then.
pub fn enclosing_limit(cgroup: &str) -> Option<String> {
    let user_instance = Path::new(cgroup).ancestors().find(|directory| {
        directory
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(USER_INSTANCE_PREFIX))
    })?;

    Path::new(cgroup)
        .ancestors()
        .take_while(|directory| *directory != user_instance)
        .find_map(|directory| {
            LIMIT_FILES.iter().find_map(|file| {
                let value = std::fs::read_to_string(directory.join(file)).ok()?;
                let value = value.trim();
                let unlimited = value == "max" || value.starts_with("max ");
                (!unlimited).then(|| format!("{} {file}={value}", directory.display()))
            })
        })
}

fn find_on_path(env: &impl Fn(&str) -> Option<String>, program: &str) -> bool {
    env("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|directory| directory.join(program).is_file())
    })
}

/// `mj-<key>-<id>`: systemd unit names allow `[A-Za-z0-9:_.-]`, which keys
/// already are.
pub fn unit_name(key: &Key, id: &str) -> String {
    format!("mj-{key}-{id}")
}

pub enum Launch {
    /// The inner mj ran (in the scope) and exited with this code.
    Ran(i32),
    /// systemd-run could not start the scope; nothing ran.
    Failed(String),
}

/// Re-runs mj with the same arguments inside a new scope and waits for it.
pub fn launch(unit: &str, mj_arguments: &[OsString]) -> Launch {
    let current_exe = match std::env::current_exe() {
        Ok(path) => path,
        Err(error) => return Launch::Failed(format!("cannot find the mj executable: {error}")),
    };

    let (mut reader, writer) = match std::io::pipe() {
        Ok(pipe) => pipe,
        Err(error) => return Launch::Failed(format!("cannot create the ready pipe: {error}")),
    };

    // Both ends are close-on-exec; only the write end must reach the inner mj.
    let writer_fd = writer.as_raw_fd();
    // SAFETY: writer_fd is an open descriptor owned by `writer`.
    if unsafe { libc::fcntl(writer_fd, libc::F_SETFD, 0) } != 0 {
        return Launch::Failed("cannot pass the ready pipe on".to_string());
    }

    let mut command = Command::new("systemd-run");
    command
        .args([
            "--user",
            "--scope",
            "--quiet",
            "--collect",
            "--unit",
            unit,
            "--",
        ])
        .arg(current_exe)
        .args(mj_arguments)
        .env(READY_FD_ENV, writer_fd.to_string())
        .env(UNIT_ENV, unit);

    let child = command.spawn();
    drop(writer);
    let child = match child {
        Ok(child) => child,
        Err(error) => return Launch::Failed(format!("cannot run systemd-run: {error}")),
    };

    let status = run::wait_forwarding_signals(child);
    if inner_started(&mut reader) {
        return Launch::Ran(run::exit_code(status));
    }
    Launch::Failed(format!("systemd-run did not start the scope ({status})"))
}

fn inner_started(reader: &mut PipeReader) -> bool {
    let mut byte = [0u8; 1];
    matches!(reader.read(&mut byte), Ok(1))
}

/// Run by the inner mj first: tells the outer mj the scope started.
pub fn signal_ready(fd: &str) {
    let Ok(fd) = fd.parse::<RawFd>() else {
        return;
    };
    if fd < 3 {
        return;
    }

    // SAFETY: the outer mj passed this descriptor to us for exactly this; we
    // own it from here and close it by dropping the file.
    let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
    let _ = file.write_all(b"1");
}

/// The cgroup directory of this process.
pub fn own_cgroup() -> Option<String> {
    let text = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    let path = parsers::unified_cgroup_path(&text)?;
    Some(format!("{CGROUP_ROOT}{path}"))
}

/// What a scope's cgroup used, read before the scope goes away.
#[derive(Debug, Clone, Copy)]
pub struct CgroupUsage {
    pub memory_peak_bytes: Option<u64>,
    pub user_us: Option<u64>,
    pub system_us: Option<u64>,
    pub read_bytes: u64,
    pub write_bytes: u64,
    pub oom_kills: Option<u64>,
    pub pressure: Option<Pressure>,
}

impl CgroupUsage {
    pub fn read(directory: &str) -> CgroupUsage {
        let read = |file: &str| std::fs::read_to_string(format!("{directory}/{file}")).ok();

        let memory_peak_bytes = read("memory.peak").and_then(|text| text.trim().parse().ok());
        let cpu = read("cpu.stat").unwrap_or_default();
        let cpu = parsers::space_separated_values(&cpu);
        let events = read("memory.events").unwrap_or_default();
        let events = parsers::space_separated_values(&events);
        let (read_bytes, write_bytes) =
            parsers::io_stat_bytes(&read("io.stat").unwrap_or_default());

        CgroupUsage {
            memory_peak_bytes,
            user_us: parsers::value_of(&cpu, "user_usec"),
            system_us: parsers::value_of(&cpu, "system_usec"),
            read_bytes,
            write_bytes,
            oom_kills: parsers::value_of(&events, "oom_kill"),
            pressure: Pressure::read(directory, ".pressure"),
        }
    }
}
