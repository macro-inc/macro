//! [`BwrapLauncher`]: the code-execution service's [`Launcher`]. Every
//! process is a fresh, single-use sandbox; runs are taken from a warm pool
//! of pre-booted sandboxes when one is ready.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use code_execution_environment_core::{Priority, ProcessUsage};
use code_execution_outbound::deno::launch::{
    EgressListener, EgressListeners, ExitReport, LaunchError, Launched, Launcher, Layout, LimitHit,
    ProcessIo, Profile, RunFile, deno_argv,
};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tracing::Instrument;

use crate::bwrap::{self, CheckCache, Plan, Relay};
use crate::cgroup::{CgroupLimits, CgroupTree, SandboxCgroup};
use crate::egress::{self, SocketDir};
use crate::init::{Activation, ExitStatus, Status, valid_file_name};
use crate::seccomp::SeccompFilter;
use crate::spawn::{self, Slot, Spawned, UidSlots};

/// Where the loopback relays listen inside a sandbox.
pub const SDK_PORT: u16 = 18080;
/// The module's proxy, for [`Profile::AttendedWithModule`].
pub const MODULE_PORT: u16 = 18081;
/// npm downloads for a module's imports, through `HTTPS_PROXY`.
pub const NPM_PORT: u16 = 18082;
const SDK_SOCKET: &str = "sdk.sock";
const MODULE_SOCKET: &str = "module.sock";
const NPM_SOCKET: &str = "npm.sock";
/// Pool members older than this are replaced.
pub const MAX_MEMBER_AGE: Duration = Duration::from_secs(600);
/// Longest a sandbox may take to boot to ready.
const BOOT_TIMEOUT: Duration = Duration::from_secs(15);
/// How often a run's CPU time is compared with its `max_cpu`.
const CPU_SAMPLE: Duration = Duration::from_millis(250);
/// After its output ends, how long a finishing run waits for init's exit
/// report before it kills the sandbox.
const EXIT_GRACE: Duration = Duration::from_millis(100);
/// Longest a killed bwrap may take to be reaped.
const REAP_TIMEOUT: Duration = Duration::from_secs(10);
/// How often the pool replaces old members.
const MAINTENANCE: Duration = Duration::from_secs(60);
/// Within this much of the scratch cap counts as full: a write that fails
/// with ENOSPC is usually bigger than what is left.
const SCRATCH_SLACK: u64 = 8 << 20;

/// What the launcher runs and where its state lives.
#[derive(Clone, Debug)]
pub struct SandboxConfig {
    /// The bwrap binary (0.11 or newer).
    pub bwrap: PathBuf,
    /// The pinned Deno binary.
    pub deno: PathBuf,
    /// `code_sandbox_init`.
    pub init: PathBuf,
    /// The service's state directory (`/run/code-execution`): runtime files,
    /// declarations and every sandbox's sockets live under it.
    pub state_dir: PathBuf,
    /// The delegated cgroup sandboxes are made under.
    pub cgroups: PathBuf,
    /// V8 heap per program, in MiB.
    pub heap_mb: u32,
    /// Warm sandboxes kept ready per profile.
    pub pool: HashMap<Profile, usize>,
    /// Give each sandbox a host uid of its own. Required in the service;
    /// off only for tests that run outside its container.
    pub uid_slots: bool,
}

impl SandboxConfig {
    /// Where the declarations a check reads are written once at startup.
    pub fn types_dir(&self) -> PathBuf {
        self.state_dir.join("types")
    }

    fn runtime_dir(&self, profile: Profile) -> PathBuf {
        self.state_dir.join("runtime").join(profile_name(profile))
    }

    fn sockets_dir(&self) -> PathBuf {
        self.state_dir.join("sandboxes")
    }

    /// The read-only template every check's Deno cache starts from.
    fn check_cache_dir(&self) -> PathBuf {
        self.state_dir.join("check-cache")
    }

    /// Where the warm-up check writes the cache the template is copied from.
    fn check_cache_warmup_dir(&self) -> PathBuf {
        self.state_dir.join("check-cache-warmup")
    }
}

/// What the next check's Deno cache starts from.
#[derive(Debug, Default)]
enum CheckCacheState {
    /// Empty: no template yet, or warming it failed.
    #[default]
    Cold,
    /// The next check (one only) is the warm-up and writes this directory.
    Warming(PathBuf),
    /// Every check copies this template.
    Seeded(PathBuf),
}

impl CheckCacheState {
    /// The cache for a check starting now. The warm-up directory goes to
    /// exactly one check: no two checks ever share a writable cache.
    fn for_check(&mut self) -> Option<CheckCache> {
        match std::mem::take(self) {
            Self::Cold => None,
            Self::Warming(dir) => Some(CheckCache::Warm(dir)),
            Self::Seeded(dir) => {
                *self = Self::Seeded(dir.clone());
                Some(CheckCache::Seed(dir))
            }
        }
    }
}

/// The default warm pool: attended runs are the latency-sensitive ones.
pub fn default_pool() -> HashMap<Profile, usize> {
    HashMap::from([
        (Profile::Attended, 8),
        (Profile::Unattended, 2),
        (Profile::AttendedWithModule, 0),
        (Profile::Check, 0),
    ])
}

fn profile_name(profile: Profile) -> &'static str {
    match profile {
        Profile::Attended => "attended",
        Profile::Unattended => "unattended",
        Profile::AttendedWithModule => "attended_with_module",
        Profile::Check => "check",
    }
}

/// CPUs one type check may use at once (`cpu.max`); runs get one.
pub const CHECK_CPUS: u32 = 2;

