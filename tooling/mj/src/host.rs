//! The machine a command runs on: size, load and pressure.

use crate::parsers;

#[derive(Debug, Clone)]
pub struct Host {
    pub name: String,
    pub cores: u16,
    pub memory_bytes: Option<u64>,
    /// One-minute load average when the command started.
    pub load1: Option<f64>,
}

impl Host {
    pub fn current() -> Host {
        let cores = std::thread::available_parallelism()
            .map(|count| u16::try_from(count.get()).unwrap_or(u16::MAX))
            .unwrap_or(1);

        Host {
            name: crate::identity::hostname(),
            cores,
            memory_bytes: memory_bytes(),
            load1: load1(),
        }
    }

    /// Load per core at start, as a bounded label: `idle` below half the
    /// cores, `busy` up to all of them, `overloaded` beyond.
    pub fn load_class(&self) -> LoadClass {
        let Some(load) = self.load1 else {
            return LoadClass::Unknown;
        };

        let per_core = load / f64::from(self.cores.max(1));
        if per_core < 0.5 {
            LoadClass::Idle
        } else if per_core <= 1.0 {
            LoadClass::Busy
        } else {
            LoadClass::Overloaded
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum LoadClass {
    Idle,
    Busy,
    Overloaded,
    Unknown,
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

/// Cumulative stall times (microseconds) of the three pressure files, either
/// a cgroup's or the whole machine's (`/proc/pressure`).
#[derive(Debug, Clone, Copy, Default)]
pub struct Pressure {
    pub cpu_us: u64,
    pub memory_us: u64,
    pub io_us: u64,
}

impl Pressure {
    pub fn read(directory: &str, suffix: &str) -> Option<Pressure> {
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

    pub fn system() -> Option<Pressure> {
        Pressure::read("/proc/pressure", "")
    }

    pub fn since(self, start: Pressure) -> Pressure {
        Pressure {
            cpu_us: self.cpu_us.saturating_sub(start.cpu_us),
            memory_us: self.memory_us.saturating_sub(start.memory_us),
            io_us: self.io_us.saturating_sub(start.io_us),
        }
    }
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
