//! The Deno runtime: a program's frames, token redaction, audit, dry-run
//! catalog, egress and type checks, over a [`Launcher`] that decides where
//! its process runs ([`DirectLauncher`] on the host, or a sandbox).

use async_trait::async_trait;
use code_execution_core::operations;
use code_execution_environment_core::{
    CheckError, CheckReport, CheckRequest, ExceededLimit, ExecutionEnvironment, ExecutionFailure,
    FailureCode, Finished, Frame, Frames, LogLevel, MethodAudit, Outcome, ProcessUsage, RunContext,
    RunLimits, RunRequest, StartError,
};
use futures::StreamExt;
use launch::{LaunchError, Launched, Launcher, LimitHit, ProcessIo, Profile, RunFile};
use secret_masking::{KnownSecret, Masker};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use tokio::{io::AsyncRead, process::Command, sync::mpsc, time::Instant};
use tokio_util::{
    codec::{FramedRead, LinesCodec},
    sync::CancellationToken,
    task::TaskTracker,
};
use tracing::Instrument;

const BOOTSTRAP: &str = include_str!("deno/bootstrap.mjs");
const BACKSTOP: &str = include_str!("deno/backstop.mjs");
const TIMERS: &str = include_str!("deno/timers.mjs");
const UNAVAILABLE: &str = include_str!("deno/unavailable.mjs");
const PLAIN: &str = include_str!("deno/plain.mjs");
const MODULE_HOST: &str = include_str!("deno/module_host.mjs");
const MODULE_SETUP: &str = include_str!("deno/module_setup.mjs");
/// Node built-ins a program may import: none opens a connection or a process,
/// or loads another built-in. `process` and `module` must stay out: their named
/// exports (`getBuiltinModule`, `createRequire`) load any built-in, past both
/// this map and the bootstrap's removals.
const NODE_ALLOWED: &[&str] = &[
    "assert",
    "assert/strict",
    "async_hooks",
    "buffer",
    "console",
    "crypto",
    "events",
    "path",
    "path/posix",
    "path/win32",
    "perf_hooks",
    "punycode",
    "querystring",
    "stream",
    "stream/consumers",
    "stream/promises",
    "stream/web",
    "string_decoder",
    "sys",
    "url",
    "util",
    "util/types",
    "zlib",
];
/// Every Node built-in the pinned Deno resolves: its `builtinModules` (see the
/// test), plus `_http_client` and `_http_incoming`, which it doesn't have but a
/// newer Deno resolves without listing.
const NODE_BUILTINS: &[&str] = &[
    "_http_agent",
    "_http_client",
    "_http_common",
    "_http_incoming",
    "_http_outgoing",
    "_http_server",
    "_stream_duplex",
    "_stream_passthrough",
    "_stream_readable",
    "_stream_transform",
    "_stream_writable",
    "_tls_common",
    "_tls_wrap",
    "assert",
    "assert/strict",
    "async_hooks",
    "buffer",
    "child_process",
    "cluster",
    "console",
    "constants",
    "crypto",
    "dgram",
    "diagnostics_channel",
    "dns",
    "dns/promises",
    "domain",
    "events",
    "fs",
    "fs/promises",
    "http",
    "http2",
    "https",
    "inspector",
    "inspector/promises",
    "module",
    "net",
    "os",
    "path",
    "path/posix",
    "path/win32",
    "perf_hooks",
    "process",
    "punycode",
    "querystring",
    "readline",
    "readline/promises",
    "repl",
    "sqlite",
    "stream",
    "stream/consumers",
    "stream/promises",
    "stream/web",
    "string_decoder",
    "sys",
    "test",
    "test/reporters",
    "timers",
    "timers/promises",
    "tls",
    "trace_events",
    "tty",
    "url",
    "util",
    "util/types",
    "v8",
    "vm",
    "wasi",
    "worker_threads",
    "zlib",
];

