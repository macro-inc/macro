//! The seam between the Deno runtime (frames, redaction, audit, egress) and
//! where its process runs: straight on the host, or in a sandbox.
//!
//! The runtime asks a [`Launcher`] for a process of a [`Profile`], serves the
//! egress listeners it hands back, starts it with the run's files and context,
//! reads its output and finally reaps it for an [`ExitReport`]. Both launchers
//! build Deno's command line with [`deno_argv`], so its permissions are the
//! same wherever it runs.

use async_trait::async_trait;
use code_execution_environment_core::{Priority, ProcessUsage};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::AsyncRead;

#[cfg(test)]
mod test;

/// What a process is for, which decides its files, permissions and limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Profile {
    /// An agent's or a person's program, with the SDK and Handlebars.
    Attended,
    /// A routine step: the SDK only, nobody watching.
    Unattended,
    /// An attended program with an untrusted module, which may import npm
    /// packages and reach the public internet through its proxy.
    AttendedWithModule,
    /// `deno check` of a program's files, which runs nothing.
    Check,
}

impl Profile {
    /// The run profile for a program.
    pub fn for_run(unattended: bool, module: bool) -> Self {
        match (unattended, module) {
            (true, _) => Self::Unattended,
            (false, true) => Self::AttendedWithModule,
            (false, false) => Self::Attended,
        }
    }
}

/// Chooses where a run's process lives and boots it.
///
/// `#[async_trait]` because the runtime holds launchers and launched
/// processes as trait objects.
#[async_trait]
pub trait Launcher: Send + Sync + 'static {
    /// A process for `profile`, booted (or taken warm) and waiting for its run.
    async fn launch(
        &self,
        profile: Profile,
        priority: Priority,
        max_cpu: Option<Duration>,
    ) -> Result<Box<dyn Launched>, LaunchError>;
}

/// One launched process, used for exactly one run and then reaped.
#[async_trait]
pub trait Launched: Send {
    /// The paths and addresses the runtime puts in Deno's argv and context.
    fn layout(&self) -> &Layout;

    /// The listeners the runtime serves this run's egress on. The first call
    /// takes them; later calls return none.
    fn egress(&mut self) -> EgressListeners;

    /// Write `files` into [`Layout::run_dir`], start the process (appending
    /// `check_args`, a check's file names, to its argv) and write `stdin`, the
    /// context line, to it, then close it. Credentials travel only this way,
    /// never argv or a file.
    async fn start(
        &mut self,
        files: Vec<RunFile>,
        stdin: Vec<u8>,
        check_args: Option<Vec<String>>,
    ) -> Result<ProcessIo, LaunchError>;

    /// Kill the process if it still runs, reap it and everything it started,
    /// and report how it ended. Called on every exit path, exactly once.
    async fn finish(&mut self) -> ExitReport;
}

/// Where a launched process's files and egress are, as Deno sees them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// The directory Deno runs in and may read: the run's files go here, and
    /// the runtime files (`bootstrap.mjs`, `sdk.mjs`, `imports.json`, ...)
    /// are already in it.
    pub run_dir: PathBuf,
    /// A check's declarations root, holding the SDK and Handlebars types and
    /// `check.json`; `None` for run profiles.
    pub types_dir: Option<PathBuf>,
    /// `host:port` the program's SDK requests go to (its forwarder); `None`
    /// for a check.
    pub sdk_address: Option<String>,
    /// `host:port` of the module's proxy, for [`Profile::AttendedWithModule`].
    pub module_address: Option<String>,
}

/// A listener the runtime serves one egress route on.
#[derive(Debug)]
pub enum EgressListener {
    /// A loopback TCP port (the direct launcher).
    Tcp(tokio::net::TcpListener),
    /// A Unix socket a sandbox's relay connects to.
    Unix(tokio::net::UnixListener),
}

/// The egress routes a launched process may reach.
#[derive(Debug, Default)]
pub struct EgressListeners {
    /// The SDK forwarder, at [`Layout::sdk_address`].
    pub sdk: Option<EgressListener>,
    /// The module's proxy, at [`Layout::module_address`].
    pub module: Option<EgressListener>,
    /// npm downloads for a module's imports.
    pub npm: Option<EgressListener>,
}

/// A file written into [`Layout::run_dir`] before the process starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunFile {
    /// Its name, without directories (`main.ts`, `module.ts`, a check's
    /// `step_0.ts`); a launcher refuses any other shape.
    pub name: String,
    /// Its contents.
    pub contents: String,
}

/// A started process's output streams.
pub struct ProcessIo {
    /// Deno's stdout: the run's frames, or a check's report.
    pub stdout: Box<dyn AsyncRead + Send + Unpin>,
    /// Deno's stderr: raw diagnostics.
    pub stderr: Box<dyn AsyncRead + Send + Unpin>,
}

/// How a launched process ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExitReport {
    /// Exit status and what it used.
    pub usage: ProcessUsage,
    /// The limit that stopped it, when one did, as the launcher observed it
    /// out of band (never from the exit code).
    pub limit_hit: Option<LimitHit>,
}

/// A resource limit that ended a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitHit {
    /// It ran out of memory.
    Memory,
    /// It used up its CPU time.
    Cpu,
    /// It started too many processes or threads.
    Pids,
    /// It filled its scratch space.
    Scratch,
}

