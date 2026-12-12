//! cgroup v2 limits and attribution, one child cgroup per sandbox.
//!
//! The container entrypoint delegates `/sandboxes` to the service (see
//! `docker/code_execution_service/entrypoint.sh`). Each sandbox gets
//! `/sandboxes/sb-<uuid>`, limited before its first process joins it. A
//! limit a run hits is read back from the cgroup's event counters after the
//! kill, never from an exit status the program controls.

use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where the entrypoint puts the sandboxes' parent cgroup.
pub const SANDBOXES: &str = "/sys/fs/cgroup/sandboxes";
/// Prefix of every sandbox's cgroup name.
const PREFIX: &str = "sb-";
/// Controllers every sandbox needs.
const CONTROLLERS: [&str; 3] = ["cpu", "memory", "pids"];

/// One sandbox's limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CgroupLimits {
    /// `memory.max`: everything the sandbox holds, its tmpfs included.
    pub memory_max: u64,
    /// `pids.max`: processes and threads.
    pub pids_max: u32,
    /// `cpu.max` quota per [`CPU_PERIOD`].
    pub cpu_quota: Duration,
    /// `cpu.weight` against the other sandboxes (the service has 1000).
    pub cpu_weight: u16,
}

/// The `cpu.max` period.
pub const CPU_PERIOD: Duration = Duration::from_millis(100);

/// The delegated parent of every sandbox's cgroup.
#[derive(Clone, Debug)]
pub struct CgroupTree {
    root: PathBuf,
}

impl CgroupTree {
    /// Open `root` (normally [`SANDBOXES`]), checking that the controllers
    /// sandboxes need are enabled for its children and that it is writable.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, rootcause::Report> {
        let root = root.into();
        let enabled = std::fs::read_to_string(root.join("cgroup.subtree_control"))
            .map_err(|error| rootcause::report!("cannot read {}: {error}", root.display()))?;
        for controller in CONTROLLERS {
            if !enabled.split_whitespace().any(|name| name == controller) {
                return Err(rootcause::report!(
                    "the {controller} controller is not enabled under {}; was the service started by its entrypoint?",
                    root.display()
                ));
            }
        }
        let tree = Self { root };
        // Prove we may make children: a failed delegation surfaces here, at
        // startup, rather than on the first run.
        let probe = tree.root.join(format!("{PREFIX}startup-probe"));
        let _ = std::fs::remove_dir(&probe);
        std::fs::create_dir(&probe)
            .and_then(|()| std::fs::remove_dir(&probe))
            .map_err(|error| {
                rootcause::report!(
                    "cannot create cgroups under {}: {error}",
                    tree.root.display()
                )
            })?;
        Ok(tree)
    }

    /// Create and limit a sandbox's cgroup, before any process is in it.
    pub fn create(&self, id: uuid::Uuid, limits: &CgroupLimits) -> std::io::Result<SandboxCgroup> {
        let path = self.root.join(format!("{PREFIX}{id}"));
        std::fs::create_dir(&path)?;
        let cgroup = SandboxCgroup { path };
        let configured = (|| {
            cgroup.write("memory.max", &limits.memory_max.to_string())?;
            // Absent without swap accounting, when there is no swap to use.
            match cgroup.write("memory.swap.max", "0") {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                other => other?,
            }
            cgroup.write("memory.oom.group", "1")?;
            cgroup.write("pids.max", &limits.pids_max.to_string())?;
            cgroup.write(
                "cpu.max",
                &format!(
                    "{} {}",
                    limits.cpu_quota.as_micros(),
                    CPU_PERIOD.as_micros()
                ),
            )?;
            cgroup.write("cpu.weight", &limits.cpu_weight.to_string())
        })();
        if let Err(error) = configured {
            let _ = std::fs::remove_dir(&cgroup.path);
            return Err(error);
        }
        Ok(cgroup)
    }

    /// Sandbox cgroups that exist now.
    pub fn live(&self) -> std::io::Result<usize> {
        Ok(std::fs::read_dir(&self.root)?
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(PREFIX))
            .count())
    }

    /// Kill and remove sandbox cgroups a previous process left behind.
    pub async fn sweep(&self) -> std::io::Result<usize> {
        let mut swept = 0;
        for entry in std::fs::read_dir(&self.root)?.filter_map(Result::ok) {
            if !entry.file_name().to_string_lossy().starts_with(PREFIX) {
                continue;
            }
            let cgroup = SandboxCgroup { path: entry.path() };
            let _ = cgroup.kill();
            if cgroup.remove().await.is_ok() {
                swept += 1;
            }
        }
        Ok(swept)
    }
}

/// One sandbox's cgroup. Dropping it doesn't remove it: the owner kills,
/// reaps and then calls [`SandboxCgroup::remove`].
#[derive(Debug)]
pub struct SandboxCgroup {
    path: PathBuf,
}

/// The limits a sandbox hit, from its event counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LimitEvents {
    /// The kernel OOM-killed something in it (`memory.events oom_kill`).
    pub oom_kill: bool,
    /// A fork or thread failed at `pids.max` (`pids.events max`).
    pub pids_max: bool,
}

/// What a sandbox used, from its cgroup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CgroupUsage {
    /// `cpu.stat usage_usec`.
    pub cpu: Duration,
    /// `memory.peak`, when the kernel has it.
    pub memory_peak: Option<u64>,
    /// `memory.stat shmem`: what its tmpfs holds.
    pub shmem: u64,
}

impl SandboxCgroup {
    /// Its directory.
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn write(&self, file: &str, value: &str) -> std::io::Result<()> {
        std::fs::write(self.path.join(file), value)
    }