/// Every program's requests go through the bootstrap's `fetch`, which marks
/// them as the program's (`x-macro-code-execution`) so an API can tell them
/// from the person's own. Any other Node built-in could open its own
/// connection with the run's token unmarked, so every built-in not in
/// [`NODE_ALLOWED`] resolves to unavailable.mjs, which throws. Timer modules,
/// and an attended program's worker modules, resolve to timers.mjs, which
/// refuses to sleep; see bootstrap.mjs. A bare allowed name (`crypto`) resolves
/// as its `node:` form.
fn import_map(unattended: bool) -> String {
    let mut imports = serde_json::Map::new();
    imports.insert("@macro-inc/sdk".into(), "./sdk.mjs".into());
    if !unattended {
        imports.insert("handlebars".into(), "./handlebars.mjs".into());
    }
    for &name in NODE_BUILTINS {
        let target = match name {
            _ if NODE_ALLOWED.contains(&name) => {
                imports.insert(name.into(), format!("node:{name}").into());
                continue;
            }
            "timers" | "timers/promises" => "./timers.mjs",
            "worker_threads" if !unattended => "./timers.mjs",
            _ => "./unavailable.mjs",
        };
        imports.insert(format!("node:{name}"), target.into());
        imports.insert(name.into(), target.into());
    }
    serde_json::json!({ "imports": imports }).to_string()
}
/// Runtime version pinned by the container and checked at startup.
pub const DENO_VERSION: &str = "2.9.6";

/// What a program that ran out of memory should do instead.
const OUT_OF_MEMORY_ADVICE: &str = concat!(
    "Read smaller pages, keep only the fields you need, ",
    "and handle each page before reading the next"
);

/// Frames buffered between a run and its reader.
const FRAME_BUFFER: usize = 64;
/// The file names a run's own files take in its directory.
const PROGRAM_FILE: &str = "main.ts";
const MODULE_FILE: &str = "module.ts";
const MODULE_CONFIG_FILE: &str = "module_config.json";

/// Runs programs and checks in Deno processes a [`Launcher`] provides.
/// Deno owns the permission boundary; the launcher owns where the process
/// lives and what it may use; this owns the run's protocol.
pub struct DenoEnvironment<L> {
    launcher: L,
    heap_mb: u32,
    /// The fingerprint of the SDK declarations checks run against.
    fingerprint: String,
    /// Forwards runs' requests, its connections kept warm across runs. It
    /// follows no redirects: a redirect is the host's answer to the program.
    egress: reqwest::Client,
    /// What a module's network may reach; `None` when Macro's service URLs
    /// couldn't be read at startup, when every run with a module (only
    /// agent permissions' gated runs have one) is refused.
    module_egress: Option<ModuleEgressPolicy>,
    /// What Macro's hosts resolve to, which a module may not reach either.
    macro_addresses: std::sync::Arc<module_egress::MacroAddresses>,
    /// Runs still being reaped.
    tasks: TaskTracker,
}

impl<L: Launcher> DenoEnvironment<L> {
    /// Run programs in `launcher`'s processes, whose V8 heap is `heap_mb`
    /// MiB (as the launcher was told), which the out-of-memory message
    /// names.
    pub fn new(launcher: L, heap_mb: u32) -> Result<Self, rootcause::Report> {
        valid_heap(heap_mb)?;
        // Only modules use it, and only agent permissions' gated runs have
        // one: a failure here refuses those runs, never the environment.
        let module_egress = ModuleEgressPolicy::macro_hosts()
            .inspect_err(|error| {
                tracing::error!(error = %error, "could not read Macro's service URLs; programs with a module are refused");
            })
            .ok();
        // No overall timeout: a response may stream for as long as the run
        // lasts, and the run's end stops its forwarder.
        let egress = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(std::time::Duration::from_secs(5))
            .build()
            .map_err(|error| rootcause::report!("could not build the egress client: {error}"))?;
        Ok(Self {
            launcher,
            heap_mb,
            fingerprint: code_execution_core::sdk_fingerprint().to_owned(),
            egress,
            module_egress,
            macro_addresses: std::sync::Arc::default(),
            tasks: TaskTracker::new(),
        })
    }

    /// Let modules reach what `policy` allows instead of the public internet
    /// less Macro's hosts.
    pub fn with_module_egress(mut self, policy: ModuleEgressPolicy) -> Self {
        self.module_egress = Some(policy);
        self
    }

    /// Wait for every run's process to be reaped, its stream dropped or not.
    pub async fn shutdown(&self) {
        self.tasks.close();
        self.tasks.wait().await;
        self.tasks.reopen();
    }
}

