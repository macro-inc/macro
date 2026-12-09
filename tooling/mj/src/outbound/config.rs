//! mj's settings, resolved once at start: where telemetry goes, and where
//! the export backoff state lives.
//!
//! The collector is the one local build telemetry uses
//! (`local_telemetry_config`): the endpoint and write-only token in
//! `~/.config/macro/local-telemetry.toml`, off with `MACRO_LOCAL_TELEMETRY=off`,
//! `enabled = false` or under `CI`. mj never prompts or waits for it: with no
//! file yet it exports nothing and fetches the token in a detached process,
//! so a later run exports. A settings problem is one line on stderr and never
//! affects the command.

use std::fmt;
use std::path::{Path, PathBuf};

use local_telemetry_config::{
    Config, ConfigError, MachineName, Paths, Setting, Switch, Token, provision,
};

use crate::core::measurement::{ACTIVE_ENV, SCOPE_READY_FD_ENV};
use crate::outbound::host::hostname;
use crate::outbound::telemetry::TOKEN_REJECTED_FILE;

/// An OTLP/HTTP base URL, e.g. `https://otlp.macro-internal.com`, without a
/// trailing slash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectorUrl(url::Url);

impl CollectorUrl {
    pub fn parse(text: &str) -> Result<CollectorUrl, url::ParseError> {
        url::Url::parse(text.trim_end_matches('/')).map(CollectorUrl)
    }

    /// The signal route, e.g. `/v1/traces`.
    pub fn route(&self, path: &str) -> String {
        format!("{}{path}", self.0.as_str().trim_end_matches('/'))
    }
}

impl fmt::Display for CollectorUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0.as_str().trim_end_matches('/'))
    }
}

/// Where telemetry goes.
pub enum Collector {
    /// Switched off, disabled, not provisioned yet, or unusable settings.
    Off,
    On {
        endpoint: CollectorUrl,
        /// Sent as `Authorization: Bearer`; never printed.
        token: Option<Token>,
        /// `traces = false` in the settings sends metrics only.
        traces: bool,
    },
}

pub struct Settings {
    pub collector: Collector,
    /// The machine's name in telemetry: the settings file's `machine`, as
    /// local build telemetry names it, else the short hostname.
    pub host_name: String,
    /// Where the export backoff and dropped-export count persist.
    pub state_directory: PathBuf,
}

impl Settings {
    /// Reads the settings. Problems go to stderr; the result is then `Off`.
    /// Call it before mj starts any thread: it may fork a token fetch.
    pub fn resolve(env: impl Fn(&str) -> Option<String>) -> Settings {
        let state_directory = state_directory(&env);
        // Only the outermost mj fetches tokens: one inside a scope or a
        // measured command would count the fetch in the build's usage.
        let outermost = env(ACTIVE_ENV).is_none() && env(SCOPE_READY_FD_ENV).is_none();
        let mut machine = None;
        let collector = collector(Paths::for_user(), &state_directory, outermost, &mut machine);
        let host_name = machine
            .or_else(MachineName::of_this_host)
            .map(|machine| machine.as_str().to_string())
            .unwrap_or_else(hostname);
        Settings {
            collector,
            host_name,
            state_directory,
        }
    }
}

fn collector(
    paths: Option<Paths>,
    state_directory: &Path,
    outermost: bool,
    machine: &mut Option<MachineName>,
) -> Collector {
    let Some(paths) = paths else {
        return Collector::Off;
    };
    if paths.switch == Switch::Off {
        return Collector::Off;
    }

    match Config::load(&paths.config) {
        Ok(Setting::On(config)) => {
            *machine = config.machine().cloned();
            let rejected = state_directory.join(TOKEN_REJECTED_FILE);
            if outermost && rejected.exists() {
                let _ = std::fs::remove_file(&rejected);
                if config.provisioned() {
                    provision_detached(&paths, Some(&config));
                    return Collector::Off;
                }
            }
            on(config)
        }
        Ok(Setting::Off) => Collector::Off,
        Ok(Setting::Missing) => {
            if outermost {
                provision_detached(&paths, None);
            }
            Collector::Off
        }
        Err(error) => {
            report(&error);
            Collector::Off
        }
    }
}

