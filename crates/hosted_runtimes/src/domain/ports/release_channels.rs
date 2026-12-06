//! Port for teammate runtime release channels and each computer's channel.

use std::future::Future;

use chrono::{DateTime, Utc};
use semver::Version;

use crate::domain::ids::{ComputerId, HostId};
use crate::domain::release_channel::{
    ChannelName, ChannelSettings, NewReleaseChannel, PauseReason, ReleaseChannel,
    ReleaseChannelError,
};
use crate::domain::release_rollout::ChannelComputer;
use crate::domain::runtime_update::BundleIdentity;

/// The result of a [`ReleaseChannels`] call.
pub type ChannelResult<T, Err> = Result<T, ReleaseChannelError<Err>>;

/// Storage of release channels and of which channel and runtime release
/// each computer has.
pub trait ReleaseChannels: Send + Sync {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;
    /// A held rollout lock ([`Self::lock_rollout`]); dropping it releases it.
    type RolloutLock: Send;

    /// Every channel, by name.
    fn list(&self) -> impl Future<Output = ChannelResult<Vec<ReleaseChannel>, Self::Err>> + Send;

    /// The channel named `name`, if any.
    fn get(
        &self,
        name: &ChannelName,
    ) -> impl Future<Output = ChannelResult<Option<ReleaseChannel>, Self::Err>> + Send;

    /// The default channel, if one is.
    fn default_channel(
        &self,
    ) -> impl Future<Output = ChannelResult<Option<ReleaseChannel>, Self::Err>> + Send;

    /// Create `channel`, with no target or candidate. Refused with
    /// [`ReleaseChannelError::Exists`] for a taken name, and
    /// [`ReleaseChannelError::DefaultTaken`] when it would be a second
    /// default.
    fn create(
        &self,
        channel: NewReleaseChannel,
        now: DateTime<Utc>,
    ) -> impl Future<Output = ChannelResult<ReleaseChannel, Self::Err>> + Send;

    /// Replace `name`'s settings, only while they are still `read`:
    /// [`ReleaseChannelError::Changed`] when another write changed them since
    /// the caller read them, so no change is silently undone;
    /// [`ReleaseChannelError::DefaultTaken`] when it would be a second
    /// default.
    fn update_settings(
        &self,
        name: &ChannelName,
        read: &ChannelSettings,
        settings: &ChannelSettings,
        now: DateTime<Utc>,
    ) -> impl Future<Output = ChannelResult<ReleaseChannel, Self::Err>> + Send;

    /// Make `version` `name`'s candidate, replacing any other;
    /// [`ReleaseChannelError::WrongMajor`] unless it is a release of the
    /// channel's major, [`ReleaseChannelError::BuildMetadata`] when it
    /// carries build metadata. Storage does not know the release catalog:
    /// callers check that `version` is released
    /// ([`crate::domain::ports::RuntimeReleaseCatalog::get`]) first.
    fn set_candidate(
        &self,
        name: &ChannelName,
        version: &Version,
        now: DateTime<Utc>,
    ) -> impl Future<Output = ChannelResult<ReleaseChannel, Self::Err>> + Send;

    /// An operator's direct target: make `version` `name`'s target at once
    /// and drop its candidate (a channel's first target, or a rollback that
    /// should not wait for a candidate's batches), only while its target is
    /// still `expected` (what the caller read):
    /// [`ReleaseChannelError::Changed`] when another write set it since.
    /// `version` may be of any major: the channel's major moves with it.
    /// [`ReleaseChannelError::BuildMetadata`] as for [`Self::set_candidate`],
    /// and callers check the catalog the same way.
    fn set_target(
        &self,
        name: &ChannelName,
        expected: Option<&Version>,
        version: &Version,
        now: DateTime<Utc>,
    ) -> impl Future<Output = ChannelResult<ReleaseChannel, Self::Err>> + Send;