/// One profile's limits (the table in `docs/architecture/code-execution.md`).
pub fn limits(profile: Profile, priority: Priority) -> (CgroupLimits, u64) {
    const MIB: u64 = 1 << 20;
    let weight = match priority {
        Priority::Attended => 100,
        Priority::Background => 20,
    };
    let (memory, scratch) = match profile {
        Profile::Attended | Profile::Unattended => (crate::capacity::RUN_MEMORY, 64 * MIB),
        // The module's npm packages download into its own scratch.
        Profile::AttendedWithModule => (768 * MIB, 256 * MIB),
        Profile::Check => (1024 * MIB, 64 * MIB),
    };
    // `deno check` spreads its work over threads (parsing, V8's GC); on
    // one CPU a check takes about twice as long.
    let cpus = if profile == Profile::Check {
        CHECK_CPUS
    } else {
        1
    };
    (
        CgroupLimits {
            memory_max: memory,
            pids_max: 128,
            cpu_quota: crate::cgroup::CPU_PERIOD * cpus,
            cpu_weight: weight,
        },
        scratch,
    )
}

/// Longest an escaped probe may run.
const ESCAPED_TIMEOUT: Duration = Duration::from_secs(30);

/// What [`BwrapLauncher::run_escaped`] saw.
#[derive(Debug)]
pub struct EscapedRun {
    /// Deno's stdout, up to 1 MiB.
    pub stdout: String,
    /// How it ended.
    pub report: ExitReport,
    /// The sandbox cgroup's `memory.max` while it ran.
    pub memory_max: Option<u64>,
}

/// The service's launcher: fresh bwrap sandboxes, pre-booted per profile.
/// Clones share the pool.
#[derive(Clone)]
pub struct BwrapLauncher {
    inner: Arc<Inner>,
}

struct Inner {
    config: SandboxConfig,
    libraries: Vec<PathBuf>,
    seccomp: SeccompFilter,
    cgroups: CgroupTree,
    slots: Option<UidSlots>,
    pools: HashMap<Profile, Pool>,
    tracker: TaskTracker,
    shutdown: CancellationToken,
    landlock_abi: Mutex<Option<u8>>,
    /// Where checks' Deno caches start from.
    check_cache: Mutex<CheckCacheState>,
    /// Sandboxes taken for a run or check and not yet torn down.
    taken: AtomicUsize,
    /// Boots that failed since the last one that worked.
    boot_failures: AtomicUsize,
}

/// Counts one taken sandbox in [`Inner::taken`] until dropped, after its
/// teardown.
struct Taken(Arc<Inner>);

impl Taken {
    fn new(inner: Arc<Inner>) -> Self {
        inner.taken.fetch_add(1, Ordering::Relaxed);
        Self(inner)
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        self.0.taken.fetch_sub(1, Ordering::Relaxed);
    }
}

struct Pool {
    target: usize,
    members: Mutex<VecDeque<Sandbox>>,
    /// Boots in flight for this pool, so refills never overshoot.
    booting: Mutex<usize>,
}

