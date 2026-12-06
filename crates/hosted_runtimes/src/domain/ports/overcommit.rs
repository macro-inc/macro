//! Ports for overcommit: what a fleet measures of its host's memory, the
//! storage of hosts' settings, reports, hibernations and wakes, and which
//! computers are in use.

use std::future::Future;
use std::pin::Pin;

use chrono::{DateTime, Utc};

use macro_user_id::user_id::MacroUserIdStr;

use crate::domain::ids::{ComputerId, HostId};
use crate::domain::overcommit::telemetry::WakeReason;
use crate::domain::overcommit::{
    HostAgentLimits, HostOvercommit, MemoryReport, StoragePool, WakeAdmission,
};

/// Why a wake is asked for, kept with the request until the computer wakes.
/// When several ask before it does, the first asker's is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WakeRequest {
    /// What asked.
    pub cause: WakeReason,
    /// The asker's W3C trace context, so the wake joins its trace.
    pub traceparent: Option<String>,
}

/// A hibernated computer's pending wake, as the overcommit pass reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestedWake {
    /// The computer.
    pub computer_id: ComputerId,
    /// What first asked; `None` for a request stored before causes were.
    pub cause: Option<WakeReason>,
    /// The first asker's W3C trace context.
    pub traceparent: Option<String>,
}

/// What asking for an agent teammate's wake found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum AgentWakeRequest {
    /// No live computer runs the agent.
    NotAComputer,
    /// Its computer is not hibernated, so it needs no wake.
    Awake,
    /// Its computer is hibernated; the wake is asked for and the overcommit
    /// pass carries it out once the transaction commits.
    Requested,
}

/// Asks for the wake of the computer that runs an agent teammate inside
/// the caller's transaction, so the request commits with whatever made the
/// agent need waking (`crates/teammate_events`).
pub trait AgentWakeRequests<Transaction>: Send + Sync {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Ask, inside `transaction`, for a wake of the live computer that runs
    /// `agent`, if it is hibernated. Merges with a request already pending.
    fn request_agent_wake_in(
        &self,
        transaction: &mut Transaction,
        agent: &MacroUserIdStr<'_>,
        request: &WakeRequest,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<AgentWakeRequest, Self::Err>> + Send;
}

/// A host's memory as its fleet measured it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostMemory {
    /// Resident memory on the host, guests and host together.
    pub report: MemoryReport,
    /// The memory limits the host enforces itself.
    pub limits: HostLimitsState,
    /// Its storage pool, as the host last measured it.
    pub pool: StoragePool,
    /// This control plane's guests.
    pub guests: Vec<GuestUsage>,
}

/// Whether a host enforces [`HostAgentLimits`] itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostLimitsState {
    /// It does, at these (`None` until first set).
    Enforced(Option<HostAgentLimits>),
    /// It cannot (dev Docker: containers share no parent cgroup).
    Unsupported,
}

/// One guest's power and use, as the host measured them. Without
/// `private_memory_bytes` and `cpu_usage_microseconds` a guest is never
/// hibernated by relief.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuestUsage {
    /// The computer it runs.
    pub computer_id: ComputerId,
    /// Its memory is on disk and it has no process.
    pub hibernated: bool,
    /// Memory only it holds, in bytes; `None` without a process.
    pub private_memory_bytes: Option<u64>,
    /// Its memory the host swapped out, in bytes; `None` without a process.
    pub swap_bytes: Option<u64>,
    /// CPU time its process used since it started; `None` without a process.
    pub cpu_usage_microseconds: Option<u64>,
}

/// Storage for overcommit: hosts' settings and memory reports, and which
/// awake computers relief hibernated. A hibernated computer counts against
/// neither its host's allocation nor its live memory until it wakes.
pub trait OvercommitRepo: Send + Sync {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The host's settings, hardware and latest memory report.
    fn host_overcommit(
        &self,
        host: HostId,
    ) -> impl Future<Output = Result<Option<HostOvercommit>, Self::Err>> + Send;