/// The heap a program may have, in MiB.
fn valid_heap(heap_mb: u32) -> Result<(), rootcause::Report> {
    if !(32..=1024).contains(&heap_mb) {
        return Err(rootcause::report!(
            "Deno heap must be between 32 and 1024 MiB"
        ));
    }
    Ok(())
}

/// Every SDK host's base URL must be a plain http(s) origin: the program's
/// fetch sends each one's requests to the forwarder.
fn valid_hosts(hosts: &BTreeMap<String, String>) -> bool {
    hosts.iter().all(|(service, base)| {
        !service.is_empty()
            && service
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            && url::Url::parse(base).is_ok_and(|url| {
                matches!(url.scheme(), "http" | "https")
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.host_str().is_some()
            })
    })
}

#[async_trait]
impl<L: Launcher> ExecutionEnvironment for DenoEnvironment<L> {
    async fn run(
        &self,
        request: RunRequest,
        cancel: CancellationToken,
    ) -> Result<Frames, StartError> {
        let RunRequest {
            run_id: _,
            program,
            context,
            limits,
        } = request;
        if program.module.is_some() && context.unattended.is_some() {
            return Err(StartError::InvalidRequest(
                "an unattended program can't have a module",
            ));
        }
        if !valid_hosts(&context.endpoints.hosts) {
            return Err(StartError::InvalidRequest("invalid SDK hosts"));
        }
        let profile = Profile::for_run(context.unattended.is_some(), program.module.is_some());
        let deadline = Instant::now() + limits.deadline;
        let launched = self
            .launcher
            .launch(profile, limits.priority, limits.max_cpu)
            .await
            .map_err(|error| match error {
                LaunchError::Busy => StartError::Busy,
                LaunchError::Unavailable => StartError::Unavailable,
                LaunchError::Internal(report) => {
                    tracing::error!(error = ?report, "could not launch a run's process");
                    StartError::Unavailable
                }
            })?;
        let (sender, receiver) = mpsc::channel(FRAME_BUFFER);
        // Dropping the stream drops the guard, which kills and reaps the
        // run's process without a last frame.
        let abandoned = CancellationToken::new();
        let guard = abandoned.clone().drop_guard();
        let run = Run {
            program,
            context,
            limits,
            deadline,
            module_egress: self.module_egress.clone(),
            macro_addresses: std::sync::Arc::clone(&self.macro_addresses),
            egress: self.egress.clone(),
            heap_mb: self.heap_mb,
            // The run's trace context: its egress requests' spans parent on it.
            trace: egress::run_context(),
        };
        self.tasks.spawn(
            run.drive(launched, sender, cancel, abandoned)
                .instrument(tracing::Span::current()),
        );
        let frames = futures::stream::unfold((receiver, guard), |(mut receiver, guard)| async {
            let frame = receiver.recv().await?;
            Some((frame, (receiver, guard)))
        });
        Ok(frames.boxed())
    }

    async fn check(&self, request: CheckRequest) -> Result<CheckReport, CheckError> {
        self.check_files(request).await
    }
}

/// One run, as its task drives it.
struct Run {
    program: code_execution_environment_core::Program,
    context: RunContext,
    limits: RunLimits,
    deadline: Instant,
    module_egress: Option<ModuleEgressPolicy>,
    macro_addresses: std::sync::Arc<module_egress::MacroAddresses>,
    egress: reqwest::Client,
    heap_mb: u32,
    trace: opentelemetry::Context,
}

/// How a run's bridge ended before its process did.
enum Cut {
    /// Cancelled, or past the deadline: this outcome.
    Ended(Outcome),
    /// Its reader is gone: no last frame.
    Abandoned,
}