/// A process that couldn't be launched or started.
#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    /// Every slot is taken.
    #[error("no process slot is free")]
    Busy,
    /// The launcher isn't ready (its runtime or sandbox is missing).
    #[error("the launcher is unavailable")]
    Unavailable,
    /// Launching failed.
    #[error("launching the process failed")]
    Internal(rootcause::Report),
}

/// Files in [`Layout::run_dir`] a run starts from and a check reads.
const BOOTSTRAP: &str = "bootstrap.mjs";
pub(super) const IMPORT_MAP: &str = "imports.json";
/// The checker's configuration, in [`Layout::types_dir`].
pub(super) const CHECK_CONFIG: &str = "check.json";

/// The runtime's own files a run's [`Layout::run_dir`] holds before the
/// run's files arrive: the bootstrap and the modules it loads, the SDK,
/// the backstop and its kind table, and the profile's import map; with a
/// module, its worker's host and setup too. A check has none: its files
/// all come with it.
pub fn runtime_files(profile: Profile) -> Vec<RunFile> {
    let file = |name: &str, contents: &str| RunFile {
        name: name.to_owned(),
        contents: contents.to_owned(),
    };
    if profile == Profile::Check {
        return Vec::new();
    }
    let mut files = vec![
        file(BOOTSTRAP, super::BOOTSTRAP),
        file("sdk.mjs", code_mode_assets::SDK),
        file("handlebars.mjs", code_mode_assets::HANDLEBARS),
        file("timers.mjs", super::TIMERS),
        file("unavailable.mjs", super::UNAVAILABLE),
        file("plain.mjs", super::PLAIN),
        // Loaded only by a permission-gated run, which a pre-booted process
        // can't know it will be.
        file("backstop.mjs", super::BACKSTOP),
        file("kinds.json", code_mode_assets::KINDS),
        RunFile {
            name: IMPORT_MAP.to_owned(),
            contents: super::import_map(profile == Profile::Unattended),
        },
    ];
    if profile == Profile::AttendedWithModule {
        files.push(file("module_host.mjs", super::MODULE_HOST));
        files.push(file("module_setup.mjs", super::MODULE_SETUP));
    }
    files
}

/// Write the declarations a check reads into `dir`, the
/// [`Layout::types_dir`] of every check: the SDK's and Handlebars', and the
/// checker's configuration. Their fingerprint, which a check reports.
/// Called once at startup.
pub fn write_check_types(dir: &Path) -> Result<String, rootcause::Report> {
    super::check::write_types(dir)
}

/// Whether `name` may name a [`RunFile`]: one plain file name, which can't
/// leave [`Layout::run_dir`] or be hidden.
pub fn valid_file_name(name: &str) -> bool {
    let mut characters = name.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphanumeric() || first == '_')
        && characters.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

/// Deno's arguments (after the binary) for `profile`: today's permission
/// flags plus `--jitless`, with a `heap_mb` MiB V8 heap. A check's are the
/// `deno check` arguments up to its file names, which the launcher appends
/// (`check_args`); a check ignores `heap_mb`.
pub fn deno_argv(profile: Profile, layout: &Layout, heap_mb: u32) -> Vec<OsString> {
    let run_dir = &layout.run_dir;
    let import_map = flag("--import-map=", run_dir.join(IMPORT_MAP).into_os_string());
    if profile == Profile::Check {
        let config = layout.types_dir.as_ref().map_or_else(
            || run_dir.join(CHECK_CONFIG),
            |types| types.join(CHECK_CONFIG),
        );
        return vec![
            "check".into(),
            "--quiet".into(),
            flag("--config=", config.into_os_string()),
            // Nothing a check reads comes from outside the files it is given.
            "--no-lock".into(),
            "--no-remote".into(),
            "--no-npm".into(),
            "--unstable-sloppy-imports".into(),
            import_map,
        ];
    }
    let module = profile == Profile::AttendedWithModule;
    let mut argv: Vec<OsString> = vec![
        "run".into(),
        "--no-prompt".into(),
        "--no-config".into(),
        "--no-lock".into(),
        "--no-remote".into(),
    ];
    // The module's worker gets its own permissions and may import npm
    // packages; nothing else may.
    argv.push(
        if module {
            "--unstable-worker-options"
        } else {
            "--no-npm"
        }
        .into(),
    );
    argv.extend(
        [
            "--deny-write",
            "--deny-env",
            "--deny-run",
            "--deny-ffi",
            "--deny-sys",
            "--deny-import",
        ]
        .map(OsString::from),
    );
    let destinations: BTreeSet<&str> = layout
        .sdk_address
        .iter()
        .chain(layout.module_address.iter().filter(|_| module))
        .map(String::as_str)
        .collect();
    argv.push(if destinations.is_empty() {
        "--deny-net".into()
    } else {
        format!(
            "--allow-net={}",
            destinations.into_iter().collect::<Vec<_>>().join(",")
        )
        .into()
    });
    argv.push(flag("--allow-read=", run_dir.clone().into_os_string()));
    argv.push(import_map);
    argv.push(format!("--v8-flags=--max-old-space-size={heap_mb},--jitless").into());
    argv.push(run_dir.join(BOOTSTRAP).into_os_string());
    argv
}

/// `name` followed by a path that may not be UTF-8.
fn flag(name: &str, value: OsString) -> OsString {
    let mut flag = OsString::from(name);
    flag.push(value);
    flag
}
