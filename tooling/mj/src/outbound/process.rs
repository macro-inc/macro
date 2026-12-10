//! This process and its children: running the command with its status and
//! signals passed through unchanged, the parent `just` recipe, and entropy.

use std::ffi::OsString;
use std::io::Read;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Instant, SystemTime};

use crate::core::identity::{Declarations, JustInvocation};
use crate::core::measurement::{ChildUsage, Ending, Executor, Finished, Job};
use crate::core::parsers;
use crate::core::trace::{self, RandomIds};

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
                tracing::error!("{message}");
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
/// mj by pid (`kill`), and every SIGTERM and SIGHUP, is forwarded. On macOS,
/// which can't tell the two apart, a SIGINT or SIGQUIT is forwarded only while
/// mj is not in its terminal's foreground. mj itself never dies of them: it
/// waits for the command and exits with its status.
pub fn install_signal_forwarding() {
    #[cfg(not(target_os = "linux"))]
    if let Ok(terminal) = std::fs::File::open("/dev/tty") {
        use std::os::fd::IntoRawFd;
        TERMINAL_FD.store(terminal.into_raw_fd(), Ordering::SeqCst);
    }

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

    let from_terminal = matches!(signal, libc::SIGINT | libc::SIGQUIT) && sent_by_terminal(info);
    if !from_terminal {
        // SAFETY: kill is async-signal-safe.
        unsafe { libc::kill(pid, signal) };
    }
}

/// Whether a SIGINT or SIGQUIT came from the terminal rather than `kill`.
#[cfg(target_os = "linux")]
fn sent_by_terminal(info: *const libc::siginfo_t) -> bool {
    // SAFETY: with SA_SIGINFO the kernel passes a valid siginfo.
    !info.is_null() && unsafe { (*info).si_code } != libc::SI_USER
}

/// mj's controlling terminal, opened once before any signal arrives; -1 when
/// it has none.
#[cfg(not(target_os = "linux"))]
static TERMINAL_FD: AtomicI32 = AtomicI32::new(-1);