impl BwrapLauncher {
    /// Prepare the state directory, write each profile's runtime files and
    /// start filling the pools. `runtime` gives each run profile's static
    /// files ([`Layout::run_dir`] holds them read-only); the caller has
    /// already written the declarations to [`SandboxConfig::types_dir`].
    pub async fn new(
        config: SandboxConfig,
        seccomp: SeccompFilter,
        runtime: impl Fn(Profile) -> Vec<RunFile>,
    ) -> Result<Self, rootcause::Report> {
        // First, before this launcher starts any process that could inherit
        // the spawner's socket.
        let slots = config
            .uid_slots
            .then(|| UidSlots::new(spawn::SLOT_BASE, spawn::SLOTS));
        if slots.is_some() && spawn::claim_spawner().is_none() {
            return Err(rootcause::report!(
                "sandboxes with uids of their own need the sandbox spawner; start the service through its entrypoint"
            ));
        }
        let cgroups = CgroupTree::open(&config.cgroups)?;
        let swept = cgroups.sweep().await?;
        if swept > 0 {
            tracing::warn!(swept, "removed sandbox cgroups a previous process left");
        }
        let _ = std::fs::remove_dir_all(config.sockets_dir());
        egress::prepare_parent(&config.sockets_dir())?;
        for profile in [
            Profile::Attended,
            Profile::Unattended,
            Profile::AttendedWithModule,
        ] {
            let dir = config.runtime_dir(profile);
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir)?;
            for file in runtime(profile) {
                if !valid_file_name(&file.name) {
                    return Err(rootcause::report!(
                        "invalid runtime file name {}",
                        file.name
                    ));
                }
                std::fs::write(dir.join(&file.name), file.contents)?;
            }
        }
        let libraries = crate::closure::libraries(&[&config.deno, &config.init]).await?;
        let pools = config
            .pool
            .iter()
            .map(|(profile, target)| {
                (
                    *profile,
                    Pool {
                        // Checks are never pre-booted: their argv names their files.
                        target: if *profile == Profile::Check {
                            0
                        } else {
                            *target
                        },
                        members: Mutex::new(VecDeque::new()),
                        booting: Mutex::new(0),
                    },
                )
            })
            .collect();
        let inner = Arc::new(Inner {
            config,
            libraries,
            seccomp,
            cgroups,
            slots,
            pools,
            tracker: TaskTracker::new(),
            shutdown: CancellationToken::new(),
            landlock_abi: Mutex::new(None),
            check_cache: Mutex::new(CheckCacheState::Cold),
            taken: AtomicUsize::new(0),
            boot_failures: AtomicUsize::new(0),
        });
        for profile in inner.pools.keys().copied().collect::<Vec<_>>() {
            Inner::refill(&inner, profile);
        }
        Inner::maintain(&inner);
        Ok(Self { inner })
    }

    /// Sandboxes taken for a run or check and not yet torn down (the warm
    /// pool excluded): `/health`'s `live_sandboxes`.
    pub fn live_sandboxes(&self) -> usize {
        self.inner.taken.load(Ordering::Relaxed)
    }

    /// Sandbox cgroups that exist now, the pool's and booting ones included.
    pub fn sandbox_cgroups(&self) -> usize {
        self.inner.cgroups.live().unwrap_or(0)
    }

    /// Warm members ready per profile.
    pub fn warm(&self) -> HashMap<Profile, usize> {
        self.inner
            .pools
            .iter()
            .map(|(profile, pool)| {
                (
                    *profile,
                    pool.members.lock().map_or(0, |members| members.len()),
                )
            })
            .collect()
    }

    /// The Landlock ABI the last sandbox reported (0 without Landlock).
    pub fn landlock_abi(&self) -> Option<u8> {
        self.inner.landlock_abi.lock().ok().and_then(|abi| *abi)
    }

    /// Run `argv` (Deno's arguments after its binary) in a cold sandbox of
    /// `profile` with `files` in its run directory: the startup self-test's
    /// escape probe, and tests. Nothing serves its egress sockets.
    pub async fn run_escaped(
        &self,
        profile: Profile,
        argv: Vec<std::ffi::OsString>,
        files: Vec<RunFile>,
    ) -> Result<EscapedRun, LaunchError> {
        let mut sandbox = Sandbox::prepare(&self.inner, profile, Priority::Attended).await?;
        if let Err(error) = sandbox.boot(&self.inner, Some(argv), false).await {
            sandbox.teardown().await;
            return Err(error);
        }
        let memory_max = sandbox
            .cgroup
            .as_ref()
            .and_then(|cgroup| std::fs::read_to_string(cgroup.path().join("memory.max")).ok())
            .and_then(|text| text.trim().parse().ok());
        let mut launched =
            BwrapLaunched::new(Arc::clone(&self.inner), sandbox, profile, false, None);
        let io = launched.start(files, Vec::new(), None).await?;
        let mut stdout = String::new();
        let mut reader = tokio::io::AsyncReadExt::take(io.stdout, 1 << 20);
        let _ = tokio::time::timeout(
            ESCAPED_TIMEOUT,
            tokio::io::AsyncReadExt::read_to_string(&mut reader, &mut stdout),
        )
        .await;
        let report = launched.finish().await;
        Ok(EscapedRun {
            stdout,
            report,
            memory_max,
        })
    }

    /// Build the template every later check's Deno cache starts from, so
    /// checks don't each pay for a cold `DENO_DIR` (about a fifth of a
    /// check's CPU). `warmup` is one check through this launcher, run
    /// before any other (the service runs it at startup, before it
    /// serves): its sandbox, an ordinary one, gets a fresh writable
    /// directory as its cache. What Deno left there is then copied into a
    /// directory the service owns, which later checks get read-only and
    /// init copies into their own scratch: no check writes anything
    /// another check reads. If `warmup` fails, checks stay cold. Returns
    /// the template's size in bytes.
    pub async fn warm_check_cache<F>(&self, warmup: F) -> Result<u64, rootcause::Report>
    where
        F: std::future::Future<Output = Result<(), rootcause::Report>>,
    {
        use std::os::unix::fs::PermissionsExt;
        let config = &self.inner.config;
        let warm = config.check_cache_warmup_dir();
        let template = config.check_cache_dir();
        let _ = std::fs::remove_dir_all(&warm);
        let _ = std::fs::remove_dir_all(&template);
        std::fs::create_dir_all(&warm)?;
        // The warm-up sandbox's own uid writes it.
        std::fs::set_permissions(&warm, std::fs::Permissions::from_mode(0o777))?;
        self.set_check_cache(CheckCacheState::Warming(warm.clone()));
        let warmed = warmup.await;
        // Taken by the warm-up check; cleared here if it never started one.
        self.set_check_cache(CheckCacheState::Cold);
        let copied = warmed.and_then(|()| {
            let mut budget = MAX_TEMPLATE_BYTES;
            copy_template(&warm, &template, 0, &mut budget)?;
            Ok(MAX_TEMPLATE_BYTES - budget)
        });
        // The warm-up's files belong to its sandbox's uid: remove what can
        // be removed and close the directory off from every sandbox.
        if std::fs::remove_dir_all(&warm).is_err() {
            std::fs::set_permissions(&warm, std::fs::Permissions::from_mode(0o000))?;
        }
        let bytes = copied?;
        self.set_check_cache(CheckCacheState::Seeded(template));
        Ok(bytes)
    }

    fn set_check_cache(&self, state: CheckCacheState) {
        if let Ok(mut cache) = self.inner.check_cache.lock() {
            *cache = state;
        }
    }

    /// Stop refilling and tear down every warm member.
    pub async fn shutdown(&self) {
        self.inner.shutdown.cancel();
        for pool in self.inner.pools.values() {
            let members: Vec<Sandbox> = pool
                .members
                .lock()
                .map(|mut members| members.drain(..).collect())
                .unwrap_or_default();
            for member in members {
                member.teardown().await;
            }
        }
        self.inner.tracker.close();
        self.inner.tracker.wait().await;
    }
}