impl Run {
    /// Serve the run's egress, start its process, bridge its frames, then
    /// reap it and send the last frame (unless its reader is gone).
    async fn drive(
        self,
        mut launched: Box<dyn Launched>,
        sender: mpsc::Sender<Frame>,
        cancel: CancellationToken,
        abandoned: CancellationToken,
    ) {
        let mut audit = self
            .program
            .approved_methods
            .as_ref()
            .map(|_| AuditFrames::default());
        let mut answered = false;
        let mut summarized_from_bytes = None;
        let mut egress = Vec::new();
        let bridged = {
            let work = async {
                let started = self.start(launched.as_mut(), &mut egress).await?;
                let (io, module) = started;
                let answer = bridge(&self, module.as_ref(), audit.as_mut(), io, &sender).await?;
                answered = answer.is_some();
                Ok(answer.map(|answer| {
                    summarized_from_bytes = answer.summarized_from_bytes;
                    answer.outcome
                }))
            };
            tokio::select! {
                biased;
                _ = abandoned.cancelled() => Err(Cut::Abandoned),
                _ = cancel.cancelled() => Err(Cut::Ended(Outcome::Cancelled)),
                _ = tokio::time::sleep_until(self.deadline) => Err(Cut::Ended(Outcome::TimedOut)),
                result = work => result.map_err(|failure: ExecutionFailure| Cut::Ended(failure.into())),
            }
        };
        let report = launched.finish().await;
        for task in egress {
            task.stop().await;
        }
        let outcome = match bridged {
            Err(Cut::Abandoned) => return,
            Err(Cut::Ended(outcome)) => outcome,
            Ok(candidate) => self.judge(candidate, &report.usage, report.limit_hit),
        };
        let out_of_memory = matches!(
            &outcome,
            Outcome::Failed { error } if matches!(error.exceeded, Some(ExceededLimit::Memory { .. }))
        );
        exit::warn_if_abnormal(&report.usage, answered, out_of_memory);
        if let Some(audit) = &audit {
            audit.warn();
        }
        let finished = Frame::Finished(Finished {
            outcome,
            audit: audit.map(|audit| audit.audit),
            usage: Some(report.usage),
            result_summarized_from_bytes: summarized_from_bytes,
        });
        // A reader that left meanwhile gets nothing; the process is reaped.
        let _ = sender.send(finished).await;
    }

    /// The outcome of a process that closed its streams: its answer, unless
    /// a limit stopped it or it didn't end the way a finished program does.
    fn judge(
        &self,
        candidate: Option<Outcome>,
        usage: &ProcessUsage,
        limit_hit: Option<LimitHit>,
    ) -> Outcome {
        let trap = usage.signal == Some(rustix::process::Signal::TRAP.as_raw());
        let limit = match limit_hit {
            Some(LimitHit::Cpu) => Some("the program used up its CPU time".to_owned()),
            Some(LimitHit::Pids) => Some("the program started too many threads".to_owned()),
            Some(LimitHit::Memory) => return self.out_of_memory().into(),
            // V8 aborts with SIGTRAP when the program reaches its heap limit,
            // before it can write a terminal frame.
            None if candidate.is_none() && trap => return self.out_of_memory().into(),
            Some(LimitHit::Scratch) if !matches!(candidate, Some(Outcome::Succeeded { .. })) => {
                Some("the program filled its scratch space".to_owned())
            }
            _ => None,
        };
        if let Some(message) = limit {
            return ExecutionFailure::new(FailureCode::Limit, message).into();
        }
        let Some(candidate) = candidate else {
            return ExecutionFailure::new(FailureCode::Runtime, "Deno exited without a result")
                .into();
        };
        // A process that answered and closed its streams but was killed
        // before it exited still answered.
        if !usage.killed && usage.exit_code != Some(0) {
            return ExecutionFailure::new(FailureCode::Runtime, "Deno exited unsuccessfully")
                .into();
        }
        candidate
    }

    /// The failure of a program that reached its memory limit, saying which
    /// limit it was so callers can tell its owner.
    fn out_of_memory(&self) -> ExecutionFailure {
        let module_too = if self.program.module.is_some() {
            " (and its module as much again)"
        } else {
            ""
        };
        ExecutionFailure::exceeded(
            ExceededLimit::Memory {
                heap_mib: self.heap_mb,
            },
            format!(
                "the program ran out of memory: it may hold at most {} MiB at once{module_too}. {OUT_OF_MEMORY_ADVICE}",
                self.heap_mb
            ),
        )
    }