fn on(config: Config) -> Collector {
    let traces = config.traces_url().is_some();
    match CollectorUrl::parse(config.endpoint()) {
        Ok(endpoint) => Collector::On {
            endpoint,
            token: config.into_token(),
            traces,
        },
        Err(error) => {
            tracing::warn!("mj: telemetry off: the settings endpoint is not a URL ({error})");
            Collector::Off
        }
    }
}

fn report(error: &ConfigError) {
    tracing::warn!("mj: telemetry off: {error}");
}

/// Fetches a token in a process of its own, so this run neither waits for
/// Doppler nor keeps a pipe on the command's output open. The shared
/// provisioning claims the attempt, so concurrent runs start one fetch.
/// `rejected` is the settings whose token the collector refused.
fn provision_detached(paths: &Paths, rejected: Option<&Config>) {
    let Some(source) = paths.provision.as_ref() else {
        return;
    };
    if provision::backing_off(&paths.buffer_dir) {
        return;
    }

    // SAFETY: mj has started no threads yet (settings are resolved first), so
    // each child is a full copy. The first child forks the fetcher and exits
    // at once, so the fetcher is never left a zombie of a long command.
    let child = unsafe { libc::fork() };
    if child == 0 {
        // SAFETY: as above; _exit skips the parent's atexit handlers and buffers.
        unsafe {
            if libc::fork() == 0 {
                detach();
                provision::provision(paths, source, rejected);
            }
            libc::_exit(0);
        }
    }
    if child > 0 {
        // SAFETY: reaps the first child, which exits right after forking.
        unsafe {
            while libc::waitpid(child, std::ptr::null_mut(), 0) == -1
                && std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR)
            {}
        }
    }
}

/// A new session (a Ctrl-C to the command doesn't reach it) with no
/// terminal, no inherited output and no other inherited descriptor (such as
/// a scope's ready pipe or a make jobserver).
fn detach() {
    // SAFETY: setsid, closing inherited descriptors and open/dup2 on fresh
    // descriptors have no preconditions; failure leaves descriptors as they were.
    unsafe {
        libc::setsid();
        close_inherited_fds();
        let null = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR);
        if null >= 0 {
            for fd in 0..=2 {
                libc::dup2(null, fd);
            }
            if null > 2 {
                libc::close(null);
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn close_inherited_fds() {
    // SAFETY: closing file descriptors 3..=u32::MAX in a freshly forked
    // grand-child before exec/provisioning has no preconditions.
    unsafe {
        libc::syscall(libc::SYS_close_range, 3, u32::MAX, 0);
    }
}

#[cfg(not(target_os = "linux"))]
fn close_inherited_fds() {
    // SAFETY: sysconf and closing fds >= 3 in a freshly forked grand-child have
    // no preconditions; EBADF is ignored.
    unsafe {
        let limit = libc::sysconf(libc::_SC_OPEN_MAX);
        let max_fd = if limit > 0 {
            limit.min(65_536) as libc::c_int
        } else {
            1024
        };
        for fd in 3..max_fd {
            libc::close(fd);
        }
    }
}

/// `$XDG_STATE_HOME/mj`, else `~/.local/state/mj`, else the temp directory.
fn state_directory(env: &impl Fn(&str) -> Option<String>) -> PathBuf {
    let state_home = env("XDG_STATE_HOME")
        .filter(|directory| !directory.is_empty())
        .map(PathBuf::from)
        .or_else(|| env("HOME").map(|home| Path::new(&home).join(".local").join("state")))
        .unwrap_or_else(std::env::temp_dir);
    state_home.join("mj")
}

/// The process environment, as UTF-8 values.
pub fn env(name: &str) -> Option<String> {
    std::env::var_os(name).and_then(|value| value.into_string().ok())
}
