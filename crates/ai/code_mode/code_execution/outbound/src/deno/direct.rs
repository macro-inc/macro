//! The in-process launcher: Deno straight on the host, as a child of this
//! process, for local development and tests. Programs are confined by Deno's
//! permission flags alone, so deployed hosts run them in a sandbox instead.

use super::exit::{self, Sampled};
use super::launch::{
    EgressListener, EgressListeners, ExitReport, LaunchError, Launched, Launcher, Layout, LimitHit,
    ProcessIo, Profile, RunFile, deno_argv, runtime_files, valid_file_name,
};
use async_trait::async_trait;
use code_execution_environment_core::Priority;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::process::{Child, Command};
use tokio::task::JoinHandle;

/// Niceness of background programs: below the host, above idle work.
const BACKGROUND_NICENESS: i32 = 10;
/// How long a process whose streams have closed gets to exit by itself
/// before it is killed: one that answered is exiting already.
const EXIT_GRACE: Duration = Duration::from_millis(250);

/// Launches Deno as a child of this process, in a fresh directory under its
/// scratch root, with its SDK forwarder and module proxy on loopback ports.
pub struct DirectLauncher {
    binary: PathBuf,
    scratch: PathBuf,
    types: PathBuf,
    heap_mb: u32,
    /// npm packages modules imported, shared by runs so each downloads once.
    npm_cache: PathBuf,
}

impl DirectLauncher {
    /// Validate the pinned Deno at `binary`, prepare `scratch` and write the
    /// check declarations under it. Programs get a `heap_mb` MiB V8 heap.
    #[tracing::instrument(skip_all, err)]
    pub async fn new(
        binary: PathBuf,
        scratch: PathBuf,
        heap_mb: u32,
    ) -> Result<Self, rootcause::Report> {
        super::valid_heap(heap_mb)?;
        let binary = super::pinned_deno(binary).await?;
        tokio::fs::create_dir_all(&scratch).await?;
        let scratch = tokio::fs::canonicalize(scratch).await?;
        let types = scratch.join("types");
        let written = types.clone();
        tokio::task::spawn_blocking(move || super::launch::write_check_types(&written))
            .await
            .map_err(|_| rootcause::report!("writing the check declarations stopped"))??;
        Ok(Self {
            binary,
            npm_cache: scratch.join("npm"),
            scratch,
            types,
            heap_mb,
        })
    }
}

/// A fresh loopback port, and its `host:port`.
async fn loopback() -> std::io::Result<(TcpListener, String)> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let address = listener.local_addr()?.to_string();
    Ok((listener, address))
}

fn internal(error: impl std::fmt::Display) -> LaunchError {
    LaunchError::Internal(rootcause::report!("{error}"))
}

#[async_trait]
impl Launcher for DirectLauncher {
    async fn launch(
        &self,
        profile: Profile,
        priority: Priority,
        max_cpu: Option<Duration>,
    ) -> Result<Box<dyn Launched>, LaunchError> {
        let directory = tempfile::Builder::new()
            .prefix(if profile == Profile::Check {
                "check-"
            } else {
                "run-"
            })
            .tempdir_in(&self.scratch)
            .map_err(internal)?;
        let root = directory.path().to_owned();
        for path in ["tmp", "home", "cache"] {
            tokio::fs::create_dir(root.join(path))
                .await
                .map_err(internal)?;
        }
        for file in runtime_files(profile) {
            tokio::fs::write(root.join(&file.name), file.contents)
                .await
                .map_err(internal)?;
        }
        let mut listeners = EgressListeners::default();
        let mut layout = Layout {
            run_dir: root.clone(),
            types_dir: None,
            sdk_address: None,
            module_address: None,
        };
        if profile == Profile::Check {
            layout.types_dir = Some(self.types.clone());
        } else {
            let (sdk, address) = loopback().await.map_err(internal)?;
            listeners.sdk = Some(EgressListener::Tcp(sdk));
            layout.sdk_address = Some(address);
        }
        if profile == Profile::AttendedWithModule {
            let (module, address) = loopback().await.map_err(internal)?;
            listeners.module = Some(EgressListener::Tcp(module));
            layout.module_address = Some(address);
            // Deno downloads a module's npm imports itself, into the cache
            // runs share, and loads them without the worker's read
            // permission.
            tokio::fs::create_dir_all(&self.npm_cache)
                .await
                .map_err(internal)?;
            tokio::fs::symlink(&self.npm_cache, root.join("cache").join("npm"))
                .await
                .map_err(internal)?;
        }
        Ok(Box::new(DirectProcess {
            binary: self.binary.clone(),
            heap_mb: self.heap_mb,
            profile,
            priority,
            max_cpu,
            layout,
            listeners: Some(listeners),
            child: None,
            directory: Some(directory),
        }))
    }
}

/// One Deno child and its directory.
struct DirectProcess {
    binary: PathBuf,
    heap_mb: u32,
    profile: Profile,
    priority: Priority,
    max_cpu: Option<Duration>,
    layout: Layout,
    listeners: Option<EgressListeners>,
    child: Option<Running>,
    /// Removed once the child is reaped.
    directory: Option<tempfile::TempDir>,
}

/// A started child, and what procfs has shown of it.
struct Running {
    child: Child,
    pid: Option<u32>,
    spawned: tokio::time::Instant,
    sampled: Arc<Mutex<Sampled>>,
    sampler: JoinHandle<()>,
}

impl Drop for Running {
    fn drop(&mut self) {
        // A process dropped without `finish` stops being sampled too.
        self.sampler.abort();
    }
}

