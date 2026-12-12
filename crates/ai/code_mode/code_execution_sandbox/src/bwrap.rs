//! The bubblewrap command line of one sandbox.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Where Deno is inside every sandbox.
pub const SANDBOX_DENO: &str = "/sandbox/bin/deno";
/// Where the sandbox's init (`code_sandbox_init`) is inside every sandbox.
pub const SANDBOX_INIT: &str = "/sandbox/bin/init";
/// The run directory: a size-capped tmpfs, the only writable place.
pub const RUN_DIR: &str = "/sandbox/run";
/// Where a run's own egress sockets are mounted.
pub const EGRESS_DIR: &str = "/sandbox/egress";
/// Where a check's declarations are mounted.
pub const TYPES_DIR: &str = "/sandbox/types";
/// Where a check's Deno cache template is mounted, read-only: init copies
/// it into the run directory's `cache` before Deno starts.
pub const CHECK_CACHE_DIR: &str = "/sandbox/check-cache";
/// The uid and gid a program has inside its user namespace.
pub const INNER_ID: u32 = 1000;
/// The fd bwrap reads the seccomp program from.
pub const SECCOMP_FD: i32 = 4;
/// The fd init reports its status on (inside the sandbox).
pub const STATUS_FD: i32 = 3;
/// Directories made inside the run directory, writable by the program's Deno.
pub const RUN_SUBDIRS: [&str; 3] = ["tmp", "home", "cache"];

/// One loopback port inside the sandbox relayed to a Unix socket outside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relay {
    /// The port init listens on, at 127.0.0.1 in the sandbox.
    pub port: u16,
    /// The socket's file name in the egress directory.
    pub socket: &'static str,
}

/// Where a check's Deno cache (`DENO_DIR`) starts from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckCache {
    /// Copied from this read-only template (mounted at [`CHECK_CACHE_DIR`])
    /// into the sandbox's own scratch, so each check starts warm and what
    /// it writes stays in its sandbox.
    Seed(PathBuf),
    /// This host directory, writable, is the cache: only the one warm-up
    /// check the service runs at startup, which builds the template.
    Warm(PathBuf),
}

/// Everything one sandbox's command line is built from.
#[derive(Clone, Debug)]
pub struct Plan {
    /// The bwrap binary.
    pub bwrap: PathBuf,
    /// The Deno binary on the host.
    pub deno: PathBuf,
    /// `code_sandbox_init` on the host.
    pub init: PathBuf,
    /// The shared libraries Deno and init load, each bound read-only at
    /// its own path.
    pub libraries: Vec<PathBuf>,
    /// This sandbox's egress directory on the host, for runs.
    pub egress: Option<PathBuf>,
    /// Loopback ports init relays to sockets in [`EGRESS_DIR`].
    pub relays: Vec<Relay>,
    /// Read-only files bound into the run directory: (name there, host path).
    pub runtime: Vec<(String, PathBuf)>,
    /// The declarations directory on the host, for checks.
    pub types: Option<PathBuf>,
    /// Where a check's Deno cache starts from; `None` starts it empty.
    pub check_cache: Option<CheckCache>,
    /// The run directory's size cap.
    pub scratch_bytes: u64,
    /// Environment for Deno beyond the fixed set.
    pub env: Vec<(String, String)>,
    /// Deno's argv, starting with [`SANDBOX_DENO`].
    pub deno_argv: Vec<OsString>,
    /// Have init spawn Deno at once, before the activation arrives.
    pub preboot: bool,
}

fn path(arg: &Path) -> OsString {
    arg.as_os_str().to_owned()
}

impl Plan {
    /// bwrap's argv (without the binary itself).
    pub fn argv(&self) -> Vec<OsString> {
        let mut argv: Vec<OsString> = Vec::new();
        let mut push = |items: &[&str]| argv.extend(items.iter().map(OsString::from));
        push(&[
            "--unshare-user",
            "--unshare-pid",
            "--unshare-net",
            "--unshare-ipc",
            "--unshare-uts",
            "--unshare-cgroup",
            "--disable-userns",
            "--uid",
            "1000",
            "--gid",
            "1000",
            "--hostname",
            "sandbox",
            "--cap-drop",
            "ALL",
            "--die-with-parent",
            "--new-session",
            "--clearenv",
            "--seccomp",
            "4",
        ]);
        let bind = |argv: &mut Vec<OsString>, source: &Path, target: &Path| {
            argv.push("--ro-bind".into());
            argv.push(path(source));
            argv.push(path(target));
        };
        for library in &self.libraries {
            bind(&mut argv, library, library);
        }
        bind(&mut argv, &self.deno, Path::new(SANDBOX_DENO));
        bind(&mut argv, &self.init, Path::new(SANDBOX_INIT));
        if let Some(egress) = &self.egress {
            bind(&mut argv, egress, Path::new(EGRESS_DIR));
        }
        if let Some(types) = &self.types {
            bind(&mut argv, types, Path::new(TYPES_DIR));
        }
        if let Some(CheckCache::Seed(template)) = &self.check_cache {
            bind(&mut argv, template, Path::new(CHECK_CACHE_DIR));
        }
        argv.extend(["--proc", "/proc", "--dev", "/dev", "--size"].map(OsString::from));
        argv.push(self.scratch_bytes.to_string().into());
        argv.extend(["--perms", "0755", "--tmpfs", RUN_DIR].map(OsString::from));
        for dir in RUN_SUBDIRS {
            argv.push("--dir".into());
            argv.push(format!("{RUN_DIR}/{dir}").into());
        }
        if let Some(CheckCache::Warm(cache)) = &self.check_cache {
            argv.push("--bind".into());
            argv.push(path(cache));
            argv.push(format!("{RUN_DIR}/cache").into());
        }
        for (name, source) in &self.runtime {
            bind(&mut argv, source, &Path::new(RUN_DIR).join(name));
        }
        argv.extend(["--remount-ro", "/", "--chdir", RUN_DIR].map(OsString::from));
        let fixed = [
            ("DENO_DIR", format!("{RUN_DIR}/cache")),
            ("HOME", format!("{RUN_DIR}/home")),
            ("TMPDIR", format!("{RUN_DIR}/tmp")),
            ("DENO_NO_UPDATE_CHECK", "1".to_owned()),
            ("NO_COLOR", "1".to_owned()),
        ];
        for (key, value) in fixed
            .iter()
            .map(|(key, value)| (*key, value.as_str()))
            .chain(
                self.env
                    .iter()
                    .map(|(key, value)| (key.as_str(), value.as_str())),
            )
        {
            argv.extend(["--setenv", key, value].map(OsString::from));
        }
        argv.extend(["--", SANDBOX_INIT, "--status-fd", "3"].map(OsString::from));
        if self.preboot {
            argv.push("--preboot".into());
        }
        if matches!(self.check_cache, Some(CheckCache::Seed(_))) {
            argv.push("--seed-cache".into());
        }
        for relay in &self.relays {
            argv.push("--relay".into());
            argv.push(format!("{}={EGRESS_DIR}/{}", relay.port, relay.socket).into());
        }
        argv.push("--".into());
        argv.extend(self.deno_argv.iter().cloned());
        argv
    }
}

#[cfg(test)]
mod test;
