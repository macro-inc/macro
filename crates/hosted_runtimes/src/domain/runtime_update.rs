//! A manually requested service-only update for one dev teammate.

use std::future::Future;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use url::Url;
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

/// The request and its presigned, short-lived download URL. Its `Debug`
/// leaves the URL out.
#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct RuntimeBundle {
    pub(crate) version: String,
    pub(crate) digest: String,
    pub(crate) url: String,
}

impl std::fmt::Debug for RuntimeBundle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuntimeBundle")
            .field("version", &self.version)
            .field("digest", &self.digest)
            .finish_non_exhaustive()
    }
}

/// Where this deployment's runtime bundles download from: the bucket's
/// origin (`https://<bucket>.s3.<region>.amazonaws.com`), or for a path-style
/// endpoint, the origin and the bucket's path. A computer's enrollment names
/// the same one (`Deployment::runtime_bucket_url`), and its updater accepts
/// nothing else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleOrigin(Url);

/// An origin bundles cannot be downloaded from.
#[derive(Debug, thiserror::Error)]
#[error("a runtime bundle origin is an http(s) host and an optional path, nothing else")]
pub struct InvalidBundleOrigin;

impl BundleOrigin {
    /// `url` as an origin: `https` (or `http`, which only a local stack's
    /// LocalStack uses), a host, no credentials, query or fragment.
    pub fn new(url: Url) -> Result<Self, InvalidBundleOrigin> {
        let usable = matches!(url.scheme(), "https" | "http")
            && url.host_str().is_some_and(|host| !host.is_empty())
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none();
        usable.then_some(Self(url)).ok_or(InvalidBundleOrigin)
    }

    /// `version`'s bundle path below this origin.
    fn bundle_path(&self, version: &str) -> String {
        format!(
            "{}/agent-runtime-bundles/{version}/runtime.tar.zst",
            self.0.path().trim_end_matches('/')
        )
    }
}

impl RuntimeBundle {
    /// The request's own format, before it is recorded: storage and the
    /// guest's parser need nothing more. Where it downloads from is
    /// [`Self::valid`]'s check, made before the request runs.
    pub fn well_formed(&self) -> bool {
        let hex = |value: &str, len| {
            value.len() == len
                && value
                    .bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        };
        if !hex(&self.version, 40) || !hex(&self.digest, 64) || self.url.len() > 8192 {
            return false;
        }
        let Ok(url) = Url::parse(&self.url) else {
            return false;
        };
        let suffix = format!("/agent-runtime-bundles/{}/runtime.tar.zst", self.version);
        url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none()
            && url.path().ends_with(&suffix)
            && url.query_pairs().any(|(key, _)| key == "X-Amz-Signature")
    }

    /// Well formed, and a presigned download of this version's bundle from
    /// `origin` exactly: its scheme, host, port and bucket path.
    pub fn valid(&self, origin: &BundleOrigin) -> bool {
        if !self.well_formed() {
            return false;
        }
        let Ok(url) = Url::parse(&self.url) else {
            return false;
        };
        url.scheme() == origin.0.scheme()
            && url.host_str() == origin.0.host_str()
            && url.port() == origin.0.port()
            && url.path() == origin.bundle_path(&self.version)
    }
}

/// Terminal outcome; the guest's reason for not applying, when it gives
/// one, is on the `computer.runtime_update.guest` span, and the rest of its
/// diagnostics in its service journal.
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
}

/// What the guest reported while an update ran, in the order it happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeUpdateProgress {
    /// The runtime the update replaces: a bundle version, or `image`.
    Replacing(String),
    /// The fence is up: the agent takes no new work until it restarts.
    Fenced,
    /// The agent's service restart on the new runtime began.
    Restarted,
}

/// How a guest update ended, and what it replaced when the guest said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestRuntimeUpdateReport {
    /// The terminal outcome.
    pub outcome: RuntimeUpdateOutcome,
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
    ) -> impl Future<Output = Result<Option<RuntimeUpdateOutcome>, Self::Err>> + Send;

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
    /// starting an update does.
    fn finish_runtime_update(
        &self,
        holder: Uuid,
        id: Uuid,
        outcome: RuntimeUpdateOutcome,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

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
        Output = Result<Option<RuntimeUpdateOutcome>, crate::domain::service::ComputerError>,
    > + Send;
}

/// What installing a new computer's first runtime did
/// ([`crate::domain::ports::Fleet::install_first_runtime`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstInstall {
    /// `Applied` when the runtime is selected for the agent's first start
    /// (or the image already runs it); otherwise what the guest answered.
    pub outcome: RuntimeUpdateOutcome,
    /// Why the guest did not install it, as it said.
    pub reason: Option<String>,
}

/// The runtime release a new computer installs before its agent first
/// starts: the environment's desired release, as a bundle to download.
pub trait FirstRuntime: Send + Sync {
    /// The bundle, or `None` while the environment desires no release.
    // A boxed future keeps the trait object safe: the operator holds it as an
    // `Arc<dyn FirstRuntime>` so its type doesn't grow another generic.
    fn first_runtime(
        &self,
    ) -> futures::future::BoxFuture<'_, Result<Option<FirstRuntimeBundle>, rootcause::Report>>;
}

/// A release to install and its bundle (no `Debug`: the bundle's URL is
/// presigned).
#[derive(Clone)]
pub struct FirstRuntimeBundle {
    /// The release's version.
    pub release: semver::Version,
    /// Where and what to download.
    pub bundle: RuntimeBundle,
}

/// A host's fixed guest runtime update operation.
pub trait GuestRuntimeUpdate: Send + Sync {
    /// A transport error leaves the result unknown and the lease intact.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Run the image's updater and wait for verification or rollback,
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