impl DirectProcess {
    fn command(&self, root: &Path) -> Command {
        let mut command = Command::new(&self.binary);
        // No APP_SECRETS_JSON, AWS credentials, inspector flags, proxy settings,
        // startup hooks, PATH, or shared caches can reach generated code.
        command
            .env_clear()
            .env("DENO_DIR", root.join("cache"))
            .env("HOME", root.join("home"))
            .env("TMPDIR", root.join("tmp"))
            .env("DENO_NO_UPDATE_CHECK", "1")
            .env("NO_COLOR", "1")
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command
    }
}

#[async_trait]
impl Launched for DirectProcess {
    fn layout(&self) -> &Layout {
        &self.layout
    }

    fn egress(&mut self) -> EgressListeners {
        self.listeners.take().unwrap_or_default()
    }

    async fn start(
        &mut self,
        files: Vec<RunFile>,
        stdin: Vec<u8>,
        check_args: Option<Vec<String>>,
    ) -> Result<ProcessIo, LaunchError> {
        if self.child.is_some() {
            return Err(internal("the process has already started"));
        }
        let root = self.layout.run_dir.clone();
        for file in files {
            if !valid_file_name(&file.name) {
                return Err(internal("invalid run file name"));
            }
            tokio::fs::write(root.join(&file.name), file.contents)
                .await
                .map_err(internal)?;
        }
        let mut command = self.command(&root);
        command.args(deno_argv(self.profile, &self.layout, self.heap_mb));
        if let Some(names) = check_args {
            if names.iter().any(|name| !valid_file_name(name)) {
                return Err(internal("invalid check file name"));
            }
            command.args(names);
        }
        let mut child = command.spawn().map_err(internal)?;
        let spawned = tokio::time::Instant::now();
        let pid = child.id();
        if let Err(error) = limit(pid, self.priority, self.max_cpu) {
            let _ = child.start_kill();
            let _ = child.wait().await;
            return Err(error);
        }
        let (Some(mut input), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            let _ = child.start_kill();
            let _ = child.wait().await;
            return Err(internal("the child's pipes are missing"));
        };
        let sampled = Arc::new(Mutex::new(Sampled::default()));
        let sampler = tokio::spawn(sample(pid, Arc::clone(&sampled)));
        self.child = Some(Running {
            child,
            pid,
            spawned,
            sampled,
            sampler,
        });
        // Credentials travel once through the private pipe, never argv or a
        // file; a child that exits before reading it fails its run on its
        // own.
        if !stdin.is_empty() {
            input.write_all(&stdin).await.map_err(internal)?;
        }
        drop(input);
        Ok(ProcessIo {
            stdout: Box::new(stdout),
            stderr: Box::new(stderr),
        })
    }

    async fn finish(&mut self) -> ExitReport {
        let Some(mut running) = self.child.take() else {
            drop(self.directory.take());
            return ExitReport::default();
        };
        running.sampler.abort();
        // Its CPU time stays readable until it is reaped.
        let mut sampled = *running
            .sampled
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(pid) = running.pid {
            sampled.sample(pid);
        }
        let exited = tokio::time::timeout(EXIT_GRACE, running.child.wait()).await;
        let killed = !matches!(exited, Ok(Ok(_)));
        let status = match exited {
            Ok(Ok(status)) => Some(status),
            _ => {
                let _ = running.child.start_kill();
                running.child.wait().await.ok()
            }
        };
        // Drop the directory only after the process is reaped.
        drop(self.directory.take());
        let Some(status) = status else {
            return ExitReport::default();
        };
        let usage = exit::usage(status, running.spawned.elapsed(), sampled, killed);
        let limit_hit =
            (usage.signal == Some(rustix::process::Signal::XCPU.as_raw())).then_some(LimitHit::Cpu);
        ExitReport { usage, limit_hit }
    }
}

/// Sample the child's procfs entries every [`exit::SAMPLE_INTERVAL`] until
/// aborted: its peak memory is gone once it exits.
async fn sample(pid: Option<u32>, sampled: Arc<Mutex<Sampled>>) {
    let Some(pid) = pid else {
        return;
    };
    let mut ticks = tokio::time::interval(exit::SAMPLE_INTERVAL);
    loop {
        ticks.tick().await;
        let mut seen = *sampled.lock().unwrap_or_else(PoisonError::into_inner);
        // procfs reads are served from memory, so a plain read never waits
        // for long.
        seen.sample(pid);
        *sampled.lock().unwrap_or_else(PoisonError::into_inner) = seen;
    }
}

/// Apply the per-process limits to a child that has just started: its CPU
/// time, and a background run's lower priority.
fn limit(
    pid: Option<u32>,
    priority: Priority,
    max_cpu: Option<Duration>,
) -> Result<(), LaunchError> {
    let pid = pid
        .and_then(|id| i32::try_from(id).ok())
        .and_then(rustix::process::Pid::from_raw)
        .ok_or_else(|| internal("child has no pid"))?;
    if let Some(cpu) = max_cpu {
        // The soft limit sends SIGXCPU, which stops Deno; the hard limit a
        // second later is the kernel's SIGKILL backstop.
        let seconds = cpu.as_secs();
        rustix::process::prlimit(
            Some(pid),
            rustix::process::Resource::Cpu,
            rustix::process::Rlimit {
                current: Some(seconds),
                maximum: Some(seconds + 1),
            },
        )
        .map_err(internal)?;
    }
    if priority == Priority::Background {
        rustix::process::setpriority_process(Some(pid), BACKGROUND_NICENESS).map_err(internal)?;
    }
    Ok(())
}