    fn read(&self, file: &str) -> std::io::Result<String> {
        std::fs::read_to_string(self.path.join(file))
    }

    /// `cgroup.procs`, opened for writing: a child writes `0` to it between
    /// fork and exec to join the cgroup before it runs anything.
    pub fn procs(&self) -> std::io::Result<OwnedFd> {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(self.path.join("cgroup.procs"))?;
        Ok(file.into())
    }

    /// SIGKILL every process in it (`cgroup.kill`).
    pub fn kill(&self) -> std::io::Result<()> {
        self.write("cgroup.kill", "1")
    }

    /// Whether any process is still in it.
    pub fn populated(&self) -> std::io::Result<bool> {
        Ok(key_values(&self.read("cgroup.events")?)
            .into_iter()
            .any(|(key, value)| key == "populated" && value == 1))
    }

    /// The limits it hit so far.
    pub fn events(&self) -> std::io::Result<LimitEvents> {
        let memory = self.read("memory.events")?;
        let memory = key_values(&memory);
        let pids = self.read("pids.events")?;
        let pids = key_values(&pids);
        let count = |values: &[(&str, u64)], name: &str| {
            values
                .iter()
                .find(|(key, _)| *key == name)
                .map_or(0, |(_, value)| *value)
        };
        Ok(LimitEvents {
            oom_kill: count(&memory, "oom_kill") > 0 || count(&memory, "oom_group_kill") > 0,
            pids_max: count(&pids, "max") > 0,
        })
    }

    /// CPU time used so far.
    pub fn cpu(&self) -> std::io::Result<Duration> {
        let stat = self.read("cpu.stat")?;
        Ok(Duration::from_micros(
            key_values(&stat)
                .into_iter()
                .find(|(key, _)| *key == "usage_usec")
                .map_or(0, |(_, value)| value),
        ))
    }

    /// What it used.
    pub fn usage(&self) -> std::io::Result<CgroupUsage> {
        let memory_peak = self
            .read("memory.peak")
            .ok()
            .and_then(|text| text.trim().parse().ok());
        let stat = self.read("memory.stat")?;
        let shmem = key_values(&stat)
            .into_iter()
            .find(|(key, _)| *key == "shmem")
            .map_or(0, |(_, value)| value);
        Ok(CgroupUsage {
            cpu: self.cpu()?,
            memory_peak,
            shmem,
        })
    }

    /// Wait until no process is left in it, then remove it. Call after
    /// [`SandboxCgroup::kill`]; killed processes take a moment to exit.
    pub async fn remove(self) -> std::io::Result<()> {
        if self.populated()? {
            wait_unpopulated(&self.path).await?;
        }
        std::fs::remove_dir(&self.path)
    }
}

/// Longest a killed sandbox may take to empty before removal gives up.
const EMPTY_TIMEOUT: Duration = Duration::from_secs(10);

/// Wait for `cgroup.events` to say `populated 0`, woken by inotify (the
/// kernel signals a modify on every change of the file).
async fn wait_unpopulated(path: &Path) -> std::io::Result<()> {
    use rustix::fs::inotify;
    let events = path.join("cgroup.events");
    let fd = inotify::init(inotify::CreateFlags::CLOEXEC | inotify::CreateFlags::NONBLOCK)?;
    inotify::add_watch(&fd, &events, inotify::WatchFlags::MODIFY)?;
    // SAFETY: the AsyncFd owns the inotify fd, so it stays open for as long
    // as it is registered.
    let fd = unsafe { tokio::io::unix::AsyncFd::register(fd) }.map_err(std::io::Error::from)?;
    let check = || -> std::io::Result<bool> {
        let text = std::fs::read_to_string(&events)?;
        Ok(!key_values(&text)
            .into_iter()
            .any(|(key, value)| key == "populated" && value == 1))
    };
    tokio::time::timeout(EMPTY_TIMEOUT, async {
        loop {
            // Checked after the watch exists, so no change is missed.
            if check()? {
                return Ok(());
            }
            let mut ready = fd.readable().await?;
            let mut buffer = [std::mem::MaybeUninit::<u8>::uninit(); 1024];
            let mut reader = inotify::Reader::new(ready.get_inner().as_fd(), &mut buffer);
            loop {
                match reader.next() {
                    Ok(_) => {}
                    Err(rustix::io::Errno::AGAIN) => break,
                    Err(error) => return Err(error.into()),
                }
            }
            ready.clear_ready();
        }
    })
    .await
    .map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "a killed sandbox did not empty",
        )
    })?
}

/// Write `0` to `procs` (from [`SandboxCgroup::procs`]): the calling
/// process joins that cgroup. Async-signal-safe, for `pre_exec`.
pub(crate) fn join(procs: &impl AsFd) -> std::io::Result<()> {
    let written = rustix::io::write(procs, b"0")?;
    if written != 1 {
        return Err(std::io::Error::from(std::io::ErrorKind::WriteZero));
    }
    Ok(())
}

/// The `key value` lines of a cgroup file such as `memory.events`.
pub(crate) fn key_values(text: &str) -> Vec<(&str, u64)> {
    use nom::{
        Parser,
        bytes::complete::take_till1,
        character::complete::{space1, u64 as number},
    };
    text.lines()
        .filter_map(|line| {
            (
                take_till1::<_, _, nom::error::Error<&str>>(|c: char| c.is_whitespace()),
                space1,
                number,
            )
                .parse(line)
                .ok()
                .map(|(_, (key, _, value))| (key, value))
        })
        .collect()
}

#[cfg(test)]
mod test;