impl Inner {
    /// Start boots until `profile`'s pool (members plus boots) is at target.
    fn refill(inner: &Arc<Self>, profile: Profile) {
        let Some(pool) = inner.pools.get(&profile) else {
            return;
        };
        if inner.shutdown.is_cancelled() {
            return;
        }
        let missing = {
            let members = pool.members.lock().map_or(0, |members| members.len());
            let Ok(mut booting) = pool.booting.lock() else {
                return;
            };
            let missing = pool.target.saturating_sub(members + *booting);
            *booting += missing;
            missing
        };
        for _ in 0..missing {
            let inner = Arc::clone(inner);
            let span = tracing::info_span!(
                "code_execution.sandbox.refill",
                profile = profile_name(profile),
                outcome = tracing::field::Empty
            );
            inner.tracker.clone().spawn(
                async move {
                    let booted = async {
                        let mut sandbox =
                            Sandbox::prepare(&inner, profile, Priority::Attended).await?;
                        // A failed boot may have left processes: only the
                        // cgroup can kill them, and the uid stays taken
                        // until they are gone.
                        if let Err(error) = sandbox.boot(&inner, None, true).await {
                            sandbox.teardown().await;
                            return Err(error);
                        }
                        Ok::<_, LaunchError>(sandbox)
                    }
                    .await;
                    if let Some(pool) = inner.pools.get(&profile) {
                        if let Ok(mut booting) = pool.booting.lock() {
                            *booting = booting.saturating_sub(1);
                        }
                        match booted {
                            Ok(sandbox) if !inner.shutdown.is_cancelled() => {
                                tracing::Span::current().record("outcome", "ready");
                                if let Ok(mut members) = pool.members.lock() {
                                    members.push_back(sandbox);
                                }
                            }
                            Ok(sandbox) => sandbox.teardown().await,
                            Err(error) => {
                                tracing::Span::current().record("outcome", "failed");
                                tracing::error!(error = ?error, "a warm sandbox failed to boot");
                            }
                        }
                    }
                }
                .instrument(span),
            );
        }
    }

    /// Replace members that aren't [`Sandbox::fresh`] (too old, or dead),
    /// one round per [`MAINTENANCE`].
    fn maintain(inner: &Arc<Self>) {
        let weak = Arc::downgrade(inner);
        let shutdown = inner.shutdown.clone();
        inner.tracker.spawn(async move {
            let mut rounds = tokio::time::interval(MAINTENANCE);
            rounds.tick().await;
            loop {
                tokio::select! {
                    _ = shutdown.cancelled() => return,
                    _ = rounds.tick() => {}
                }
                let Some(inner) = weak.upgrade() else { return };
                let span = tracing::info_span!(
                    "code_execution.sandbox.maintain",
                    replaced = tracing::field::Empty
                );
                async {
                    let mut stale = Vec::new();
                    for pool in inner.pools.values() {
                        if let Ok(mut members) = pool.members.lock() {
                            let mut keep = VecDeque::with_capacity(members.len());
                            for mut member in members.drain(..) {
                                if member.fresh() {
                                    keep.push_back(member);
                                } else {
                                    stale.push(member);
                                }
                            }
                            *members = keep;
                        }
                    }
                    tracing::Span::current().record("replaced", stale.len());
                    for member in stale {
                        member.teardown().await;
                    }
                    for profile in inner.pools.keys().copied().collect::<Vec<_>>() {
                        Self::refill(&inner, profile);
                    }
                }
                .instrument(span)
                .await;
            }
        });
    }

    fn take_warm(&self, profile: Profile) -> Option<Sandbox> {
        let pool = self.pools.get(&profile)?;
        let mut members = pool.members.lock().ok()?;
        while let Some(mut member) = members.pop_front() {
            if member.fresh() {
                return Some(member);
            }
            self.tracker.spawn(member.teardown());
        }
        None
    }
}

/// Largest check cache template: what init copies at most.
const MAX_TEMPLATE_BYTES: u64 = crate::init::MAX_SEED_BYTES;

/// Copy the directories and regular files under `from` into `to` (made
/// here), owned by the service and readable by every sandbox uid.
fn copy_template(
    from: &Path,
    to: &Path,
    depth: usize,
    budget: &mut u64,
) -> Result<(), rootcause::Report> {
    use std::os::unix::fs::PermissionsExt;
    if depth > 4 {
        return Err(rootcause::report!("the check cache nests too deep"));
    }
    std::fs::create_dir(to)?;
    std::fs::set_permissions(to, std::fs::Permissions::from_mode(0o755))?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_template(&entry.path(), &target, depth + 1, budget)?;
        } else if kind.is_file() {
            *budget = budget.checked_sub(entry.metadata()?.len()).ok_or_else(|| {
                rootcause::report!("the check cache is over {MAX_TEMPLATE_BYTES} bytes")
            })?;
            std::fs::copy(entry.path(), &target)?;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o644))?;
        }
    }
    Ok(())
}

/// One sandbox from creation to teardown.
struct Sandbox {
    id: uuid::Uuid,
    profile: Profile,
    cgroup: Option<SandboxCgroup>,
    slot: Option<Slot>,
    sockets: Option<SocketDir>,
    egress: EgressListeners,
    spawned: Option<Spawned>,
    scratch_bytes: u64,
    booted_at: Instant,
    landlock_abi: Option<u8>,
}

fn internal(error: impl std::fmt::Display) -> LaunchError {
    LaunchError::Internal(rootcause::report!("{error}"))
}