/// Whether a SIGINT or SIGQUIT came from the terminal rather than `kill`.
///
/// macOS sets `si_code` to 0 for both, so this asks instead whether mj's
/// process group is its controlling terminal's foreground group, which the
/// terminal signals as a whole, the command included. Asking `/dev/tty`
/// rather than stdio still works when all three are redirected.
#[cfg(not(target_os = "linux"))]
fn sent_by_terminal(_info: *const libc::siginfo_t) -> bool {
    let terminal = TERMINAL_FD.load(Ordering::SeqCst);
    // SAFETY: tcgetpgrp and getpgrp are async-signal-safe; tcgetpgrp gives -1
    // for a closed or non-terminal fd, which never equals a process group.
    terminal >= 0 && unsafe { libc::tcgetpgrp(terminal) == libc::getpgrp() }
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

/// The recipe of the nearest `just` among the parent processes, read from
/// `/proc` (just itself exports nothing the recipe could read). Linux only.
pub fn recipe() -> Option<String> {
    let mut pid = std::os::unix::process::parent_id();

    for _ in 0..MAX_ANCESTORS {
        if pid <= 1 {
            return None;
        }

        let arguments = process_arguments(pid)?;
        let is_just = arguments
            .first()
            .and_then(|program| Path::new(program).file_name())
            .is_some_and(|name| name == "just");
        if is_just {
            let invocation = JustInvocation::parse(&arguments);
            let directory = std::fs::read_link(format!("/proc/{pid}/cwd")).ok();
            let root = match (&directory, &invocation.justfile) {
                (Some(directory), Some(justfile)) => Some(directory.join(justfile)),
                (Some(directory), None) => find_justfile(directory),
                (None, _) => None,
            };
            return invocation.recipe(|path| match &root {
                Some(root) => declarations(root, path),
                None => Declarations::default(),
            });
        }

        pid = parent_of(pid)?;
    }

    None
}

const JUSTFILE_NAMES: [&str; 3] = ["justfile", "Justfile", ".justfile"];

/// The justfile `just` finds from `directory`: the nearest one up the tree.
fn find_justfile(directory: &Path) -> Option<PathBuf> {
    directory.ancestors().find_map(justfile_in)
}

fn justfile_in(directory: &Path) -> Option<PathBuf> {
    JUSTFILE_NAMES
        .iter()
        .map(|name| directory.join(name))
        .find(|candidate| candidate.is_file())
}

/// The modules (name, absolute explicit path) and aliases a justfile declares.
#[derive(Default)]
struct FileDeclarations {
    modules: Vec<(String, Option<PathBuf>)>,
    aliases: Vec<(String, String)>,
}

/// The `mod`, `import` and `alias` declarations of `file` and of the files it
/// imports (one level), with module paths made absolute.
fn file_declarations(file: &Path) -> FileDeclarations {
    let mut modules = Vec::new();
    let mut aliases = Vec::new();
    let mut files = vec![file.to_path_buf()];
    let mut index = 0;

    while let Some(current) = files.get(index).cloned() {
        index += 1;
        let Ok(text) = std::fs::read_to_string(&current) else {
            continue;
        };
        let directory = current.parent().unwrap_or(Path::new("/"));
        let declared = parsers::just_declarations(&text);
        for module in declared.modules {
            let path = module.path.map(|path| directory.join(path));
            modules.push((module.name.to_string(), path));
        }
        aliases.extend(
            declared
                .aliases
                .into_iter()
                .map(|(name, target)| (name.to_string(), target.to_string())),
        );
        if index == 1 {
            files.extend(
                declared
                    .imports
                    .into_iter()
                    .map(|import| directory.join(import))
                    .filter(|import| import.is_file()),
            );
        }
    }
    FileDeclarations { modules, aliases }
}

/// What the module at `path` below the `root` justfile declares.
fn declarations(root: &Path, path: &[String]) -> Declarations {
    let mut file = root.to_path_buf();
    for name in path {
        let Some(module) = module_file(&file, name) else {
            return Declarations::default();
        };
        file = module;
    }
    let declared = file_declarations(&file);
    Declarations {
        modules: declared.modules.into_iter().map(|(name, _)| name).collect(),
        aliases: declared.aliases,
    }
}

/// The file of module `name` declared in `file`, where `just` looks for it.
fn module_file(file: &Path, name: &str) -> Option<PathBuf> {
    let directory = file.parent()?;
    let (_, path) = file_declarations(file)
        .modules
        .into_iter()
        .find(|(module, _)| module == name)?;

    let in_directory = |directory: &Path| {
        let module = directory.join("mod.just");
        if module.is_file() {
            Some(module)
        } else {
            justfile_in(directory)
        }
    };
    match path {
        Some(path) if path.is_dir() => in_directory(&path),
        Some(path) => path.is_file().then_some(path),
        None => {
            let file = directory.join(format!("{name}.just"));
            if file.is_file() {
                Some(file)
            } else {
                in_directory(&directory.join(name))
            }
        }
    }
}

/// Just runs a recipe line through `sh -c`, so its process is the
/// grandparent; a few more levels cover recipes that call scripts.
const MAX_ANCESTORS: usize = 5;

fn process_arguments(pid: u32) -> Option<Vec<OsString>> {
    use std::os::unix::ffi::OsStrExt;

    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    Some(
        raw.split(|byte| *byte == 0)
            .filter(|argument| !argument.is_empty())
            .map(|argument| std::ffi::OsStr::from_bytes(argument).to_os_string())
            .collect(),
    )
}

fn parent_of(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    parsers::parent_pid_from_stat(&stat)
}

/// Random bytes for new trace and span ids.
pub fn random_ids() -> RandomIds {
    let mut bytes = [0u8; 24];
    let filled = std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .is_ok();

    if !filled {
        // Unique enough for trace ids when /dev/urandom is unreadable.
        let nanos = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default();
        let seed = nanos ^ (u128::from(std::process::id()) << 64);
        bytes[..16].copy_from_slice(&seed.to_le_bytes());
        bytes[16..].copy_from_slice(&seed.to_be_bytes()[..8]);
    }
    bytes
}

/// 8 random hex digits, e.g. to make a unit name unique.
pub fn random_id() -> String {
    trace::hex(&random_ids()[..4])
}

#[cfg(test)]
mod test;
