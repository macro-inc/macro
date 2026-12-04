//! Running the command: where it runs (an [`Executor`]) and passing its
//! status and signals through unchanged.
//!
//! Step 1 of the build cluster runs everything on this machine
//! ([`LocalExecutor`]). Step 2 adds an executor that sends the same command
//! to the cluster; the rest of mj (keys, measurement, export) stays as is.

use std::ffi::OsString;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command, ExitStatus};
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Instant, SystemTime};

/// A command to run, with the extra environment mj gives it.
pub struct Job<'a> {
    pub command: &'a [OsString],
    pub environment: Vec<(&'static str, String)>,
    pub removed_environment: &'a [&'static str],
}

/// How a command ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    Exited(i32),
    Signalled(i32),
    /// The command could not be started; the code follows the shell's
    /// convention (127 not found, 126 not executable).
    NotStarted(i32),
}

impl Ending {
    pub fn exit_code(self) -> i32 {
        match self {
            Ending::Exited(code) | Ending::NotStarted(code) => code,
            Ending::Signalled(signal) => 128 + signal,
        }
    }
}

/// CPU and memory the command's processes used, from `getrusage`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChildUsage {
    pub user_us: u64,
    pub system_us: u64,
    /// The largest single process's peak resident memory, not the sum.
    pub max_rss_bytes: u64,
}

pub struct Finished {
    pub ending: Ending,
    pub start: SystemTime,
    pub end: SystemTime,
    pub wall_seconds: f64,
    pub usage: ChildUsage,
    pub start_error: Option<String>,
}

pub trait Executor {
    fn run(&self, job: &Job<'_>) -> Finished;
}

/// Runs the command as a child of this process.
pub struct LocalExecutor;

impl Executor for LocalExecutor {
    fn run(&self, job: &Job<'_>) -> Finished {
        let start = SystemTime::now();
        let started_at = Instant::now();

        let Some((program, arguments)) = job.command.split_first() else {
            return not_started(start, started_at, 127, "no command".to_string());
        };

        let mut command = Command::new(program);
        command.args(arguments);
        for name in job.removed_environment {
            command.env_remove(name);
        }
        for (name, value) in &job.environment {
            command.env(name, value);
        }

        let child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                let code = if error.kind() == std::io::ErrorKind::NotFound {
                    127
                } else {
                    126
                };
                let message = format!("mj: cannot run {}: {error}", program.to_string_lossy());
                eprintln!("{message}");
                return not_started(start, started_at, code, message);
            }
        };

        let status = wait_forwarding_signals(child);
        Finished {
            ending: ending(status),
            start,
            end: SystemTime::now(),
            wall_seconds: started_at.elapsed().as_secs_f64(),
            usage: children_usage(),
            start_error: None,
        }
    }
}

fn not_started(start: SystemTime, started_at: Instant, code: i32, message: String) -> Finished {
    Finished {
        ending: Ending::NotStarted(code),
        start,
        end: SystemTime::now(),
        wall_seconds: started_at.elapsed().as_secs_f64(),
        usage: ChildUsage::default(),
        start_error: Some(message),
    }
}

pub fn ending(status: ExitStatus) -> Ending {
    match (status.code(), status.signal()) {
        (Some(code), _) => Ending::Exited(code),
        (None, Some(signal)) => Ending::Signalled(signal),
        (None, None) => Ending::Exited(1),
    }
}

pub fn exit_code(status: ExitStatus) -> i32 {
    ending(status).exit_code()
}

/// The pid signals are forwarded to; 0 while no child runs.
static CHILD_PID: AtomicI32 = AtomicI32::new(0);

/// Signals mj passes on to the command.
const FORWARDED_SIGNALS: [libc::c_int; 4] =
    [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT];

/// Installs the forwarding handlers. Call once, before starting a child.
///
/// A terminal's Ctrl-C or Ctrl-\ already reaches the command, which is in the
/// same foreground process group, so those are not sent twice; one sent to
/// mj by pid (`kill`), and every SIGTERM and SIGHUP, is forwarded. mj itself
/// never dies of them: it waits for the command and exits with its status.
pub fn install_signal_forwarding() {
    for signal in FORWARDED_SIGNALS {
        // SAFETY: a zeroed sigaction is valid; the handler only reads an
        // atomic and calls kill, both async-signal-safe.
        unsafe {
            let handler: extern "C" fn(libc::c_int, *mut libc::siginfo_t, *mut libc::c_void) =
                forward_signal;
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = handler as libc::sighandler_t;
            action.sa_flags = libc::SA_SIGINFO | libc::SA_RESTART;
            libc::sigemptyset(&raw mut action.sa_mask);
            libc::sigaction(signal, &raw const action, std::ptr::null_mut());
        }
    }
}

extern "C" fn forward_signal(
    signal: libc::c_int,
    info: *mut libc::siginfo_t,
    _context: *mut libc::c_void,
) {
    let pid = CHILD_PID.load(Ordering::SeqCst);
    if pid <= 0 {
        return;
    }

    let from_terminal = matches!(signal, libc::SIGINT | libc::SIGQUIT)
        // SAFETY: with SA_SIGINFO the kernel passes a valid siginfo.
        && !info.is_null()
        && unsafe { (*info).si_code } != libc::SI_USER;
    if !from_terminal {
        // SAFETY: kill is async-signal-safe.
        unsafe { libc::kill(pid, signal) };
    }
}

/// Waits for a child, forwarding signals to it meanwhile.
pub fn wait_forwarding_signals(mut child: Child) -> ExitStatus {
    let pid = i32::try_from(child.id()).unwrap_or(0);
    CHILD_PID.store(pid, Ordering::SeqCst);

    let status = loop {
        match child.wait() {
            Ok(status) => break status,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break ExitStatus::from_raw(1 << 8),
        }
    };

    CHILD_PID.store(0, Ordering::SeqCst);
    status
}

fn children_usage() -> ChildUsage {
    // SAFETY: a zeroed rusage is valid and getrusage fills it.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: `usage` is a valid, writable rusage.
    if unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, &raw mut usage) } != 0 {
        return ChildUsage::default();
    }

    let microseconds = |time: libc::timeval| {
        let seconds = u64::try_from(time.tv_sec).unwrap_or(0);
        let micros = u64::try_from(time.tv_usec).unwrap_or(0);
        seconds.saturating_mul(1_000_000).saturating_add(micros)
    };
    // Linux reports ru_maxrss in KiB, macOS in bytes.
    let rss_unit = if cfg!(target_os = "macos") { 1 } else { 1024 };

    ChildUsage {
        user_us: microseconds(usage.ru_utime),
        system_us: microseconds(usage.ru_stime),
        max_rss_bytes: u64::try_from(usage.ru_maxrss)
            .unwrap_or(0)
            .saturating_mul(rss_unit),
    }
}