    /// Serve the run's egress listeners and start its process with its
    /// files and context. Started egress goes into `egress`, to stop once
    /// the process is reaped.
    async fn start(
        &self,
        launched: &mut dyn Launched,
        egress: &mut Vec<Serving>,
    ) -> Result<(ProcessIo, Option<ModuleContext>), ExecutionFailure> {
        let layout = launched.layout().clone();
        let listeners = launched.egress();
        let hosts = &self.context.endpoints.hosts;
        let (Some(sdk), Some(address)) = (listeners.sdk, layout.sdk_address.as_deref()) else {
            return Err(internal("the run has no SDK forwarder"));
        };
        egress.push(Serving::Sdk(egress::RunEgress::start(
            sdk,
            self.egress.clone(),
            hosts,
            self.trace.clone(),
        )));
        // The program keeps the real hosts, which its links need; its fetch
        // sends their requests to the forwarder, the only address it reaches.
        let forwarder = egress::RunEgress::hosts_at(address, hosts);
        let mut files = vec![RunFile {
            name: PROGRAM_FILE.to_owned(),
            // Programs are TypeScript; Deno strips their types on load.
            contents: self.program.source.clone(),
        }];
        if let Some(npm) = listeners.npm {
            egress.push(Serving::Npm(npm_egress::NpmEgress::start(npm)));
        }
        // A module's worker reaches only its proxy, which reaches the
        // public internet less Macro.
        let module = match &self.program.module {
            None => None,
            Some(source) => {
                let (Some(listener), Some(address)) =
                    (listeners.module, layout.module_address.as_deref())
                else {
                    return Err(internal("the run has no module proxy"));
                };
                let Some(policy) = &self.module_egress else {
                    return Err(internal("module egress is unavailable"));
                };
                let sdk_hosts = hosts.values().map(String::as_str).chain([self
                    .context
                    .endpoints
                    .web_app_url
                    .as_str()]);
                egress.push(Serving::Module(
                    module_egress::ModuleEgress::start(
                        listener,
                        policy,
                        &self.macro_addresses,
                        sdk_hosts,
                        self.trace.clone(),
                        (&self.limits.module).into(),
                    )
                    .await
                    .map_err(internal)?,
                ));
                let config = serde_json::to_string(&ModuleConfig {
                    proxy: address,
                    max_value_bytes: self.limits.module.max_value_bytes,
                    target_header: module_egress::TARGET_HEADER,
                    refused_header: module_egress::REFUSED_HEADER,
                    failed_header: module_egress::FAILED_HEADER,
                })
                .map_err(internal)?;
                files.push(RunFile {
                    name: MODULE_FILE.to_owned(),
                    contents: source.clone(),
                });
                files.push(RunFile {
                    name: MODULE_CONFIG_FILE.to_owned(),
                    contents: config,
                });
                Some(ModuleContext {
                    proxy: address.to_owned(),
                    // A nonce, not an id: random, and never stored.
                    frame_key: format!(
                        "{}{}",
                        uuid::Uuid::new_v4().simple(),
                        uuid::Uuid::new_v4().simple()
                    ),
                    max_value_bytes: self.limits.module.max_value_bytes,
                    max_calls: self.limits.module.max_calls,
                })
            }
        };
        let mut initial = serde_json::to_vec(&ChildContext {
            token: self.context.token.expose(),
            session_id: self.context.session_id,
            execution_id: self.context.execution_id,
            hosts,
            web_app_url: &self.context.endpoints.web_app_url,
            unattended: self
                .context
                .unattended
                .as_ref()
                .map(|unattended| UnattendedContext {
                    arguments: &unattended.arguments,
                    dry_run: unattended.dry_run,
                }),
            forwarder: &forwarder,
            module: module.as_ref(),
            approved_methods: self.program.approved_methods.as_ref(),
            max_result_bytes: self.limits.max_result_bytes,
            max_calls_per_operation: self.limits.max_calls_per_operation,
            remaining_ms: self
                .deadline
                .saturating_duration_since(Instant::now())
                .as_millis(),
            operations: self.context.unattended.as_ref().map(|_| CATALOG.as_slice()),
        })
        .map_err(internal)?;
        initial.push(b'\n');
        let io = launched
            .start(files, initial, None)
            .await
            .map_err(|error| {
                tracing::error!(error = %error, "could not start a run's process");
                internal(error)
            })?;
        Ok((io, module))
    }
}

/// Egress served for one run, stopped once its process is reaped.
enum Serving {
    Sdk(egress::RunEgress),
    Module(module_egress::ModuleEgress),
    Npm(npm_egress::NpmEgress),
}

impl Serving {
    async fn stop(self) {
        match self {
            Self::Sdk(egress) => egress.stop().await,
            Self::Module(egress) => egress.stop().await,
            Self::Npm(egress) => egress.stop().await,
        }
    }
}