    /// The disk quota of every computer and reservation that holds capacity
    /// on any host, each once: hosts prepare their `/home` sizes
    /// ([`crate::domain::image::sold_home_disk_gib`]).
    fn held_disk_gib(
        &self,
    ) -> impl Future<Output = Result<Vec<crate::domain::spec::DiskGib>, Self::Err>> + Send;

    /// Store the host's latest memory report; an older one never replaces a newer.
    fn record_memory_report(
        &self,
        host: HostId,
        report: MemoryReport,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Store the host's latest storage pool reading. A host that no longer
    /// measures its pool ([`StoragePool::NotMeasured`]) clears it; an older
    /// reading never replaces a newer.
    fn record_pool_report(
        &self,
        host: HostId,
        pool: StoragePool,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Record which of the host's computers are hibernated, as its fleet
    /// observed them at `at`: these are marked (keeping an earlier mark),
    /// every other computer on the host is cleared.
    fn sync_hibernated(
        &self,
        host: HostId,
        hibernated: &[ComputerId],
        at: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Mark one computer hibernated at `at`.
    fn mark_hibernated(
        &self,
        computer_id: ComputerId,
        at: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Ask for a hibernated computer to wake; the overcommit pass admits it
    /// as soon as its host has room. Returns whether it is hibernated (a
    /// computer holding memory needs no wake). A request already pending
    /// keeps its time, cause and trace context.
    fn request_wake(
        &self,
        computer_id: ComputerId,
        request: &WakeRequest,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// The host's hibernated computers whose wake was asked for, longest
    /// waiting first.
    fn wakes_requested(
        &self,
        host: HostId,
    ) -> impl Future<Output = Result<Vec<RequestedWake>, Self::Err>> + Send;

    /// Record when the computer's agent next has something scheduled, as its
    /// guest reported it; `None` when nothing is.
    fn set_next_wake(
        &self,
        computer_id: ComputerId,
        at: Option<DateTime<Utc>>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// The host's computers with something scheduled in `[after, before]`:
    /// relief keeps them awake. One due before `after` is stale (its guest
    /// stopped reporting) and keeps nothing awake.
    fn due_by(
        &self,
        host: HostId,
        after: DateTime<Utc>,
        before: DateTime<Utc>,
    ) -> impl Future<Output = Result<std::collections::HashSet<ComputerId>, Self::Err>> + Send;

    /// Ask for a wake of each of the host's hibernated computers with
    /// something scheduled in `[after, before]`, as [`Self::request_wake`]
    /// does; returns them.
    fn request_due_wakes(
        &self,
        host: HostId,
        after: DateTime<Utc>,
        before: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<std::collections::HashSet<ComputerId>, Self::Err>> + Send;

    /// Admit a hibernated computer's wake against its host, like a start,
    /// under the host's lock; an admitted computer counts against the host
    /// again at once. Undo with [`Self::mark_hibernated`] if the restore fails.
    fn admit_wake(
        &self,
        computer_id: ComputerId,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<WakeAdmission, Self::Err>> + Send;
}

/// What [`ComputersInUse::in_use`] resolves to.
pub type ComputersInUseFuture<'a> = Pin<
    Box<
        dyn Future<Output = Result<std::collections::HashSet<ComputerId>, rootcause::Report>>
            + Send
            + 'a,
    >,
>;

/// Which awake computers someone is using now: a live agent session or an
/// open shell or exec. Relief never hibernates them, however quiet their CPU.
/// Object-safe (boxed future) so the operator holds it as `Arc<dyn _>`.
pub trait ComputersInUse: Send + Sync + 'static {
    /// The computers among `candidates` in use.
    fn in_use<'a>(&'a self, candidates: &'a [ComputerId]) -> ComputersInUseFuture<'a>;
}

/// For control planes that cannot tell: every computer counts as in use, so
/// relief hibernates nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct EveryComputerInUse;

impl ComputersInUse for EveryComputerInUse {
    fn in_use<'a>(&'a self, candidates: &'a [ComputerId]) -> ComputersInUseFuture<'a> {
        Box::pin(async move { Ok(candidates.iter().copied().collect()) })
    }
}
