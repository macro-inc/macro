//! `code_sandbox_init`: the first process bwrap starts in a sandbox (pid 2,
//! under bwrap's reaper).
//!
//! 1. With `--seed-cache` (a check), copies the read-only cache template at
//!    [`CHECK_CACHE_DIR`] into the run directory's `cache`, Deno's
//!    `DENO_DIR`, so the check starts warm and writes only its own copy.
//! 2. Binds `127.0.0.1:<port>` for each `--relay` and copies every accepted
//!    connection to its Unix socket in the run's egress directory: the
//!    sandbox's network namespace has only `lo`, so this is its one way out.
//! 3. Applies Landlock to itself, then spawns Deno under a stricter ruleset.
//!    With `--preboot` Deno starts at once and loads the runtime while the
//!    sandbox waits in the pool; otherwise it starts after the activation.
//! 4. Reads one activation line from stdin, `{"files":{name:text},"stdin":text}`,
//!    writes the files into the run directory and gives Deno `stdin` (the
//!    run's context line), then closes Deno's stdin.
//! 5. Reports on its status fd (CLOEXEC; Deno never sees it), one JSON line
//!    each: `{"ready":{"landlock_abi":n}}`, then `{"exit":{"code":n}}` or
//!    `{"exit":{"signal":n}}`, or `{"error":"..."}`.
//!
//! Deno inherits stdout and stderr: the service reads its frames directly.
//! Init writes nothing to either.

use std::collections::BTreeMap;
use std::io::{BufRead, Read, Write};
use std::os::fd::{FromRawFd, OwnedFd};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use landlock::{
    ABI, Access, AccessFs, AccessNet, CompatLevel, Compatible, LandlockStatus, NetPort,
    PathBeneath, PathFd, Ruleset, RulesetAttr, RulesetCreated, RulesetCreatedAttr, Scope,
};
use serde::{Deserialize, Serialize};

use crate::bwrap::{
    CHECK_CACHE_DIR, EGRESS_DIR, RUN_DIR, RUN_SUBDIRS, SANDBOX_DENO, SANDBOX_INIT, TYPES_DIR,
};

/// The newest Landlock ABI the rulesets ask for; older kernels get what they
/// support (best effort), and the ABI in force is reported. The service's
/// self-test refuses to serve below it outside a local stack.
const LANDLOCK_ABI: ABI = ABI::V6;
/// [`LANDLOCK_ABI`] as the number a sandbox reports.
pub const REQUIRED_LANDLOCK_ABI: u8 = 6;
/// Largest activation line: routine arguments travel in the context.
const MAX_ACTIVATION_BYTES: usize = 32 << 20;
/// Devices Deno may read.
const DEVICES_READ: [&str; 2] = ["/dev/urandom", "/dev/random"];
/// The device Deno may read and write.
const DEV_NULL: &str = "/dev/null";
/// `close_range(2)`'s flag to mark the fds close-on-exec instead of closing them.
const CLOSE_RANGE_CLOEXEC: libc::c_uint = 1 << 2;
/// Largest cache template init copies (it is about 2 MiB); a bigger one
/// fails the sandbox rather than fill its scratch.
pub const MAX_SEED_BYTES: u64 = 32 << 20;
/// Deepest directory a cache template may nest.
const MAX_SEED_DEPTH: usize = 4;
/// Exit code when init itself fails (EX_SOFTWARE).
const INIT_FAILED: u8 = 70;

/// Init's command line.
#[derive(clap::Parser, Debug)]
#[command(
    name = "code_sandbox_init",
    about = "Starts a program inside a code-execution sandbox"
)]
pub struct Args {
    /// The fd to report status on.
    #[arg(long)]
    status_fd: i32,
    /// Start Deno before the activation arrives.
    #[arg(long)]
    preboot: bool,
    /// Copy the cache template at `/sandbox/check-cache` into Deno's cache.
    #[arg(long)]
    seed_cache: bool,
    /// `PORT=SOCKET`: relay 127.0.0.1:PORT to the Unix socket SOCKET.
    #[arg(long = "relay", value_parser = parse_relay)]
    relays: Vec<(u16, PathBuf)>,
    /// Deno's argv, its binary first.
    #[arg(last = true, required = true)]
    command: Vec<String>,
}