impl Sandbox {
    /// Take a uid slot, make the cgroup and (for runs) the sockets. On
    /// failure whatever was made is removed again.
    async fn prepare(
        inner: &Inner,
        profile: Profile,
        priority: Priority,
    ) -> Result<Self, LaunchError> {
        let slot = match &inner.slots {
            Some(slots) => Some(slots.take().ok_or(LaunchError::Busy)?),
            None => None,
        };
        let id = uuid::Uuid::now_v7();
        let (cgroup_limits, scratch_bytes) = limits(profile, priority);
        let cgroup = inner.cgroups.create(id, &cgroup_limits).map_err(internal)?;
        let mut sandbox = Self {
            id,
            profile,
            cgroup: Some(cgroup),
            slot,
            sockets: None,
            egress: EgressListeners::default(),
            spawned: None,
            scratch_bytes,
            booted_at: Instant::now(),
            landlock_abi: None,
        };
        if profile != Profile::Check
            && let Err(error) = sandbox.open_sockets(inner)
        {
            sandbox.teardown().await;
            return Err(error);
        }
        Ok(sandbox)
    }

    /// Make the sandbox's socket directory and listen on its sockets.
    fn open_sockets(&mut self, inner: &Inner) -> Result<(), LaunchError> {
        let sockets = self
            .sockets
            .insert(SocketDir::create(&inner.config.sockets_dir(), self.id).map_err(internal)?);
        self.egress.sdk = Some(EgressListener::Unix(
            sockets.listen(SDK_SOCKET).map_err(internal)?,
        ));
        if self.profile == Profile::AttendedWithModule {
            self.egress.module = Some(EgressListener::Unix(
                sockets.listen(MODULE_SOCKET).map_err(internal)?,
            ));
            self.egress.npm = Some(EgressListener::Unix(
                sockets.listen(NPM_SOCKET).map_err(internal)?,
            ));
        }
        Ok(())
    }

    fn layout(profile: Profile) -> Layout {
        let run = profile != Profile::Check;
        Layout {
            run_dir: PathBuf::from(bwrap::RUN_DIR),
            types_dir: (!run).then(|| PathBuf::from(bwrap::TYPES_DIR)),
            sdk_address: run.then(|| format!("127.0.0.1:{SDK_PORT}")),
            module_address: (profile == Profile::AttendedWithModule)
                .then(|| format!("127.0.0.1:{MODULE_PORT}")),
        }
    }

