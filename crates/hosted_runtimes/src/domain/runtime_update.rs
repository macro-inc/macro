//! A manually requested service-only update for one dev teammate.

use std::future::Future;

use chrono::{DateTime, Duration, Utc};
pub use teammate_guest_protocol::runtime::{
    BundleOrigin, GuestRuntimeOutcome, InvalidBundleOrigin, RuntimeBundle, RuntimeRefusal,
    RuntimeUpdateProgress,
};
use uuid::Uuid;

use crate::domain::ids::{ComputerId, HostId};
use crate::domain::release_channel::ChannelName;
use crate::domain::release_rollout::{RolloutAttempt, RolloutBatch, RolloutScope, RolloutStart};

#[cfg(test)]
mod test;

/// How long after an update's restart an online report still ends its
/// downtime. The guest transaction ends within its `RuntimeMaxSec` (800 s),
/// so a later report is an unrelated start, such as a reboot days after a
/// failed rollback, and would record a false multi-day downtime.
pub const BACK_ONLINE_WINDOW: Duration = Duration::minutes(30);

/// A runtime bundle by what it is: the source commit it was built from and
/// the digest of its archive.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BundleIdentity {
    /// The commit on `main` it was built from (40 hex digits).
    pub commit: String,
    /// The SHA-256 of its `runtime.tar.zst`, lowercase hex.
    pub digest: String,
}

impl BundleIdentity {
    /// The identity of `bundle`.
    pub fn of(bundle: &RuntimeBundle) -> Self {
        Self {
            commit: bundle.version.clone(),
            digest: bundle.digest.clone(),
        }
    }
}

/// What a computer runs, when the control plane knows: the bundle an
/// applied install or update put there, and the release it was, if it was
/// one (an operator's bundle need not be).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningRuntime {
    /// The bundle.
    pub bundle: BundleIdentity,
    /// The release the bundle was installed as.
    pub release: Option<semver::Version>,
}

/// Terminal outcome. A guest's refusal names its reason
/// ([`RuntimeUpdateResult::refusal`]); the rest of its diagnostics are on its
/// `teammates.guest.runtime.update` span and in its service journal.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    strum::EnumString,
    strum::AsRefStr,
    serde::Serialize,
    serde::Deserialize,
)]
#[strum(serialize_all = "snake_case")]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum RuntimeUpdateOutcome {
    /// The requested digest is running and chat is ready.
    Applied,
    /// The guest or control plane refused the request before replacing it.
    Refused,
    /// The previous runtime came back ready.
    RolledBack,
    /// The previous runtime was selected but failed readiness.
    RollbackFailed,
    /// No remaining attempt could fit before the deadline.
    Expired,
    /// Recovery could not establish settlement after repeated probes.
    NeedsOperator,
    /// The agent could not be drained or fenced in time (work in flight, a
    /// land or restart pending, or the agent frozen): nothing changed, and
    /// the request can be queued again later.
    Busy,
    /// The repository's head failed the bundle's revision checks: nothing
    /// changed, and this bundle cannot run it.
    Incompatible,
    /// An operator ended it before the guest reported any step of it
    /// (`teammates_admin runtime abandon`): no try of the computer.
    Abandoned,
}

impl From<GuestRuntimeOutcome> for RuntimeUpdateOutcome {
    fn from(outcome: GuestRuntimeOutcome) -> Self {
        match outcome {
            GuestRuntimeOutcome::Applied {} => Self::Applied,
            GuestRuntimeOutcome::Refused { .. } => Self::Refused,
            GuestRuntimeOutcome::RolledBack {} => Self::RolledBack,
            GuestRuntimeOutcome::RollbackFailed {} => Self::RollbackFailed,
            GuestRuntimeOutcome::Busy {} => Self::Busy,
            GuestRuntimeOutcome::Incompatible {} => Self::Incompatible,
        }
    }
}

/// A terminal outcome, with the guest's reason when the guest refused. A
/// refusal the control plane made itself (the computer asleep or its guest
/// unable to update) has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeUpdateResult {
    /// The outcome.
    pub outcome: RuntimeUpdateOutcome,
    /// Why the guest refused; only with [`RuntimeUpdateOutcome::Refused`].
    pub refusal: Option<RuntimeRefusal>,
}