fn parse_relay(text: &str) -> Result<(u16, PathBuf), String> {
    use nom::{Parser, bytes::complete::tag, character::complete::u16 as port, combinator::rest};
    let (_, (port, _, socket)) = (port::<_, nom::error::Error<&str>>, tag("="), rest)
        .parse(text)
        .map_err(|_| format!("expected PORT=SOCKET, got {text}"))?;
    if !socket.starts_with(EGRESS_DIR) {
        return Err(format!("relay sockets live under {EGRESS_DIR}"));
    }
    Ok((port, PathBuf::from(socket)))
}

/// One line on the status fd.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Relays are bound and (with `--preboot`) Deno is starting.
    Ready {
        /// The Landlock ABI in force, 0 without Landlock.
        landlock_abi: u8,
    },
    /// Deno exited.
    Exit {
        /// How.
        status: ExitStatus,
        /// What the run directory's tmpfs held when it did.
        scratch_bytes: u64,
    },
    /// Init failed; nothing more follows.
    Error(String),
}

/// How Deno ended.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum ExitStatus {
    /// It exited with this code.
    Code(i32),
    /// A signal killed it.
    Signal(i32),
}

/// The activation line.
#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Activation {
    /// Files written into the run directory before Deno reads them.
    pub files: BTreeMap<String, String>,
    /// Written to Deno's stdin, which is then closed.
    pub stdin: String,
}

/// Whether `name` is a file name init writes: the launch seam's rule (one
/// plain name that can't leave the run directory or be hidden).
pub use code_execution_outbound::deno::launch::valid_file_name;

struct Reporter(std::fs::File);

impl Reporter {
    fn send(&mut self, status: &Status) {
        // Nothing to do if the service stopped listening: it kills us.
        if let Ok(mut line) = serde_json::to_vec(status) {
            line.push(b'\n');
            let _ = self.0.write_all(&line);
        }
    }
}

/// `code_sandbox_init`'s `main`.
pub fn main() -> ExitCode {
    let args = <Args as clap::Parser>::parse();
    // SAFETY: bwrap passed this fd open for us; nothing else owns it.
    let status = unsafe { OwnedFd::from_raw_fd(args.status_fd) };
    if rustix::io::fcntl_setfd(&status, rustix::io::FdFlags::CLOEXEC).is_err() {
        return ExitCode::from(INIT_FAILED);
    }
    let mut reporter = Reporter(std::fs::File::from(status));
    match run(&args, &mut reporter) {
        Ok(exit) => {
            reporter.send(&Status::Exit {
                status: exit,
                scratch_bytes: scratch_used(Path::new(RUN_DIR)),
            });
            match exit {
                ExitStatus::Code(code) => ExitCode::from(u8::try_from(code & 0xff).unwrap_or(1)),
                ExitStatus::Signal(signal) => {
                    ExitCode::from(u8::try_from(128 + (signal & 0x7f)).unwrap_or(1))
                }
            }
        }
        Err(error) => {
            reporter.send(&Status::Error(error));
            ExitCode::from(INIT_FAILED)
        }
    }
}

