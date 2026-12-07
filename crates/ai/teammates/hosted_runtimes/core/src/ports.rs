//! What the computer services need from the outside world.

pub use crate::lifecycle::InstanceStatus;

use bot_id::BotId;
use harness_id::HarnessId;
use std::collections::HashMap;
use std::pin::Pin;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::enrollment::{DeviceSecret, Enrollment, EnrollmentGeneration, EnrollmentIssueError};
use crate::ids::{ComputerId, PairingId};
use crate::image::GuestImage;
use crate::lifecycle::{Effect, EffectWorker, Event, HostId, Rejected, SetupOutcome, TimerKind};
use crate::models::{
    Computer, ComputerRecord, ControlPlaneId, Host, HostAllocation, HostName, HostRecord,
    HostRegistration, NewReservation, Reservation, Reserved,
};

mod hosts;
pub use hosts::{HostAdminRepo, HostSettingsWrite};

mod overcommit;
pub use overcommit::{
    AgentWakeRequest, AgentWakeRequests, ComputersInUse, ComputersInUseFuture, EveryComputerInUse,
    GuestUsage, HostLimitsState, HostMemory, OvercommitRepo, RequestedWake, WakeRequest,
};

mod release_channels;
pub use release_channels::{ChannelResult, ReleaseChannels};

mod runtime_releases;
pub use runtime_releases::{BundleUrls, RuntimeReleaseCatalog};

mod usage;
pub use usage::UsageHistory;

/// Supplies advisory fleet operator presence at the caller's time.
pub trait FleetAttachmentSource: Send + Sync + 'static {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Read whether any operator is attached.
    fn attachment(
        &self,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<crate::models::FleetAttachment, Self::Err>> + Send;
}

/// Explicit attachment for callers with static operator knowledge and tests.
#[derive(Debug, Clone, Copy)]
pub struct StaticFleetAttachment(pub crate::models::FleetAttachment);

impl FleetAttachmentSource for StaticFleetAttachment {
    type Err = std::convert::Infallible;

    async fn attachment(
        &self,
        _now: DateTime<Utc>,
    ) -> Result<crate::models::FleetAttachment, Self::Err> {
        Ok(self.0)
    }
}

/// Storage could not be reached at all right now (no connection to be had
/// from the pool). An adapter reports it as the source of its error; the
/// passes skip that tick and retry on the next, never counting it as a
/// failed attempt. See [`crate::service::ComputerError::is_storage_unavailable`].
#[derive(Debug, thiserror::Error)]
#[error("computer storage is unavailable right now")]
pub struct StorageUnavailable(#[source] pub Box<dyn std::error::Error + Send + Sync + 'static>);

/// Classifies a fleet failure: a lost guest is replaced, a permanent
/// failure fails the computer at once, anything else is retried.
pub trait FleetError: std::error::Error + Send + Sync + 'static {
    /// True only when the addressed instance no longer exists.
    fn is_missing(&self) -> bool;
    /// True when retrying the same request cannot succeed, such as a
    /// request the fleet rejected as invalid.
    fn is_permanent(&self) -> bool;
    /// True when the instance exists but does not run now (hibernated,
    /// paused or stopped), so a program can't be run in it.
    fn is_not_running(&self) -> bool {
        false
    }
}

/// An effect waiting in the outbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingEffect {
    /// Outbox id; workers key idempotency on it.
    pub id: i64,
    /// Computer this operation addresses.
    pub computer_id: ComputerId,
    /// Lifecycle action to execute.
    pub effect: Effect,
    /// Number of failed execution attempts.
    pub attempts: u32,
    /// When the transition queued it.
    pub queued_at: DateTime<Utc>,
}

/// A timer that came due.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueTimer {
    /// Computer this operation addresses.
    pub computer_id: ComputerId,
    /// Timer event to deliver.
    pub kind: TimerKind,
    /// Time this timer becomes due.
    pub fire_at: DateTime<Utc>,
}