/// A run's module: what the bootstrap is told about it, in its first
/// stdin line.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModuleContext {
    /// The proxy's address, the only one the module's worker may reach.
    proxy: String,
    /// Starts every frame the bootstrap writes, since the worker writes to
    /// the same stdout.
    frame_key: String,
    max_value_bytes: usize,
    max_calls: u32,
}

/// What the module's worker reads at load (`module_config.json`): where
/// its fetch goes, and the proxy's headers.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModuleConfig<'a> {
    proxy: &'a str,
    max_value_bytes: usize,
    target_header: &'static str,
    refused_header: &'static str,
    failed_header: &'static str,
}

/// The canonical path of `binary`, once it has proved to be the pinned Deno.
async fn pinned_deno(binary: PathBuf) -> Result<PathBuf, rootcause::Report> {
    let binary = tokio::fs::canonicalize(binary).await?;
    let mut command = Command::new(&binary);
    command.arg("--version").env_clear().kill_on_drop(true);
    let output =
        tokio::time::timeout(std::time::Duration::from_secs(5), command.output()).await??;
    if !output.status.success()
        || !String::from_utf8_lossy(&output.stdout).starts_with(&format!("deno {DENO_VERSION} "))
    {
        return Err(rootcause::report!(
            "code execution requires Deno {DENO_VERSION}"
        ));
    }
    Ok(binary)
}

/// Read `reader` to its end, at most `limit` bytes of it, as text.
async fn read_bounded(
    reader: Box<dyn AsyncRead + Send + Unpin>,
    limit: usize,
) -> std::io::Result<String> {
    use tokio::io::AsyncReadExt as _;
    let mut bytes = Vec::new();
    reader
        .take(u64::try_from(limit).unwrap_or(u64::MAX))
        .read_to_end(&mut bytes)
        .await?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn internal(_error: impl std::fmt::Display) -> ExecutionFailure {
    // Do not send host paths or log user source through infrastructure diagnostics.
    ExecutionFailure::new(FailureCode::Internal, "Deno runner infrastructure failed")
}

/// The first stdin line: run credentials plus bootstrap-only settings.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChildContext<'a> {
    /// Short-lived bearer token the program's SDK calls carry.
    token: &'a str,
    session_id: Option<uuid::Uuid>,
    execution_id: Option<uuid::Uuid>,
    /// The SDK hosts as the program and its links see them.
    hosts: &'a BTreeMap<String, String>,
    web_app_url: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    unattended: Option<UnattendedContext<'a>>,
    /// The run's forwarder, each service's base under it: where the
    /// program's fetch sends each host's requests.
    forwarder: &'a BTreeMap<String, String>,
    /// The run's module, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    module: Option<&'a ModuleContext>,
    /// A permission-gated run's approved SDK members: the bootstrap loads
    /// the backstop, which records calls against them.
    #[serde(skip_serializing_if = "Option::is_none")]
    approved_methods: Option<&'a std::collections::BTreeSet<String>>,
    max_result_bytes: usize,
    max_calls_per_operation: u32,
    /// Time left before the host stops the run, so the program can report a
    /// loop before then.
    remaining_ms: u128,
    /// For an unattended program, the catalog a dry run tells reads from
    /// writes with, both for SDK operations and the requests they send.
    #[serde(skip_serializing_if = "Option::is_none")]
    operations: Option<&'static [CatalogEntry]>,
}

/// What an unattended program's bootstrap is told: `main`'s arguments, and
/// whether writes are held back.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UnattendedContext<'a> {
    arguments: &'a serde_json::Map<String, Value>,
    dry_run: bool,
}

#[derive(Serialize)]
struct CatalogEntry {
    key: &'static str,
    method: &'static str,
    path: &'static str,
    write: bool,
}

static CATALOG: std::sync::LazyLock<Vec<CatalogEntry>> = std::sync::LazyLock::new(|| {
    operations()
        .iter()
        .map(|(key, operation)| CatalogEntry {
            key,
            method: &operation.method,
            path: &operation.path,
            write: operation.write,
        })
        .collect()
});

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum ChildFrame {
    Log {
        level: LogLevel,
        message: String,
    },
    Progress {
        value: Value,
    },
    Result {
        value: Value,
        /// Set when the bootstrap summarized an oversized result of this size.
        #[serde(default)]
        summarized_from_bytes: Option<usize>,
    },
    Error {
        message: String,
    },
    /// A permission-gated run's program called `key` for the first time.
    Method {
        key: String,
        approved: bool,
    },
    /// The request-making members a gated run's backstop can't watch.
    Unwatched {
        keys: Vec<String>,
    },
}