fn run(args: &Args, reporter: &mut Reporter) -> Result<ExitStatus, String> {
    if args.seed_cache {
        let mut budget = MAX_SEED_BYTES;
        seed(
            Path::new(CHECK_CACHE_DIR),
            &Path::new(RUN_DIR).join("cache"),
            0,
            &mut budget,
        )
        .map_err(|error| format!("seeding the cache: {error}"))?;
    }
    // Deno is forked before the relay thread starts, so the child's
    // pre_exec always runs in a single-threaded copy.
    let listeners = args
        .relays
        .iter()
        .map(|(port, socket)| {
            let listener = std::net::TcpListener::bind(("127.0.0.1", *port))
                .map_err(|error| format!("cannot bind relay port {port}: {error}"))?;
            listener
                .set_nonblocking(true)
                .map_err(|error| format!("relay: {error}"))?;
            Ok((listener, socket.clone()))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let libraries = library_roots();
    let ports: Vec<u16> = args.relays.iter().map(|(port, _)| *port).collect();
    let deno_rules =
        deno_ruleset(&libraries, &ports).map_err(|error| format!("landlock: {error}"))?;
    let abi = init_ruleset(&libraries, &ports)
        .and_then(|ruleset| ruleset.restrict_self().map_err(|error| error.to_string()))
        .map(|status| match status.landlock {
            LandlockStatus::Available { effective_abi, .. }
                if status.ruleset != landlock::RulesetStatus::NotEnforced =>
            {
                effective_abi as u8
            }
            _ => 0,
        })
        .map_err(|error| format!("landlock: {error}"))?;

    let mut command = std::process::Command::new(&args.command[0]);
    command
        .args(&args.command[1..])
        .current_dir(RUN_DIR)
        .stdin(std::process::Stdio::piped());
    let mut deno_rules = Some(deno_rules);
    // SAFETY: the process is single-threaded here (no runtime yet), so the
    // forked child may run ordinary code; it only makes syscalls.
    unsafe {
        command.pre_exec(move || {
            // Nothing but stdio crosses into Deno.
            // close_range(2) with CLOSE_RANGE_CLOEXEC only marks fds.
            if libc::syscall(libc::SYS_close_range, 3, u32::MAX, CLOSE_RANGE_CLOEXEC) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if let Some(rules) = deno_rules.take() {
                rules.restrict_self().map_err(std::io::Error::other)?;
            }
            Ok(())
        });
    }

    let stdin = std::io::stdin();
    let mut activation_line = Vec::new();
    let mut child = if args.preboot {
        let child = command
            .spawn()
            .map_err(|error| format!("cannot start Deno: {error}"))?;
        reporter.send(&Status::Ready { landlock_abi: abi });
        Some(child)
    } else {
        reporter.send(&Status::Ready { landlock_abi: abi });
        None
    };
    let read = stdin
        .lock()
        .take(MAX_ACTIVATION_BYTES as u64)
        .read_until(b'\n', &mut activation_line)
        .map_err(|error| format!("activation: {error}"))?;
    if read == 0 {
        return Err("no activation".to_owned());
    }
    let activation: Activation =
        serde_json::from_slice(&activation_line).map_err(|error| format!("activation: {error}"))?;
    drop(activation_line);
    write_files(Path::new(RUN_DIR), &activation.files)?;
    let mut child = match child.take() {
        Some(child) => child,
        None => command
            .spawn()
            .map_err(|error| format!("cannot start Deno: {error}"))?,
    };
    // Relays serve on their own thread from here on; nothing forks after.
    let relays = (!listeners.is_empty()).then(|| {
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_io()
                .build();
            if let Ok(runtime) = runtime {
                runtime.block_on(serve_relays(listeners));
            }
        })
    });
    if let Some(mut deno_stdin) = child.stdin.take() {
        // A Deno that exited early closes the pipe: its exit says why.
        let _ = deno_stdin.write_all(activation.stdin.as_bytes());
    }
    let status = child
        .wait()
        .map_err(|error| format!("waiting for Deno: {error}"))?;
    drop(relays);
    Ok(match (status.code(), status.signal()) {
        (Some(code), _) => ExitStatus::Code(code),
        (None, Some(signal)) => ExitStatus::Signal(signal),
        (None, None) => ExitStatus::Code(1),
    })
}