    fn plan(&self, inner: &Inner, deno_args: Vec<std::ffi::OsString>, preboot: bool) -> Plan {
        let config = &inner.config;
        let profile = self.profile;
        let run = profile != Profile::Check;
        let mut relays = Vec::new();
        let mut env = Vec::new();
        if run {
            relays.push(Relay {
                port: SDK_PORT,
                socket: SDK_SOCKET,
            });
        }
        if profile == Profile::AttendedWithModule {
            relays.push(Relay {
                port: MODULE_PORT,
                socket: MODULE_SOCKET,
            });
            relays.push(Relay {
                port: NPM_PORT,
                socket: NPM_SOCKET,
            });
            env.push((
                "HTTPS_PROXY".to_owned(),
                format!("http://127.0.0.1:{NPM_PORT}"),
            ));
            env.push(("NO_PROXY".to_owned(), "127.0.0.1".to_owned()));
        }
        let runtime = if run {
            let dir = config.runtime_dir(profile);
            std::fs::read_dir(&dir)
                .map(|entries| {
                    let mut files: Vec<(String, PathBuf)> = entries
                        .filter_map(Result::ok)
                        .map(|entry| {
                            (
                                entry.file_name().to_string_lossy().into_owned(),
                                entry.path(),
                            )
                        })
                        .collect();
                    files.sort();
                    files
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut deno_argv = vec![std::ffi::OsString::from(bwrap::SANDBOX_DENO)];
        deno_argv.extend(deno_args);
        Plan {
            bwrap: config.bwrap.clone(),
            deno: config.deno.clone(),
            init: config.init.clone(),
            libraries: inner.libraries.clone(),
            egress: self
                .sockets
                .as_ref()
                .map(|sockets| sockets.path().to_owned()),
            relays,
            runtime,
            types: (!run).then(|| config.types_dir()),
            check_cache: if run {
                None
            } else {
                inner
                    .check_cache
                    .lock()
                    .ok()
                    .and_then(|mut cache| cache.for_check())
            },
            scratch_bytes: self.scratch_bytes,
            env,
            deno_argv,
            preboot,
        }
    }

    /// Start bwrap and wait until init is ready. `deno_args` default to
    /// the profile's run argv.
    async fn boot(
        &mut self,
        inner: &Inner,
        deno_args: Option<Vec<std::ffi::OsString>>,
        preboot: bool,
    ) -> Result<(), LaunchError> {
        let deno_args = deno_args.unwrap_or_else(|| {
            deno_argv(
                self.profile,
                &Self::layout(self.profile),
                inner.config.heap_mb,
            )
        });
        let plan = self.plan(inner, deno_args, preboot);
        let cgroup = self.cgroup.as_ref().ok_or(LaunchError::Unavailable)?;
        let mut spawned =
            match spawn::spawn(&plan, &inner.seccomp, cgroup, self.slot.as_ref()).await {
                Ok(spawned) => spawned,
                Err(error) => {
                    inner.boot_failures.fetch_add(1, Ordering::Relaxed);
                    return Err(internal(error));
                }
            };
        let ready = tokio::time::timeout(BOOT_TIMEOUT, spawned.status.next()).await;
        self.spawned = Some(spawned);
        let booted = match ready {
            Ok(Some(Status::Ready { landlock_abi })) => {
                self.landlock_abi = Some(landlock_abi);
                if let Ok(mut abi) = inner.landlock_abi.lock() {
                    *abi = Some(landlock_abi);
                }
                self.booted_at = Instant::now();
                Ok(())
            }
            Ok(Some(Status::Error(error))) => {
                Err(internal(format!("sandbox init failed: {error}")))
            }
            Ok(_) => {
                let stderr = self.stderr_tail().await;
                Err(internal(format!(
                    "sandbox exited before it was ready: {stderr}"
                )))
            }
            Err(_) => Err(internal("sandbox did not become ready in time")),
        };
        if booted.is_ok() {
            inner.boot_failures.store(0, Ordering::Relaxed);
        } else {
            inner.boot_failures.fetch_add(1, Ordering::Relaxed);
        }
        booted
    }

    /// What bwrap said on stderr, for a sandbox that died booting.
    async fn stderr_tail(&mut self) -> String {
        let Some(stderr) = self
            .spawned
            .as_mut()
            .and_then(|spawned| spawned.process.stderr.take())
        else {
            return String::new();
        };
        let mut text = String::new();
        let mut limited = tokio::io::AsyncReadExt::take(stderr, 2048);
        let _ = tokio::time::timeout(
            Duration::from_secs(1),
            tokio::io::AsyncReadExt::read_to_string(&mut limited, &mut text),
        )
        .await;
        text
    }

    /// Booted recently and still running: bwrap hasn't exited (`try_wait`;
    /// nothing else polls a pool member's child) and its cgroup still has
    /// processes.
    fn fresh(&mut self) -> bool {
        self.booted_at.elapsed() < MAX_MEMBER_AGE
            && self
                .spawned
                .as_mut()
                .is_some_and(|spawned| spawned.process.running())
            && self
                .cgroup
                .as_ref()
                .is_some_and(|cgroup| cgroup.populated().unwrap_or(false))
    }

    /// Kill everything in it, reap bwrap, remove its cgroup and sockets and
    /// free its uid (last, so a uid is never reused while a process of the
    /// old sandbox lives).
    async fn teardown(mut self) {
        if let Some(cgroup) = &self.cgroup {
            let _ = cgroup.kill();
        }
        if let Some(spawned) = self.spawned.as_mut() {
            spawned.process.start_kill();
            let _ = tokio::time::timeout(REAP_TIMEOUT, spawned.process.wait()).await;
        }
        self.egress = EgressListeners::default();
        if let Some(cgroup) = self.cgroup.take()
            && let Err(error) = cgroup.remove().await
        {
            tracing::error!(error = ?error, sandbox = %self.id, "could not remove a sandbox cgroup");
            // Keep the uid out of use: a process of this sandbox may live.
            if let Some(slot) = self.slot.take() {
                std::mem::forget(slot);
            }
        }
        if let Some(sockets) = self.sockets.take() {
            let _ = sockets.remove();
        }
        drop(self.slot.take());
    }
}

impl BwrapLauncher {
    /// A sandbox made and booted for this launch. The work runs in a task
    /// of its own: a caller that gives up (a cancelled run, a client's
    /// start timeout, a reset stream) never leaves a half-booted sandbox
    /// behind, since the task tears down a sandbox nobody waits for, and
    /// frees its uid only once its cgroup is gone.
    async fn cold(
        inner: &Arc<Inner>,
        profile: Profile,
        priority: Priority,
    ) -> Result<Sandbox, LaunchError> {
        let (booted, receiver) = tokio::sync::oneshot::channel();
        let task = Arc::clone(inner);
        inner.tracker.spawn(
            async move {
                let made = async {
                    let mut sandbox = Sandbox::prepare(&task, profile, priority).await?;
                    // A check boots in start(): its argv names its files.
                    if profile != Profile::Check
                        && let Err(error) = sandbox.boot(&task, None, true).await
                    {
                        sandbox.teardown().await;
                        return Err(error);
                    }
                    Ok(sandbox)
                }
                .await;
                if let Err(Ok(sandbox)) = booted.send(made) {
                    tracing::info!(sandbox = %sandbox.id, "a sandbox's launch was abandoned while it booted");
                    sandbox.teardown().await;
                }
            }
            .in_current_span(),
        );
        receiver.await.map_err(|_| LaunchError::Unavailable)?
    }

    /// Sandbox boots that failed in a row, since the last that worked.
    pub fn consecutive_boot_failures(&self) -> usize {
        self.inner.boot_failures.load(Ordering::Relaxed)
    }

    /// uid slots free now (none without uid slots): one is freed only after
    /// its sandbox's cgroup is gone.
    pub fn free_uid_slots(&self) -> usize {
        self.inner.slots.as_ref().map_or(0, UidSlots::available)
    }
}

#[async_trait]
impl Launcher for BwrapLauncher {
    async fn launch(
        &self,
        profile: Profile,
        priority: Priority,
        max_cpu: Option<Duration>,
    ) -> Result<Box<dyn Launched>, LaunchError> {
        let inner = &self.inner;
        let span = tracing::info_span!(
            "code_execution.sandbox.acquire",
            profile = profile_name(profile),
            warm = tracing::field::Empty,
            wait_ms = tracing::field::Empty,
        );
        async {
            let started = Instant::now();
            let warm = inner.take_warm(profile);
            Inner::refill(inner, profile);
            let is_warm = warm.is_some();
            let sandbox = match warm {
                Some(sandbox) => {
                    if priority == Priority::Background
                        && let Some(cgroup) = &sandbox.cgroup
                    {
                        let (background, _) = limits(profile, priority);
                        let _ = std::fs::write(
                            cgroup.path().join("cpu.weight"),
                            background.cpu_weight.to_string(),
                        );
                    }
                    sandbox
                }
                None => Self::cold(inner, profile, priority).await?,
            };
            let span = tracing::Span::current();
            span.record("warm", is_warm);
            span.record("wait_ms", started.elapsed().as_millis() as u64);
            Ok(Box::new(BwrapLaunched::new(
                Arc::clone(inner),
                sandbox,
                profile,
                is_warm,
                max_cpu,
            )) as Box<dyn Launched>)
        }
        .instrument(span)
        .await
    }
}

/// One launched sandbox, as the runtime drives it.
struct BwrapLaunched {
    inner: Arc<Inner>,
    sandbox: Option<Sandbox>,
    layout: Layout,
    profile: Profile,
    warm: bool,
    max_cpu: Option<Duration>,
    cpu_exceeded: Arc<AtomicBool>,
    cpu_watch: Option<tokio::task::JoinHandle<()>>,
    started: Option<Instant>,
    process_span: tracing::Span,
    taken: Option<Taken>,
}

impl BwrapLaunched {
    fn new(
        inner: Arc<Inner>,
        sandbox: Sandbox,
        profile: Profile,
        warm: bool,
        max_cpu: Option<Duration>,
    ) -> Self {
        Self {
            sandbox: Some(sandbox),
            layout: Sandbox::layout(profile),
            profile,
            warm,
            max_cpu,
            cpu_exceeded: Arc::new(AtomicBool::new(false)),
            cpu_watch: None,
            started: None,
            process_span: tracing::Span::none(),
            taken: Some(Taken::new(Arc::clone(&inner))),
            inner,
        }
    }
}

#[async_trait]
impl Launched for BwrapLaunched {
    fn layout(&self) -> &Layout {
        &self.layout
    }

    fn egress(&mut self) -> EgressListeners {
        self.sandbox
            .as_mut()
            .map(|sandbox| std::mem::take(&mut sandbox.egress))
            .unwrap_or_default()
    }

    async fn start(
        &mut self,
        files: Vec<RunFile>,
        stdin: Vec<u8>,
        check_args: Option<Vec<String>>,
    ) -> Result<ProcessIo, LaunchError> {
        let sandbox = self.sandbox.as_mut().ok_or(LaunchError::Unavailable)?;
        self.process_span = tracing::info_span!(
            "code_execution.sandbox.process",
            profile = profile_name(self.profile),
            warm = self.warm,
            landlock_abi = tracing::field::Empty,
            limit_hit = tracing::field::Empty,
            cgroup.oom_kill = tracing::field::Empty,
            process.exit_code = tracing::field::Empty,
            process.signal = tracing::field::Empty,
            process.cpu_ms = tracing::field::Empty,
            process.peak_memory_bytes = tracing::field::Empty,
            process.wall_ms = tracing::field::Empty,
            process.killed = tracing::field::Empty,
        );
        for file in &files {
            if !valid_file_name(&file.name) {
                return Err(LaunchError::Internal(rootcause::report!(
                    "refused run file name"
                )));
            }
        }
        if sandbox.spawned.is_none() {
            let mut args = deno_argv(self.profile, &self.layout, self.inner.config.heap_mb);
            args.extend(check_args.unwrap_or_default().into_iter().map(Into::into));
            sandbox
                .boot(&self.inner, Some(args), false)
                .instrument(self.process_span.clone())
                .await?;
        }
        if let Some(abi) = sandbox.landlock_abi {
            self.process_span.record("landlock_abi", abi);
        }
        let activation = Activation {
            files: files
                .into_iter()
                .map(|file| (file.name, file.contents))
                .collect(),
            stdin: String::from_utf8(stdin).map_err(internal)?,
        };
        let mut line = serde_json::to_vec(&activation).map_err(internal)?;
        line.push(b'\n');
        let spawned = sandbox.spawned.as_mut().ok_or(LaunchError::Unavailable)?;
        let mut writer = spawned
            .process
            .stdin
            .take()
            .ok_or(LaunchError::Unavailable)?;
        writer.write_all(&line).await.map_err(internal)?;
        drop(writer);
        let stdout = spawned
            .process
            .stdout
            .take()
            .ok_or(LaunchError::Unavailable)?;
        let stderr = spawned
            .process
            .stderr
            .take()
            .ok_or(LaunchError::Unavailable)?;
        self.started = Some(Instant::now());
        if let (Some(max_cpu), Some(cgroup)) = (self.max_cpu, sandbox.cgroup.as_ref()) {
            let path = cgroup.path().to_owned();
            let exceeded = Arc::clone(&self.cpu_exceeded);
            self.cpu_watch = Some(tokio::spawn(watch_cpu(path, max_cpu, exceeded)));
        }
        Ok(ProcessIo {
            stdout: Box::new(stdout),
            stderr: Box::new(stderr),
        })
    }

    async fn finish(&mut self) -> ExitReport {
        let Some(mut sandbox) = self.sandbox.take() else {
            return ExitReport::default();
        };
        if let Some(watch) = self.cpu_watch.take() {
            watch.abort();
        }
        let span = self.process_span.clone();
        let report = async {
            let mut exit = None;
            if let Some(spawned) = sandbox.spawned.as_mut() {
                // Deno usually exits by itself once its output has ended;
                // init reports how. Anything still running is killed.
                if let Ok(Some(Status::Exit {
                    status,
                    scratch_bytes,
                })) = tokio::time::timeout(EXIT_GRACE, spawned.status.next()).await
                {
                    exit = Some((status, scratch_bytes));
                }
            }
            let killed = exit.is_none();
            let wall = self
                .started
                .map(|started| started.elapsed())
                .unwrap_or_default();
            // The tmpfs goes with the sandbox's mount namespace: for a run
            // killed before init reported, read what it held first.
            let shmem_before_kill = sandbox
                .cgroup
                .as_ref()
                .and_then(|cgroup| cgroup.usage().ok())
                .map_or(0, |usage| usage.shmem);
            if let Some(cgroup) = &sandbox.cgroup {
                let _ = cgroup.kill();
            }
            if let Some(spawned) = sandbox.spawned.as_mut() {
                let _ = tokio::time::timeout(REAP_TIMEOUT, spawned.process.wait()).await;
            }
            let scratch_used = exit.map_or(shmem_before_kill, |(_, scratch)| scratch);
            let exit = exit.map(|(status, _)| status);
            let events = sandbox
                .cgroup
                .as_ref()
                .and_then(|cgroup| cgroup.events().ok())
                .unwrap_or_default();
            let usage = sandbox
                .cgroup
                .as_ref()
                .and_then(|cgroup| cgroup.usage().ok())
                .unwrap_or_default();
            let (exit_code, signal) = match exit {
                Some(ExitStatus::Code(code)) => (Some(code), None),
                Some(ExitStatus::Signal(signal)) => (None, Some(signal)),
                None => (None, None),
            };
            let limit_hit = attribute(
                events,
                self.cpu_exceeded.load(Ordering::Relaxed),
                signal,
                exit_code,
                scratch_used,
                sandbox.scratch_bytes,
            );
            let report = ExitReport {
                usage: ProcessUsage {
                    exit_code,
                    signal,
                    wall_ms: u64::try_from(wall.as_millis()).unwrap_or(u64::MAX),
                    cpu_ms: Some(u64::try_from(usage.cpu.as_millis()).unwrap_or(u64::MAX)),
                    peak_memory_bytes: usage.memory_peak,
                    killed: killed || limit_hit.is_some(),
                    warm: Some(self.warm),
                },
                limit_hit,
            };
            let span = tracing::Span::current();
            span.record("cgroup.oom_kill", events.oom_kill);
            if let Some(limit) = limit_hit {
                span.record("limit_hit", limit_name(limit));
            }
            if let Some(code) = exit_code {
                span.record("process.exit_code", code);
            }
            if let Some(signal) = signal {
                span.record("process.signal", signal);
            }
            span.record("process.cpu_ms", report.usage.cpu_ms.unwrap_or(0));
            if let Some(peak) = report.usage.peak_memory_bytes {
                span.record("process.peak_memory_bytes", peak);
            }
            span.record("process.wall_ms", report.usage.wall_ms);
            span.record("process.killed", report.usage.killed);
            report
        }
        .instrument(span)
        .await;
        sandbox.teardown().await;
        drop(self.taken.take());
        report
    }
}

impl Drop for BwrapLaunched {
    fn drop(&mut self) {
        if let Some(watch) = self.cpu_watch.take() {
            watch.abort();
        }
        // Dropped without finish (a cancelled caller): kill and reap in the
        // background, tracked so shutdown waits for it.
        if let Some(sandbox) = self.sandbox.take() {
            if let Some(cgroup) = &sandbox.cgroup {
                let _ = cgroup.kill();
            }
            let taken = self.taken.take();
            self.inner.tracker.spawn(async move {
                sandbox.teardown().await;
                drop(taken);
            });
        }
    }
}

fn limit_name(limit: LimitHit) -> &'static str {
    match limit {
        LimitHit::Memory => "memory",
        LimitHit::Cpu => "cpu",
        LimitHit::Pids => "pids",
        LimitHit::Scratch => "scratch",
    }
}

/// The limit that ended a process, from what the cgroup and the service
/// observed, never from an exit code the program chose.
pub(crate) fn attribute(
    events: crate::cgroup::LimitEvents,
    cpu_exceeded: bool,
    signal: Option<i32>,
    exit_code: Option<i32>,
    scratch_used: u64,
    scratch_bytes: u64,
) -> Option<LimitHit> {
    // V8 aborts with SIGTRAP at its heap limit. A program can SIGTRAP
    // itself (Deno lets a process signal itself), which only earns its own
    // run the out-of-memory message.
    if events.oom_kill || signal == Some(libc::SIGTRAP) {
        return Some(LimitHit::Memory);
    }
    if cpu_exceeded {
        return Some(LimitHit::Cpu);
    }
    if events.pids_max {
        return Some(LimitHit::Pids);
    }
    if exit_code != Some(0) && scratch_used + SCRATCH_SLACK >= scratch_bytes {
        return Some(LimitHit::Scratch);
    }
    None
}

/// Kill the sandbox at `path` once its CPU time passes `max_cpu`.
async fn watch_cpu(path: PathBuf, max_cpu: Duration, exceeded: Arc<AtomicBool>) {
    let mut samples = tokio::time::interval(CPU_SAMPLE);
    loop {
        samples.tick().await;
        let used = std::fs::read_to_string(path.join("cpu.stat"))
            .ok()
            .and_then(|stat| {
                crate::cgroup::key_values(&stat)
                    .into_iter()
                    .find(|(key, _)| *key == "usage_usec")
                    .map(|(_, value)| Duration::from_micros(value))
            });
        match used {
            Some(used) if used > max_cpu => {
                exceeded.store(true, Ordering::Relaxed);
                let _ = std::fs::write(path.join("cgroup.kill"), "1");
                return;
            }
            Some(_) => {}
            None => return,
        }
    }
}

/// The Deno argv a run profile's sandbox boots with (exposed for tests).
pub fn run_argv(profile: Profile, heap_mb: u32) -> Vec<std::ffi::OsString> {
    deno_argv(profile, &Sandbox::layout(profile), heap_mb)
}

/// `true` when `path` is an executable file.
pub fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

#[cfg(test)]
mod test;