    /// Make the candidate `candidate` of the channel `read` names its
    /// target and clear the candidate, only while the channel is still as
    /// `read` (unpaused, same target and candidate, same last change): false
    /// when it changed or was already promoted. The only way a target is
    /// set. As for [`Self::set_candidate`], callers check that the release
    /// still exists in the catalog first.
    fn promote_candidate(
        &self,
        read: &ReleaseChannel,
        candidate: &Version,
        now: DateTime<Utc>,
    ) -> impl Future<Output = ChannelResult<bool, Self::Err>> + Send;

    /// A rollout pass's pause of the channel `read` names for `reason`, only
    /// while the channel is still as `read` (unpaused, same last change):
    /// a pass that judged a release the operator has since replaced or
    /// paused for never pauses for it. True when this paused it.
    fn halt(
        &self,
        read: &ReleaseChannel,
        reason: &PauseReason,
        now: DateTime<Utc>,
    ) -> impl Future<Output = ChannelResult<bool, Self::Err>> + Send;

    /// Pause `name` for `reason`. True when this newly paused it; a channel
    /// already paused keeps its first reason and time.
    fn pause(
        &self,
        name: &ChannelName,
        reason: &PauseReason,
        now: DateTime<Utc>,
    ) -> impl Future<Output = ChannelResult<bool, Self::Err>> + Send;

    /// Record that the operator paged about `name`'s pause that started at
    /// `paused_at`, as the caller read it. True only the first time for that
    /// pause, so each pause pages once; false when it is not paused, or was
    /// unpaused and paused again since the read (the new pause still pages).
    fn mark_pause_notified(
        &self,
        name: &ChannelName,
        paused_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = ChannelResult<bool, Self::Err>> + Send;

    /// Clear `name`'s pause and its page. True when it was paused.
    fn unpause(
        &self,
        name: &ChannelName,
        now: DateTime<Utc>,
    ) -> impl Future<Output = ChannelResult<bool, Self::Err>> + Send;

    /// Pin `computer` to `channel`, or with `None` return it to the default
    /// channel. Returns the channel it had.
    fn set_computer_channel(
        &self,
        computer: ComputerId,
        channel: Option<&ChannelName>,
    ) -> impl Future<Output = ChannelResult<Option<ChannelName>, Self::Err>> + Send;

    /// The agent computers on channel `name`, not being released, in no
    /// order:
    /// those pinned to it, and with `is_default` those with no channel of
    /// their own. Only a running, awake computer on one of `hosts` (those
    /// this control plane drives) is ready.
    fn channel_computers(
        &self,
        name: &ChannelName,
        is_default: bool,
        hosts: &[HostId],
    ) -> impl Future<Output = ChannelResult<Vec<ChannelComputer>, Self::Err>> + Send;

    /// Whether rolling `version` (bundle `bundle`) out on channel `name`
    /// could have anything to do: a running computer of the channel not
    /// running `bundle` and not skipped
    /// for it (see [`crate::domain::release_rollout::exclusion`]), or an
    /// unsettled update of the rollout, or a computer of the channel held
    /// for operator recovery since `resumed_at`. A running computer counts
    /// only on one of `hosts`, as for [`Self::channel_computers`]. False
    /// lets a pass skip reading the channel's computers.
    fn rollout_pending(
        &self,
        name: &ChannelName,
        is_default: bool,
        version: &Version,
        bundle: &BundleIdentity,
        resumed_at: Option<DateTime<Utc>>,
        hosts: &[HostId],
    ) -> impl Future<Output = ChannelResult<bool, Self::Err>> + Send;

    /// Take channel `name`'s rollout lock for one pass, or `None` while
    /// another holder (a pass on another replica) has it. Every rollout
    /// write of the channel (starting updates, promoting, halting) happens under it, and the update pass
    /// claims none of the channel's updates while it is held, so a pass's
    /// reads stay true until it ends. Dropping the lock releases it.
    fn lock_rollout(
        &self,
        name: &ChannelName,
    ) -> impl Future<Output = ChannelResult<Option<Self::RolloutLock>, Self::Err>> + Send;
}