/// Copy the directories and regular files under `from` into `to` (which
/// exists), at most `budget` bytes in all; anything else is skipped.
fn seed(from: &Path, to: &Path, depth: usize, budget: &mut u64) -> Result<(), String> {
    if depth > MAX_SEED_DEPTH {
        return Err(format!("{} nests too deep", from.display()));
    }
    let entries =
        std::fs::read_dir(from).map_err(|error| format!("{}: {error}", from.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            std::fs::create_dir(&target)
                .map_err(|error| format!("{}: {error}", target.display()))?;
            seed(&entry.path(), &target, depth + 1, budget)?;
        } else if kind.is_file() {
            let size = entry.metadata().map_err(|error| error.to_string())?.len();
            *budget = budget
                .checked_sub(size)
                .ok_or_else(|| format!("the template is over {MAX_SEED_BYTES} bytes"))?;
            std::fs::copy(entry.path(), &target)
                .map_err(|error| format!("{}: {error}", target.display()))?;
        }
    }
    Ok(())
}

/// Bytes in use on the filesystem at `dir` (the run directory's tmpfs).
fn scratch_used(dir: &Path) -> u64 {
    rustix::fs::statvfs(dir).map_or(0, |stat| {
        stat.f_blocks
            .saturating_sub(stat.f_bfree)
            .saturating_mul(stat.f_frsize)
    })
}

/// Write each file atomically (temporary name, then rename) into `dir`.
fn write_files(dir: &Path, files: &BTreeMap<String, String>) -> Result<(), String> {
    for (name, contents) in files {
        if !valid_file_name(name) {
            return Err(format!("refused file name {name:?}"));
        }
        let target = dir.join(name);
        if target.exists() {
            return Err(format!("{name} already exists"));
        }
        let temporary = dir.join(format!(".{name}.tmp"));
        std::fs::write(&temporary, contents).map_err(|error| format!("writing {name}: {error}"))?;
        std::fs::rename(&temporary, &target).map_err(|error| format!("writing {name}: {error}"))?;
    }
    Ok(())
}

/// Copy each connection to a relay port to its Unix socket, until init exits.
async fn serve_relays(listeners: Vec<(std::net::TcpListener, PathBuf)>) {
    let mut tasks = tokio::task::JoinSet::new();
    for (listener, socket) in listeners {
        let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
            continue;
        };
        tasks.spawn(async move {
            loop {
                let Ok((mut inside, _)) = listener.accept().await else {
                    continue;
                };
                let socket = socket.clone();
                tokio::spawn(async move {
                    // A refused connection closes the program's side: its
                    // fetch fails as it would on any dead host.
                    if let Ok(mut outside) = tokio::net::UnixStream::connect(&socket).await {
                        let _ = tokio::io::copy_bidirectional(&mut inside, &mut outside).await;
                    }
                });
            }
        });
    }
    while tasks.join_next().await.is_some() {}
}

/// Top-level entries of the sandbox's root other than `/sandbox`, `/proc`
/// and `/dev`. The root is an empty tmpfs that bwrap filled with the library
/// closure of Deno and init (and the loader cache), so these hold exactly
/// the shared libraries Deno loads, whatever directories they live in.
fn library_roots() -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir("/") else {
        return Vec::new();
    };
    let mut roots: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| !matches!(entry.file_name().to_str(), Some("sandbox" | "proc" | "dev")))
        .map(|entry| entry.path())
        .collect();
    roots.sort();
    roots
}

fn file_rule(path: &Path, access: landlock::BitFlags<AccessFs>) -> Option<PathBeneath<PathFd>> {
    PathFd::new(path)
        .ok()
        .map(|fd| PathBeneath::new(fd, access))
}