/// Distinct keys one audit keeps.
const MAX_AUDIT_KEYS: usize = 4096;
/// Audit frame bytes a run may send, outside the program's output budget.
const AUDIT_BYTES: usize = 512 * 1024;

/// A gated run's audit as its frames arrive.
struct AuditFrames {
    audit: MethodAudit,
    remaining_bytes: usize,
}

impl Default for AuditFrames {
    fn default() -> Self {
        Self {
            audit: MethodAudit::default(),
            remaining_bytes: AUDIT_BYTES,
        }
    }
}

impl AuditFrames {
    /// Take one audit frame of `bytes`; past the budget or the key limit
    /// the audit is marked truncated instead of failing the run.
    fn take(&mut self, frame: ChildFrame, bytes: usize) {
        if bytes > self.remaining_bytes {
            self.audit.truncated = true;
            return;
        }
        self.remaining_bytes -= bytes;
        let mut keep = |set: &mut std::collections::BTreeSet<String>, key: String| {
            if set.len() < MAX_AUDIT_KEYS {
                set.insert(key);
            } else {
                self.audit.truncated = true;
            }
        };
        match frame {
            ChildFrame::Method { key, approved } => {
                if !approved {
                    keep(&mut self.audit.unapproved, key.clone());
                }
                keep(&mut self.audit.called, key);
            }
            ChildFrame::Unwatched { keys } => {
                for key in keys {
                    keep(&mut self.audit.unwatched, key);
                }
            }
            _ => {}
        }
    }

    /// Warn when a permission-gated program called SDK members outside
    /// its approved set; the caller records the audit on its span.
    fn warn(&self) {
        if !self.audit.unapproved.is_empty() {
            tracing::warn!(
                unapproved = self.audit.unapproved.len(),
                "a permission-gated program called SDK members outside its approved set"
            );
        }
    }
}

/// A program's answer: its outcome, and the size its result was
/// summarized from, when it was.
struct Answer {
    outcome: Outcome,
    summarized_from_bytes: Option<usize>,
}

/// Send `frame` to the run's reader; a reader that has gone ends the run.
async fn send(sender: &mpsc::Sender<Frame>, frame: Frame) -> Result<(), ExecutionFailure> {
    sender
        .send(frame)
        .await
        .map_err(|_| ExecutionFailure::new(FailureCode::Internal, "the run's reader is gone"))
}

