//! Port for teammate runtime release channels and each computer's channel.

use std::future::Future;

use chrono::{DateTime, Utc};
use semver::Version;

use crate::domain::ids::ComputerId;
use crate::domain::release_channel::{
    ChannelName, ChannelSettings, NewReleaseChannel, PauseReason, ReleaseChannel,
    ReleaseChannelError,
};
use crate::domain::release_rollout::ChannelComputer;

/// The result of a [`ReleaseChannels`] call.
pub type ChannelResult<T, Err> = Result<T, ReleaseChannelError<Err>>;

/// Storage of release channels and of which channel and runtime release
/// each computer has.
pub trait ReleaseChannels: Send + Sync {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;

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

    /// Replace `name`'s settings; [`ReleaseChannelError::DefaultTaken`] when
    /// it would be a second default.
    fn update_settings(
        &self,
        name: &ChannelName,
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

    /// Make `name`'s candidate its target and clear the candidate, only while
    /// the candidate is still `candidate`: false when it changed or was
    /// already promoted. The only way a target is set. As for
    /// [`Self::set_candidate`], callers check that the release still exists
    /// in the catalog first.
    fn promote_candidate(
        &self,
        name: &ChannelName,
        candidate: &Version,
        now: DateTime<Utc>,
    ) -> impl Future<Output = ChannelResult<bool, Self::Err>> + Send;

    /// Make image release `version` `name`'s image candidate, replacing any
    /// other; [`ReleaseChannelError::ImageVersion`] unless it is a plain
    /// major.minor.patch. As for [`Self::set_candidate`], callers check the
    /// image catalog first.
    fn set_image_candidate(
        &self,
        name: &ChannelName,
        version: &Version,
        now: DateTime<Utc>,
    ) -> impl Future<Output = ChannelResult<ReleaseChannel, Self::Err>> + Send;

    /// Make `name`'s image candidate its image target and clear it, only
    /// while it is still `candidate`: false when it changed or was already
    /// promoted. Callers promote only once every admitting host holds it.
    fn promote_image_candidate(
        &self,
        name: &ChannelName,
        candidate: &Version,
        now: DateTime<Utc>,
    ) -> impl Future<Output = ChannelResult<bool, Self::Err>> + Send;

    /// Make image release `version` `name`'s image target directly, by hand,
    /// leaving its image candidate, and record `actor` and `now` as who set
    /// it and when; returns the target it replaced.
    /// [`ReleaseChannelError::ImageVersion`] unless it is a plain
    /// major.minor.patch. Callers check the image catalog first
    /// ([`crate::domain::operator::channel_images::set_image_target`]).
    fn set_image_target(
        &self,
        name: &ChannelName,
        version: &Version,
        actor: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = ChannelResult<Option<Version>, Self::Err>> + Send;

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
    /// their own.
    fn channel_computers(
        &self,
        name: &ChannelName,
        is_default: bool,
    ) -> impl Future<Output = ChannelResult<Vec<ChannelComputer>, Self::Err>> + Send;

    /// Whether rolling `version` out on channel `name` could have anything
    /// to do: a running computer of the channel not on it and not skipped
    /// for it (see [`crate::domain::release_rollout::exclusion`]), or an
    /// unsettled update of the rollout, or a computer of the channel held
    /// for operator recovery since `resumed_at`. False
    /// lets a pass skip reading the channel's computers.
    fn rollout_pending(
        &self,
        name: &ChannelName,
        is_default: bool,
        version: &Version,
        resumed_at: Option<DateTime<Utc>>,
    ) -> impl Future<Output = ChannelResult<bool, Self::Err>> + Send;

    /// Record the runtime release last applied to `computer`;
    /// [`ReleaseChannelError::BuildMetadata`] for a version no release has.
    fn record_runtime_version(
        &self,
        computer: ComputerId,
        version: &Version,
    ) -> impl Future<Output = ChannelResult<(), Self::Err>> + Send;
}
