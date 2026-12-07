//! Readings of the machine a command runs on (size, load, pressure, IO) and
//! of who runs it and where.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::core::measurement::Machine;
use crate::core::parsers;
use crate::core::report::{CgroupUsage, Host, Pressure};
use crate::outbound::scope;

/// The machine this process runs on.
pub fn current_host() -> Host {
    let cores = std::thread::available_parallelism()
        .map(|count| u16::try_from(count.get()).unwrap_or(u16::MAX))
        .unwrap_or(1);

    Host {
        name: hostname(),
        cores,
        memory_bytes: memory_bytes(),
        load1: load1(),
    }
}

fn load1() -> Option<f64> {
    let mut averages = [0f64; 3];
    // SAFETY: the array holds the 3 values asked for.
    let count = unsafe { libc::getloadavg(averages.as_mut_ptr(), 3) };
    (count >= 1).then_some(averages[0])
}

#[cfg(target_os = "linux")]
fn memory_bytes() -> Option<u64> {
    let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
    parsers::value_of(&parsers::colon_separated_values(&meminfo), "MemTotal")
}

#[cfg(target_os = "macos")]
fn memory_bytes() -> Option<u64> {
    let mut bytes = 0u64;
    let mut size = std::mem::size_of::<u64>();
    // SAFETY: the name is NUL-terminated and `bytes` is as large as `size` says.
    let result = unsafe {
        libc::sysctlbyname(
            c"hw.memsize".as_ptr(),
            (&raw mut bytes).cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (result == 0).then_some(bytes)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn memory_bytes() -> Option<u64> {
    None
}

/// A directory's `cpu`, `memory` and `io` pressure files (with `suffix`),
/// e.g. a cgroup's `cpu.pressure`.
pub fn read_pressure(directory: &str, suffix: &str) -> Option<Pressure> {
    let read = |resource: &str| {
        let text = std::fs::read_to_string(format!("{directory}/{resource}{suffix}")).ok()?;
        parsers::pressure_some_total_us(&text)
    };

    Some(Pressure {
        cpu_us: read("cpu")?,
        memory_us: read("memory")?,
        io_us: read("io")?,
    })
}

/// The whole machine's pressure (`/proc/pressure`).
pub fn system_pressure() -> Option<Pressure> {
    read_pressure("/proc/pressure", "")
}

/// Bytes this process and the children it has reaped read from and wrote to
/// storage (`/proc/self/io`).
pub fn own_io_bytes() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/self/io").ok()?;
    let values = parsers::colon_separated_values(&text);
    Some((
        parsers::value_of(&values, "read_bytes")?,
        parsers::value_of(&values, "write_bytes")?,
    ))
}

/// The login name, or the numeric uid when no name is set.
pub fn user(env: impl Fn(&str) -> Option<String>) -> String {
    env("USER")
        .or_else(|| env("LOGNAME"))
        .filter(|name| !name.is_empty())
        // SAFETY: getuid has no preconditions and cannot fail.
        .unwrap_or_else(|| unsafe { libc::getuid() }.to_string())
}

pub fn hostname() -> String {
    let mut buffer = [0u8; 256];
    // SAFETY: the buffer is valid for its whole length; gethostname writes at
    // most that many bytes.
    let result = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) };
    if result != 0 {
        return "unknown".to_string();
    }

    let length = buffer
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(buffer.len());
    String::from_utf8_lossy(&buffer[..length]).into_owned()
}

/// The checkout the command runs in: the nearest directory with a `.git`
/// entry (a worktree has a `.git` file).
pub fn worktree(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|directory| directory.join(".git").exists())
        .map(Path::to_path_buf)
}

/// This machine, read live.
pub struct LocalMachine;

impl Machine for LocalMachine {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }

    fn system_pressure(&self) -> Option<Pressure> {
        system_pressure()
    }

    fn cgroup_pressure(&self, cgroup: &str) -> Option<Pressure> {
        read_pressure(cgroup, ".pressure")
    }

    fn cgroup_usage(&self, cgroup: &str) -> CgroupUsage {
        scope::cgroup_usage(cgroup)
    }

    fn own_io_bytes(&self) -> Option<(u64, u64)> {
        own_io_bytes()
    }
}