impl From<RuntimeUpdateOutcome> for RuntimeUpdateResult {
    /// An outcome the guest gave no reason for.
    fn from(outcome: RuntimeUpdateOutcome) -> Self {
        Self {
            outcome,
            refusal: None,
        }
    }
}

impl From<GuestRuntimeOutcome> for RuntimeUpdateResult {
    fn from(outcome: GuestRuntimeOutcome) -> Self {
        let refusal = match outcome {
            GuestRuntimeOutcome::Refused { reason } => Some(reason),
            GuestRuntimeOutcome::Applied {}
            | GuestRuntimeOutcome::RolledBack {}
            | GuestRuntimeOutcome::RollbackFailed {}
            | GuestRuntimeOutcome::Busy {}
            | GuestRuntimeOutcome::Incompatible {} => None,
        };
        Self {
            outcome: outcome.into(),
            refusal,
        }
    }
}

/// How a guest update ended, and what it replaced when the guest said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestRuntimeUpdateReport {
    /// The terminal outcome.
    pub result: RuntimeUpdateResult,
    /// The runtime the update replaced: a bundle version, or `image`.
    pub from_version: Option<String>,
}

/// An update whose restarted agent reported online again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeUpdateDowntime {
    /// The update's id.
    pub id: Uuid,
    /// The bundle version it installs.
    pub to_version: String,
    /// The runtime it replaced, when the guest said.
    pub from_version: Option<String>,
    /// `None` while the update is still being verified.
    pub outcome: Option<RuntimeUpdateOutcome>,
    /// When the fence went up, if the controller saw it.
    pub fenced_at: Option<DateTime<Utc>>,
    /// When the agent's restart began.
    pub restarted_at: DateTime<Utc>,
    /// When the agent reported online again.
    pub back_online_at: DateTime<Utc>,
}

impl RuntimeUpdateDowntime {
    /// From the fence to the agent's online report: the teammate takes no
    /// new work for this long.
    pub fn unavailable(&self) -> Option<Duration> {
        self.fenced_at
            .map(|fenced_at| self.back_online_at - fenced_at)
    }

    /// From the restart to the agent's online report.
    pub fn offline(&self) -> Duration {
        self.back_online_at - self.restarted_at
    }
}

/// A claimed update.
pub struct RuntimeUpdate {
    /// Stable request id.
    pub id: Uuid,
    /// The single computer to update.
    pub computer: ComputerId,
    /// Immutable bundle identity and download source.
    pub bundle: RuntimeBundle,
    /// Upper bound on retries.
    pub deadline: DateTime<Utc>,
    /// Whether a previous lease may already have reached the guest.
    pub attempted: bool,
    /// The release rollout that started it, if one did.
    pub rollout: Option<RolloutBatch>,
    /// A rollout's update whose channel has since paused or moved to
    /// another release, or whose computer has left the channel: it starts
    /// nothing, and is deferred (not a try of the computer) until the
    /// channel rolls its release to it again.
    pub halted: bool,
}

/// Runtime update request storage.
pub trait RuntimeUpdates: Send + Sync {
    /// Storage error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Record a well-formed request for an eligible, unheld teammate on
    /// one of `hosts`: the hosts a control plane drives, since only those
    /// claim updates ([`Self::claim_runtime_update`]).
    fn request_runtime_update(
        &self,
        computer: ComputerId,
        bundle: &RuntimeBundle,
        hosts: &[HostId],
    ) -> impl Future<Output = Result<Option<Uuid>, Self::Err>> + Send;

    /// Record `starts`, in order, as updates of `scope`'s rollout, each as
    /// [`Self::request_runtime_update`] does, in one transaction that
    /// serializes the starts of one channel, so concurrent passes cannot
    /// overfill a batch. Nothing starts unless the channel is unpaused and
    /// rolls `scope.version` (its candidate, or with none its target). A
    /// start stops being recorded once the rollout has `max_in_flight`
    /// unsettled updates; a computer new to the rollout is skipped once
    /// `through` of the channel's current computers have updates of it. A
    /// computer no longer on the channel is skipped.
    /// Returns the computers started.
    fn request_rollout_updates(
        &self,
        scope: &RolloutScope,
        through: u32,
        max_in_flight: u32,
        starts: &[RolloutStart],
        hosts: &[HostId],
    ) -> impl Future<Output = Result<Vec<ComputerId>, Self::Err>> + Send;