/// Why units could not be reserved.
#[derive(Debug, thiserror::Error)]
pub enum ReserveError<Err> {
    /// No host that can run a computer awake has enough sale capacity.
    #[error("no host has room for a computer")]
    SoldOut,
    /// Reservation storage failed.
    #[error(transparent)]
    Storage(Err),
}

/// Whose computers a worker serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostScope {
    /// Every host's.
    Every,
    /// Only these hosts': a control plane drives only the hosts it registered,
    /// never another control plane's.
    Only(Vec<HostId>),
}

impl HostScope {
    /// Whether a computer on `host` is in scope.
    pub fn includes(&self, host: HostId) -> bool {
        match self {
            Self::Every => true,
            Self::Only(hosts) => hosts.contains(&host),
        }
    }

    /// The hosts, `None` for every host: for storage queries.
    pub fn hosts(&self) -> Option<&[HostId]> {
        match self {
            Self::Every => None,
            Self::Only(hosts) => Some(hosts),
        }
    }
}

/// What applying an event to a stored computer did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Applied {
    /// The transition ran; the computer as stored afterwards.
    Changed(Box<Computer>),
    /// The lifecycle refused the request; nothing changed.
    Rejected(Rejected),
}

/// Computers, reservations, hosts, the effect outbox and timers, in one
/// store so an event and its effects commit together.
pub trait ComputerRepo: Send + Sync + 'static {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Serializes fleet enrollment with the harness claim transaction.
    type EnrollmentGuard: Send;

    /// Hold the enrollment guard through guest creation and claim checks.
    fn lock_enrollment(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<Self::EnrollmentGuard, Self::Err>> + Send;

    /// Store the hash of generation `generation`'s guest claim secret,
    /// replacing an unclaimed earlier issue of it. Called under the
    /// enrollment guard.
    fn record_guest_secret(
        &self,
        computer_id: ComputerId,
        generation: crate::enrollment::EnrollmentGeneration,
        secret_hash: [u8; 32],
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Whether the guest daemon claimed generation `generation`'s secret.
    fn guest_claimed(
        &self,
        computer_id: ComputerId,
        generation: crate::enrollment::EnrollmentGeneration,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Revoke every guest credential of the computer and drop its unclaimed
    /// secrets, so nothing of a destroyed computer can dial or claim again.
    fn revoke_guest_credentials(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Under the host lock: return what `reservation.purchase_key` already
    /// led to, or hold the purchase's units on the host, among those whose
    /// awake capacity fits them, with the most sold capacity left (sold
    /// capacity minus live computers and reservations), until it is
    /// converted. `expires_at` is recorded for replicas of the billed code
    /// during a deploy; nothing here reads it.
    fn reserve(
        &self,
        reservation: NewReservation,
        now: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<Reserved, ReserveError<Self::Err>>> + Send;

    /// In one transaction: delete the reservation, insert its computer,
    /// starting provisioning, and enqueue its creation. `None` when the
    /// reservation is gone (another worker converted or deleted it).
    fn convert_reservation(
        &self,
        reservation_id: ComputerId,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<Computer>, Self::Err>> + Send;

    /// Delete a reservation of a team being deleted; false when it was already gone.
    fn delete_reservation(
        &self,
        reservation_id: ComputerId,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// One reservation.
    fn reservation(
        &self,
        reservation_id: ComputerId,
    ) -> impl Future<Output = Result<Option<Reservation>, Self::Err>> + Send;

    /// The team's reservations, oldest first.
    fn team_reservations(
        &self,
        team_id: Uuid,
    ) -> impl Future<Output = Result<Vec<Reservation>, Self::Err>> + Send;

    /// Reservations created at or before `created_before`, oldest first, for the confirm worker.
    fn reservations_created_before(
        &self,
        created_before: DateTime<Utc>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<Reservation>, Self::Err>> + Send;

    /// Lock the computer and its host, run the lifecycle transition, and
    /// store the new state, its effects and its timers in one transaction.
    /// `None` when the computer does not exist; quarantine rejects events
    /// without changing work.
    fn apply(
        &self,
        computer_id: ComputerId,
        event: Event,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<Applied>, Self::Err>> + Send;

    /// Read a computer by identity, preserving quarantined rows as present.
    fn get(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<Option<ComputerRecord>, Self::Err>> + Send;

    /// The team's computers that are not released, oldest first.
    fn list_for_team(
        &self,
        team_id: Uuid,
    ) -> impl Future<Output = Result<Vec<ComputerRecord>, Self::Err>> + Send;

    /// The computer whose harness this is.
    fn find_by_harness(
        &self,
        harness_id: HarnessId,
    ) -> impl Future<Output = Result<Option<Computer>, Self::Err>> + Send;

    /// Every awake, unhibernated computer that has a harness, as `(harness, computer)`.
    fn awake_computers(
        &self,
    ) -> impl Future<Output = Result<Vec<(HarnessId, ComputerId)>, Self::Err>> + Send;

    /// [`Self::awake_computers`] without agent teammates' computers, which
    /// run no harnessd: the ones whose Claude sign-in state is refreshed.
    fn awake_person_computers(
        &self,
    ) -> impl Future<Output = Result<Vec<(HarnessId, ComputerId)>, Self::Err>> + Send;

    /// Attach the guest harness to its computer.
    fn set_harness(
        &self,
        computer_id: ComputerId,
        harness_id: HarnessId,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Record the first macrod connection; later calls keep the first time.
    fn mark_enrolled(
        &self,
        computer_id: ComputerId,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// How many live agents are bound to each computer's live harness;
    /// computers without any are absent.
    fn agent_counts(
        &self,
        computer_ids: &[ComputerId],
    ) -> impl Future<Output = Result<HashMap<ComputerId, u32>, Self::Err>> + Send;

    /// Record the image the guest was created from.
    fn record_image(
        &self,
        computer_id: ComputerId,
        image: &GuestImage,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Record `installed` as what a computer's guest installed before its
    /// agent first started, so the release rollout counts it on its
    /// bundle. Only while it records nothing: an update's outcome is never
    /// overwritten. True when it was recorded.
    fn record_first_runtime(
        &self,
        computer_id: ComputerId,
        installed: &crate::runtime_update::RunningRuntime,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Record the coding agent the computer came with.
    fn set_default_agent(
        &self,
        computer_id: ComputerId,
        agent_id: BotId,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Record that the team finished the guided setup; later calls keep the
    /// first time. Returns the computer, or `None` when it does not exist.
    fn complete_setup(
        &self,
        computer_id: ComputerId,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<ComputerRecord>, Self::Err>> + Send;

    /// Computers the fleet should hold an instance for on `host`, including quarantined ids.
    fn instances_expected(
        &self,
        host: HostId,
    ) -> impl Future<Output = Result<Vec<ComputerRecord>, Self::Err>> + Send;

    /// Lease up to `limit` due effects for `worker` of computers in `scope`;
    /// a leased effect is hidden from other workers until `lease_until`.
    /// Exclude quarantined owners before the limit.
    fn lease_effects(
        &self,
        worker: EffectWorker,
        scope: HostScope,
        limit: u32,
        now: DateTime<Utc>,
        lease_until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<PendingEffect>, Self::Err>> + Send;

    /// Return only these unfinished fleet leases, provided they still have this deadline.
    /// Never release another worker's leases or overwrite a recorded retry backoff.
    fn release_effects(
        &self,
        ids: &[i64],
        lease_until: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Delete a successfully executed outbox effect.
    fn complete_effect(&self, id: i64) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Atomically complete a fleet effect and apply its completion event.
    /// A lost write leaves both the effect and the lifecycle unchanged for retry.
    fn finish_effect(
        &self,
        id: i64,
        completion: Option<Event>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Record a failed attempt and run the effect again at `retry_at`.
    fn retry_effect(
        &self,
        id: i64,
        error: String,
        retry_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Timers of computers in `scope` due at `now`, oldest first; exclude
    /// quarantined owners before the limit.
    fn due_timers(
        &self,
        scope: HostScope,
        now: DateTime<Utc>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<DueTimer>, Self::Err>> + Send;

    /// Delete the timer if it is still the one that came due and apply its
    /// event, in one transaction. A timer replaced meanwhile is left alone.
    fn fire_timer(
        &self,
        timer: DueTimer,
        instance_status: Option<InstanceStatus>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<Computer>, Self::Err>> + Send;

    /// Give healthy computers' macrod timers a fresh grace after startup, scoped to the host.
    fn postpone_daemon_timers(
        &self,
        host: HostId,
        deadline: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Insert or refresh a host and its capacity.
    fn register_host(
        &self,
        registration: HostRegistration,
    ) -> impl Future<Output = Result<Host, Self::Err>> + Send;

    /// Refresh operator presence without changing host capacity or startup timers.
    fn heartbeat_host(
        &self,
        host: HostId,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Every host purchases may be placed on (admitting hosts), with
    /// what its computers and reservations hold, by host id.
    fn allocation(&self) -> impl Future<Output = Result<Vec<HostAllocation>, Self::Err>> + Send;

    /// Every host row, with its backend and connection, oldest first.
    fn hosts(&self) -> impl Future<Output = Result<Vec<HostRecord>, Self::Err>> + Send;
}

/// Takes back an agent teammate whose computer was released after failing
/// its first start: the agent teammates domain, which depends on this crate,
/// implements it.
pub trait AgentInvites: Send + Sync + 'static {
    /// Undo failure; the effect is retried.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Remove `agent` from `team_id` as removing an agent does, keeping its
    /// account. Idempotent: an agent already taken back is done.
    fn undo_invite(
        &self,
        team_id: Uuid,
        agent: &macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// The VMs (or dev containers) computers run in.
/// Instance operations classify a lost guest with [`FleetError::is_missing`].
/// Stop and destroy succeed when the instance is already absent.
pub trait Fleet: Send + Sync + 'static {
    /// Adapter failure type.
    type Err: FleetError;

    /// Stable owner of every instance this fleet creates and lists.
    fn control_plane_id(&self) -> &ControlPlaneId;

    /// Create lazily: an existing guest with the same generation and claimed
    /// pairing completes without polling `enrollment.issue()`. An unclaimed
    /// guest gets a fresh payload and restarts its enrollment units, preserving guest uptime.
    /// A new guest boots `image` and gets a data disk, reusing one a lost
    /// guest left (the guest enrolls again for the newer generation).
    /// Returns the image the guest runs: an existing guest keeps its own.
    fn create(
        &self,
        computer: &Computer,
        generation: EnrollmentGeneration,
        enrollment: &impl FleetEnrollment,
        image: &GuestImage,
        start: bool,
    ) -> impl Future<Output = Result<GuestImage, Self::Err>> + Send;

    /// Start the guest if stopped.
    fn start(&self, computer_id: ComputerId) -> impl Future<Output = Result<(), Self::Err>> + Send;
    /// Stop the guest if running.
    fn stop(&self, computer_id: ComputerId) -> impl Future<Output = Result<(), Self::Err>> + Send;
    /// Restart the guest.
    fn restart(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
    /// Restart the computer's daemon without rebooting the guest: macrod on
    /// a person's computer, the teammate guest daemon on an agent's.
    fn restart_daemon(
        &self,
        computer_id: ComputerId,
        role: crate::enrollment::ComputerRole,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
    /// Delete the instance, then its data disk. Missing ones are not an error.
    fn destroy(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Delete the one-time enrollment once macrod has used it.
    fn clear_enrollment(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Whether enforced fleet limits still match the recorded sale. Never resize here.
    fn resources_match(
        &self,
        computer: &Computer,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Only instances stamped with this fleet's control-plane identity.
    fn instances(&self) -> impl Future<Output = Result<Vec<FleetInstance>, Self::Err>> + Send;

    /// The host this fleet drives, for registration.
    fn host(&self) -> impl Future<Output = Result<HostRegistration, Self::Err>> + Send;

    /// The host's memory now: its resident memory, the limit on its guests
    /// and what each of this control plane's guests holds.
    fn memory(&self) -> impl Future<Output = Result<HostMemory, Self::Err>> + Send;

    /// Have the host enforce `limits` itself. Called only on a fleet whose
    /// [`HostMemory::limits`] is [`HostLimitsState::Enforced`].
    fn set_host_limits(
        &self,
        limits: crate::overcommit::HostAgentLimits,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Save the guest's memory to its disk and end its process; `start`
    /// restores it. The computer stays on to the lifecycle.
    fn hibernate(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Run `argv` in the guest as its [`GUEST_USER`], without a TTY. Resolves
    /// once the program started; a missing guest is [`FleetError::is_missing`].
    fn exec(
        &self,
        computer_id: ComputerId,
        argv: &[&str],
    ) -> impl Future<Output = Result<GuestProcess<Self::Err>, Self::Err>> + Send;
}

/// The fleets one control plane drives: every Firecracker host row, or a
/// home host its environment configures (the local Docker host), which
/// registers itself. A single [`Fleet`] is a control plane with only a home
/// host.
pub trait Fleets: Send + Sync + 'static {
    /// The fleet every host is driven through.
    type Fleet: Fleet;
    /// Why a host row cannot be driven: no credentials or no connection.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The home host's fleet; `None` when every host is a row.
    fn home(&self) -> Option<&Self::Fleet>;

    /// Whether this control plane drives the row `host`, other than the
    /// home host. A row it drives but cannot reach is reported, never skipped;
    /// a row it does not drive belongs to another control plane.
    fn drives(&self, host: &HostRecord) -> bool;

    /// The fleet driving the row `host`, other than the home host. Building
    /// one makes no request; an unchanged row gets the same fleet back.
    fn fleet(&self, host: &HostRecord) -> Result<FleetHandle<'_, Self::Fleet>, Self::Err>;
}

/// A fleet a [`Fleets`] hands out: its home fleet, or a shared one built
/// from a host row.
pub enum FleetHandle<'a, Machines> {
    /// The home host's fleet.
    Home(&'a Machines),
    /// Another host's fleet.
    Host(std::sync::Arc<Machines>),
}

impl<Machines> std::ops::Deref for FleetHandle<'_, Machines> {
    type Target = Machines;

    fn deref(&self) -> &Machines {
        match self {
            Self::Home(fleet) => fleet,
            Self::Host(fleet) => fleet,
        }
    }
}

/// A single fleet drives only its home host.
#[derive(Debug, thiserror::Error)]
#[error("this control plane drives only its home host, not {host}")]
pub struct HomeHostOnly {
    /// The host row that was asked for.
    pub host: HostName,
}

impl<Machines: Fleet> Fleets for Machines {
    type Fleet = Machines;
    type Err = HomeHostOnly;

    fn home(&self) -> Option<&Machines> {
        Some(self)
    }

    fn drives(&self, _host: &HostRecord) -> bool {
        false
    }

    fn fleet(&self, host: &HostRecord) -> Result<FleetHandle<'_, Machines>, HomeHostOnly> {
        Err(HomeHostOnly {
            host: host.name.clone(),
        })
    }
}

/// The guest account [`Fleet::exec`] runs programs as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuestUser {
    /// Numeric user id.
    pub uid: u32,
    /// Numeric group id.
    pub gid: u32,
    /// `HOME`, also the working directory.
    pub home: &'static str,
    /// `PATH`: setuid wrappers, then the system profile.
    pub path: &'static str,
}

/// The image's `macro` user.
pub const GUEST_USER: GuestUser = GuestUser {
    uid: 1000,
    gid: 1000,
    home: "/home/macro",
    path: "/run/wrappers/bin:/run/current-system/sw/bin",
};

/// A program running in a guest as [`GUEST_USER`], without a TTY.
///
/// Stderr is not streamed: the adapter keeps a bounded tail and logs it at
/// debug on a non-zero exit. Read `stdout` while awaiting `exit`; a full
/// stdout blocks the program like a full pipe. Dropping the process kills or
/// detaches it.
pub struct GuestProcess<Err> {
    /// The program's stdin; dropping it closes the program's stdin.
    pub stdin: Pin<Box<dyn tokio::io::AsyncWrite + Send>>,
    /// The program's stdout.
    pub stdout: Pin<Box<dyn tokio::io::AsyncRead + Send>>,
    /// The exit code, once the program ended and stdout is drained.
    pub exit: Pin<Box<dyn Future<Output = Result<i32, Err>> + Send>>,
}

impl<Err: 'static> GuestProcess<Err> {
    /// The same process, its exit failure converted with `map`.
    pub fn map_err<Other>(
        self,
        map: impl FnOnce(Err) -> Other + Send + 'static,
    ) -> GuestProcess<Other> {
        let exit = self.exit;
        GuestProcess {
            stdin: self.stdin,
            stdout: self.stdout,
            exit: Box::pin(async move { exit.await.map_err(map) }),
        }
    }
}

impl<Err> std::fmt::Debug for GuestProcess<Err> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GuestProcess")
            .finish_non_exhaustive()
    }
}

/// Ownership and age observed on the guest, independent of the computer row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FleetInstance {
    /// Computer this operation addresses.
    pub computer_id: ComputerId,
    /// Observed guest status.
    pub status: InstanceStatus,
    /// Owner identity shared by control-plane replicas.
    pub control_plane_id: ControlPlaneId,
    /// Missing or malformed timestamps never permit orphan deletion.
    pub created_at: Option<DateTime<Utc>>,
}

/// A harness pre-approved for a person's computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostedPairing {
    /// One-time enrollment pairing.
    pub pairing_id: PairingId,
    /// Secret used to claim the pairing.
    pub device_secret: DeviceSecret,
}

/// What a computer's buyer hears when its first setup ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupNotice {
    /// The computer that was set up.
    pub computer_id: ComputerId,
    /// The team that owns the computer.
    pub team_id: Uuid,
    /// The computer's harness, once created.
    pub harness_id: Option<HarnessId>,
    /// The computer's name when the notice is sent.
    pub computer_name: String,
    /// Who bought the computer; for an agent teammate's, its inviter.
    pub buyer: macro_user_id::user_id::MacroUserIdStr<'static>,
    /// The agent teammate the computer runs, if it was bought for one.
    pub agent: Option<macro_user_id::user_id::MacroUserIdStr<'static>>,
    /// Ready, or why setup failed.
    pub outcome: SetupOutcome,
}

/// Telling a buyer how setup ended.
pub trait SetupNotices: Send + Sync + 'static {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Deliver `notice`. Delivering the same notice again (an effect
    /// retried or redelivered) must not notify twice.
    fn send(&self, notice: SetupNotice) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// The harness registry macrod pairs with.
pub trait Harnesses: Send + Sync + 'static {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Create, or re-key, the team harness for a person's computer, with the
    /// pairing its macrod claims.
    fn create_hosted_pairing(
        &self,
        computer: &Computer,
    ) -> impl Future<Output = Result<HostedPairing, Self::Err>> + Send;

    /// Create the team harness for an agent's computer, or find it: no
    /// pairing, since its guest daemon claims its own credential.
    fn create_hosted_harness(
        &self,
        computer: &Computer,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Whether this exact pairing has been claimed, independently of presence.
    fn pairing_claimed(
        &self,
        pairing_id: PairingId,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// The computer a harness runs on, if it is a computer's.
    fn computer_for(
        &self,
        harness_id: HarnessId,
    ) -> impl Future<Output = Result<Option<ComputerId>, Self::Err>> + Send;

    /// Delete the computer's harness, its credential and every agent bound
    /// to it, so no agent is left on a machine that is gone; absent is fine.
    /// Safe to repeat: a retry still finds agents bound to a deleted harness.
    fn revoke(&self, computer: &Computer) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Ask for the agent teammate of `computer_id` (enrollment `generation`)
    /// to be handed to its guest daemon (`agent.deliver`), so the guest
    /// starts it. Carries no credential: the replica holding the guest's
    /// socket issues the agent's environment and sends it. Not confirmed
    /// here: the agent's own online report is.
    fn deliver_agent(
        &self,
        computer_id: ComputerId,
        generation: crate::enrollment::EnrollmentGeneration,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Hand the agent teammate of `computer_id` its environment again, issued
    /// afresh for its running guest (`generation`), to its guest daemon
    /// ([`agent_redelivery`](crate::agent_redelivery)). Waits for
    /// the replica holding the guest's socket: whether the guest installed
    /// it, or that another redelivery of the computer is under way. Carries
    /// no credential.
    fn redeliver_agent(
        &self,
        computer_id: ComputerId,
        generation: crate::enrollment::EnrollmentGeneration,
    ) -> impl Future<Output = Result<crate::agent_redelivery::RedeliveryHandOff, Self::Err>> + Send;

    /// Give the team a coding agent on the computer's harness, created by the
    /// buyer. Skips when an agent is already bound to the harness.
    fn create_default_agent(
        &self,
        computer: &Computer,
        harness_id: HarnessId,
    ) -> impl Future<Output = Result<DefaultAgent, Self::Err>> + Send;
}

/// What [`Harnesses::create_default_agent`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum DefaultAgent {
    /// A new team agent now runs on the harness.
    Created {
        /// The new agent's bot.
        agent_id: BotId,
    },
    /// The harness already had an agent; nothing was created.
    AlreadyBound,
}

/// Who may buy a computer: computers are free, but for paying teams only.
pub trait PaidPlan: Send + Sync + 'static {
    /// Refuse a team that isn't on a paid plan.
    fn require_paid_plan(
        &self,
        team_id: Uuid,
    ) -> impl Future<Output = Result<(), PaidPlanError>> + Send;
}

/// Why a team may not buy a computer.
#[derive(Debug, thiserror::Error)]
pub enum PaidPlanError {
    /// The team has no active subscription.
    #[error("the team has no active subscription")]
    NoSubscription,
    /// The team's subscription is in a trial: computers are for paying
    /// teams only.
    #[error("Computers are available on paid plans. Your team is on a trial.")]
    TeamOnTrial,
    /// The team's plan could not be read.
    #[error("could not read the team's plan: {0:?}")]
    Provider(rootcause::Report),
}

/// A lazy one-time enrollment, requested only after the fleet checks its guest.
/// It borrows the operator for the duration of one Create effect.
pub trait FleetEnrollment: Send + Sync {
    /// Whether the guest's daemon claimed its credential, from what is
    /// persisted, not from socket presence: on a person's computer, the
    /// harness pairing the fleet recorded for it (`pairing`; none is never
    /// claimed); on an agent's, its guest claim of this generation.
    fn claimed(
        &self,
        pairing: Option<PairingId>,
    ) -> impl Future<Output = Result<bool, EnrollmentIssueError>> + Send;

    /// Rotate credentials and pairing, without retaining or replaying plaintext.
    fn issue(&self) -> impl Future<Output = Result<Enrollment, EnrollmentIssueError>> + Send;
}