/// Init's own ruleset (which also bounds Deno's): read the sandbox, write
/// the run directory, start Deno, and TCP only to the relay ports.
fn init_ruleset(libraries: &[PathBuf], ports: &[u16]) -> Result<RulesetCreated, String> {
    let read = AccessFs::from_read(LANDLOCK_ABI);
    let all = AccessFs::from_all(LANDLOCK_ABI);
    let mut rules = vec![
        file_rule(Path::new("/sandbox"), read),
        // Starting Deno.
        file_rule(Path::new("/sandbox/bin"), read | AccessFs::Execute),
        file_rule(Path::new(RUN_DIR), all),
        // Connecting to the relay sockets (a right of its own from ABI 9).
        file_rule(Path::new(EGRESS_DIR), all),
        file_rule(Path::new("/proc"), read),
        file_rule(Path::new("/dev"), read),
        file_rule(Path::new(DEV_NULL), AccessFs::from_file(LANDLOCK_ABI)),
    ];
    rules.extend(
        libraries
            .iter()
            .map(|path| file_rule(path, read | AccessFs::Execute)),
    );
    let mut ruleset = base_ruleset()?
        .add_rules(
            rules
                .into_iter()
                .flatten()
                .map(Ok::<_, landlock::RulesetError>),
        )
        .map_err(|error| error.to_string())?;
    // The relay ports are bound already, so init binds nothing more. Its
    // domain also bounds Deno's (domains stack), so it lets connections to
    // the relay ports through for Deno; Deno's own ruleset allows only those.
    for port in ports {
        ruleset = ruleset
            .add_rule(NetPort::new(*port, AccessNet::ConnectTcp))
            .map_err(|error| error.to_string())?;
    }
    Ok(ruleset)
}

/// Deno's ruleset: run its binary and libraries, read the run directory,
/// declarations, `/proc` and the random devices, write only the run
/// directory's `cache`, `tmp` and `home` and `/dev/null`, connect only to the
/// relay ports, bind nothing, and reach no abstract socket or signal outside.
fn deno_ruleset(libraries: &[PathBuf], ports: &[u16]) -> Result<RulesetCreated, String> {
    let read = AccessFs::from_read(LANDLOCK_ABI);
    let file = AccessFs::from_file(LANDLOCK_ABI);
    let all = AccessFs::from_all(LANDLOCK_ABI);
    let execute = (file & read) | AccessFs::Execute;
    let mut rules = vec![
        file_rule(Path::new(SANDBOX_DENO), execute),
        file_rule(Path::new(SANDBOX_INIT), execute),
        file_rule(Path::new(RUN_DIR), read),
        file_rule(Path::new(TYPES_DIR), read),
        file_rule(Path::new("/proc"), read),
        file_rule(Path::new(DEV_NULL), file),
    ];
    rules.extend(
        DEVICES_READ
            .iter()
            .map(|path| file_rule(Path::new(path), file & read)),
    );
    rules.extend(
        RUN_SUBDIRS
            .iter()
            .map(|dir| file_rule(&Path::new(RUN_DIR).join(dir), all)),
    );
    rules.extend(
        libraries
            .iter()
            .map(|path| file_rule(path, read | AccessFs::Execute)),
    );
    let mut ruleset = base_ruleset()?
        .add_rules(
            rules
                .into_iter()
                .flatten()
                .map(Ok::<_, landlock::RulesetError>),
        )
        .map_err(|error| error.to_string())?;
    for port in ports {
        ruleset = ruleset
            .add_rule(NetPort::new(*port, AccessNet::ConnectTcp))
            .map_err(|error| error.to_string())?;
    }
    Ok(ruleset)
}

fn base_ruleset() -> Result<RulesetCreated, String> {
    Ruleset::default()
        .set_compatibility(CompatLevel::BestEffort)
        .handle_access(AccessFs::from_all(LANDLOCK_ABI))
        .and_then(|ruleset| ruleset.handle_access(AccessNet::from_all(LANDLOCK_ABI)))
        .and_then(|ruleset| ruleset.scope(Scope::from_all(LANDLOCK_ABI)))
        .and_then(Ruleset::create)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod test;