    /// Every update of the rollout of `version` on `channel`, oldest first.
    fn rollout_attempts(
        &self,
        channel: &ChannelName,
        version: &semver::Version,
    ) -> impl Future<Output = Result<Vec<RolloutAttempt>, Self::Err>> + Send;

    /// One computer's updates in the rollout of `version` on `channel`.
    fn computer_rollout_attempts(
        &self,
        channel: &ChannelName,
        version: &semver::Version,
        computer: ComputerId,
    ) -> impl Future<Output = Result<Vec<RolloutAttempt>, Self::Err>> + Send;

    /// Read the terminal state by id. `None` means it is still pending.
    fn runtime_update_outcome(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<RuntimeUpdateResult>, Self::Err>> + Send;

    /// Claim one due request, including a request that needs to expire.
    /// A rollout's request is claimed only while no pass of its channel
    /// runs ([`crate::domain::ports::ReleaseChannels::lock_rollout`]): the
    /// claim is where it is authorized ([`RuntimeUpdate::halted`]), and
    /// from it until its outcome it counts as in flight, so no pass moves
    /// the channel past it meanwhile.
    fn claim_runtime_update(
        &self,
        holder: Uuid,
        lease: Duration,
        hosts: &[HostId],
    ) -> impl Future<Output = Result<Option<RuntimeUpdate>, Self::Err>> + Send;

    /// Defer a failed settlement probe or require image recovery after the limit.
    fn defer_runtime_update_settlement(
        &self,
        holder: Uuid,
        id: Uuid,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Stamp what the guest reported, only under the lease that runs the
    /// request: `Fenced` at `at` (clearing later stamps of an earlier
    /// attempt), `Restarted` at `at` (clearing an earlier online report),
    /// `Replacing` as the update's `from_version`.
    fn record_runtime_update_progress(
        &self,
        holder: Uuid,
        id: Uuid,
        progress: &RuntimeUpdateProgress,
        at: DateTime<Utc>,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Stamp `at` as when the agent came back online on the computer's
    /// newest update, when that update restarted the agent at or before
    /// `at`, within [`BACK_ONLINE_WINDOW`] of it, and has no online report yet.
    fn runtime_update_back_online(
        &self,
        computer: ComputerId,
        at: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<RuntimeUpdateDowntime>, Self::Err>> + Send;

    /// Publish `refused` for a request whose computer was not running at its
    /// claim, marked as deferred (no try of the guest), only under the lease
    /// that holds it.
    fn defer_runtime_update(
        &self,
        holder: Uuid,
        id: Uuid,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Publish a terminal outcome only under the lease that ran the request.
    /// An `applied` outcome records, in the same write, what the computer
    /// runs now: the request's release, or none for a bundle that is no
    /// release (the CLI's); `rollback_failed` records that what it runs is
    /// unknown (none). It takes the computer's row before the request's, as
    /// starting an update does. A refusal keeps the guest's reason.
    fn finish_runtime_update(
        &self,
        holder: Uuid,
        id: Uuid,
        result: RuntimeUpdateResult,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// End unsettled request `id` as [`RuntimeUpdateOutcome::Abandoned`],
    /// whoever holds its lease, only while the guest has reported no step
    /// of it (no fence, replacement, restart or online report): stamp
    /// `finished_at` and release the lease, so it no longer holds its
    /// computer. A lease holder's later stamps and outcome are then
    /// ignored, as for any settled request. When a lease ever held it, the
    /// guest may have been sent it, so what the computer runs is recorded
    /// as unknown in the same write ([`Self::forget_runtime_version`]).
    /// Abandoning an abandoned request again answers
    /// [`RuntimeUpdateAbandoned::Abandoned`].
    fn abandon_runtime_update(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<RuntimeUpdateAbandoned, Self::Err>> + Send;

    /// Clear the hold of request `id`, which ended
    /// [`RuntimeUpdateOutcome::NeedsOperator`]: stamp `cleared_at`, so it no
    /// longer holds its computer against moves, image upgrades and the
    /// rollout. Clearing a cleared hold again answers
    /// [`RuntimeUpdateHoldCleared::Cleared`].
    fn clear_runtime_update_hold(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<RuntimeUpdateHoldCleared, Self::Err>> + Send;

    /// Under the lease that holds request `id`: record that what its
    /// computer runs is unknown (no release). For a request an earlier
    /// lease may have run on the guest before its outcome was lost: the
    /// swap may have happened, so the release recorded before may no
    /// longer run, and a rollout rolls its release to it again.
    fn forget_runtime_version(
        &self,
        holder: Uuid,
        id: Uuid,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;
}

/// Why an operator abandons a runtime update: a closed set, within the
/// audit log's, never free text.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    strum::IntoStaticStr,
    strum::EnumString,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum AbandonReason {
    /// Its computer's agent is removed or recreated, which the update
    /// holds up.
    Recreate,
    /// None of these.
    Other,
}

/// What abandoning a runtime update found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeUpdateAbandoned {
    /// It is abandoned: now, or by an earlier abandon this repeats.
    Abandoned,
    /// No such update.
    NotFound,
    /// It already ended with another outcome.
    Settled(RuntimeUpdateOutcome),
    /// The guest reported a step of it (fenced, replacing or restarted): a
    /// started transaction finishes or rolls back on the guest.
    Started,
}

/// What clearing a runtime update's hold found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeUpdateHoldCleared {
    /// Its hold is cleared: now, or by an earlier clear this repeats.
    Cleared,
    /// No such update.
    NotFound,
    /// It holds nothing to clear: still pending (`None`), or it ended
    /// with another outcome.
    NotHeld(Option<RuntimeUpdateOutcome>),
}

/// What an operator's request for one computer's runtime update did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeUpdateRequested {
    /// Recorded under this id; the runtime update pass runs it.
    Recorded(Uuid),
    /// The bundle is not from this deployment's runtime bucket, which the
    /// computer's updater would refuse.
    NotFromBucket,
    /// The computer is not a running agent teammate's on a host this
    /// control plane drives, or something else holds it.
    Ineligible,
}

/// An operator's runtime update commands (`teammates_admin runtime`, through
/// agent_harness_service's internal routes).
pub trait RuntimeUpdateAdmin: Send + Sync {
    /// Request `computer`'s update to `bundle`.
    fn request(
        &self,
        computer: ComputerId,
        bundle: &RuntimeBundle,
    ) -> impl Future<Output = Result<RuntimeUpdateRequested, crate::domain::service::ComputerError>> + Send;

    /// `id`'s outcome; `None` while it is pending.
    fn outcome(
        &self,
        id: Uuid,
    ) -> impl Future<
        Output = Result<Option<RuntimeUpdateResult>, crate::domain::service::ComputerError>,
    > + Send;

    /// Abandon `id` when its guest has not started it
    /// ([`RuntimeUpdates::abandon_runtime_update`]).
    fn abandon(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<RuntimeUpdateAbandoned, crate::domain::service::ComputerError>> + Send;

    /// Clear `id`'s operator hold
    /// ([`RuntimeUpdates::clear_runtime_update_hold`]).
    fn clear_hold(
        &self,
        id: Uuid,
    ) -> impl Future<
        Output = Result<RuntimeUpdateHoldCleared, crate::domain::service::ComputerError>,
    > + Send;
}

/// A host's fixed guest runtime update operation.
pub trait GuestRuntimeUpdate: Send + Sync {
    /// A transport error leaves the result unknown and the lease intact.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Run the guest daemon's `runtime.update` and wait for verification or rollback,
    /// sending each step the guest reports to `progress` as it happens.
    fn update_guest_runtime(
        &self,
        computer: ComputerId,
        update: Uuid,
        bundle: &RuntimeBundle,
        progress: tokio::sync::mpsc::UnboundedSender<RuntimeUpdateProgress>,
    ) -> impl Future<Output = Result<GuestRuntimeUpdateReport, Self::Err>> + Send;
    /// Confirm there is no live transaction or recovery in the guest.
    fn runtime_update_settled(
        &self,
        computer: ComputerId,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}