/// Read the process's frames and stderr until both streams close, sending
/// its logs and progress on, within the run's byte budgets: its answer, if
/// it wrote one.
async fn bridge(
    run: &Run,
    module: Option<&ModuleContext>,
    mut audit: Option<&mut AuditFrames>,
    io: ProcessIo,
    sender: &mpsc::Sender<Frame>,
) -> Result<Option<Answer>, ExecutionFailure> {
    let limits = &run.limits;
    let token = run.context.token.expose();
    let mut stdout = FramedRead::new(
        io.stdout,
        LinesCodec::new_with_max_length(limits.max_frame_bytes),
    );
    let mut stderr = FramedRead::new(
        io.stderr,
        LinesCodec::new_with_max_length(limits.max_frame_bytes),
    );
    let mut stdout_open = true;
    let mut stderr_open = true;
    let mut remaining = limits.max_output_bytes;
    // Reserve bounded observer overhead so SDK diagnostics do not consume the
    // program's existing stdout/stderr allowance.
    let mut remaining_progress = 64 * 1024;
    let mut remaining_total =
        remaining + remaining_progress + audit.as_ref().map_or(0, |_| AUDIT_BYTES);
    let mut answer = None;
    while stdout_open || stderr_open {
        tokio::select! {
            line = stdout.next(), if stdout_open => {
                let Some(line) = line else { stdout_open = false; continue };
                let raw = bounded_line(frame_line(line, limits.max_frame_bytes)?, &mut remaining_total)?;
                // With a module, a line without the frame key is the
                // module's own output, never a frame.
                let raw = match module.map(|module| raw.strip_prefix(&module.frame_key).and_then(|rest| rest.strip_prefix(' '))) {
                    None => raw,
                    Some(Some(frame)) => frame.to_owned(),
                    Some(None) => {
                        let message = redact_token(bounded_line(raw, &mut remaining)?, token);
                        send(sender, Frame::Log { level: LogLevel::Warn, message: format!("module: {message}") }).await?;
                        continue;
                    }
                };
                let line = redact_token(raw.clone(), token);
                if answer.is_some() {
                    return Err(ExecutionFailure::new(FailureCode::Protocol, "output after terminal frame"));
                }
                let frame: ChildFrame = serde_json::from_str(&line).map_err(|_| ExecutionFailure::new(FailureCode::Protocol, "invalid child frame"))?;
                if matches!(&frame, ChildFrame::Method { .. } | ChildFrame::Unwatched { .. }) {
                    let Some(audit) = audit.as_deref_mut() else {
                        return Err(ExecutionFailure::new(FailureCode::Protocol, "audit frame from an ungated run"));
                    };
                    audit.take(frame, raw.len());
                    continue;
                }
                let budget = if matches!(&frame, ChildFrame::Progress { .. }) {
                    &mut remaining_progress
                } else {
                    &mut remaining
                };
                bounded_line(raw, budget)?;
                match frame {
                    ChildFrame::Log { level, message } => send(sender, Frame::Log { level, message }).await?,
                    ChildFrame::Progress { value } => send(sender, Frame::Progress { value }).await?,
                    ChildFrame::Result { value, summarized_from_bytes } => {
                        answer = Some(Answer { outcome: Outcome::Succeeded { value }, summarized_from_bytes });
                    }
                    ChildFrame::Error { message } => answer = Some(Answer {
                        outcome: ExecutionFailure::new(FailureCode::Runtime, message).into(),
                        summarized_from_bytes: None,
                    }),
                    ChildFrame::Method { .. } | ChildFrame::Unwatched { .. } => {}
                }
            }
            line = stderr.next(), if stderr_open => {
                let Some(line) = line else { stderr_open = false; continue };
                let raw = bounded_line(frame_line(line, limits.max_frame_bytes)?, &mut remaining_total)?;
                let message = redact_token(bounded_line(raw, &mut remaining)?, token);
                send(sender, Frame::Log { level: LogLevel::Warn, message }).await?;
            }
        }
    }
    Ok(answer)
}

// Prevent accidental exposure of the credential supplied to this run. The token
// is an ASCII bearer JWT, so replacing it before JSON decoding covers values and
// object keys without changing frame structure. Encoded deliberate disclosure
// is outside this safeguard; the program already holds the user credential.
fn redact_token(line: String, token: &str) -> String {
    let masker = Masker::new([KnownSecret {
        name: None,
        value: token,
    }]);
    let masked = masker.mask_known(&line);
    if masked.count == 0 {
        return line;
    }
    masked.text.into_owned()
}

fn frame_line(
    line: Result<String, tokio_util::codec::LinesCodecError>,
    max_frame_bytes: usize,
) -> Result<String, ExecutionFailure> {
    line.map_err(|error| match error {
        tokio_util::codec::LinesCodecError::MaxLineLengthExceeded => ExecutionFailure::new(
            FailureCode::Limit,
            format!("a single output line exceeded the {max_frame_bytes}-byte frame limit"),
        ),
        tokio_util::codec::LinesCodecError::Io(_) => {
            ExecutionFailure::new(FailureCode::Protocol, "invalid process output")
        }
    })
}

fn bounded_line(line: String, remaining: &mut usize) -> Result<String, ExecutionFailure> {
    *remaining = remaining.checked_sub(line.len() + 1).ok_or_else(|| {
        ExecutionFailure::new(FailureCode::Limit, "process output limit exceeded")
    })?;
    Ok(line)
}

mod check;
mod direct;
mod egress;
mod exit;
pub mod launch;
mod module_egress;
mod npm_egress;
#[cfg(any(test, feature = "test-suite"))]
pub mod suite;
#[cfg(feature = "test-support")]
pub mod testing;

pub use direct::DirectLauncher;
pub use module_egress::ModuleEgressPolicy;

#[cfg(test)]
mod test;
