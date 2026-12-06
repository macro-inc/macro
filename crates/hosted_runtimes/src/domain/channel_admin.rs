//! An operator's release channel commands (`teammates_admin channels`,
//! through agent_harness_service's internal routes): reading channels,
//! creating and editing them, choosing what they roll, pausing them and
//! pinning computers. The rollout pass ([`crate::domain::operator`]) does the
//! rest.
//!
//! A version an operator names is checked against the release catalog
//! here ([`check_promotable`]); storage checks only its major.

use semver::Version;

use crate::domain::ids::ComputerId;
use crate::domain::ports::{ReleaseChannels, RuntimeReleaseCatalog};
use crate::domain::release_channel::{
    ChannelName, ChannelSettings, NewReleaseChannel, PauseReason, PromoteRefusal, ReleaseChannel,
    ReleaseChannelError, check_promotable,
};
use crate::domain::service::Clock;

/// Why an operator's channel command failed.
#[derive(Debug, thiserror::Error)]
pub enum ChannelAdminError<Err: std::error::Error + Send + Sync + 'static> {
    /// Storage refused or failed the write.
    #[error(transparent)]
    Channel(#[from] ReleaseChannelError<Err>),
    /// The version is not a release of the channel's major.
    #[error(transparent)]
    Refused(#[from] PromoteRefusal),
}

/// The result of an operator's channel command.
pub type AdminResult<T, Err> = Result<T, ChannelAdminError<Err>>;

/// An operator's release channel commands over storage and the catalog.
pub struct ChannelAdmin<Channels, Catalog, Time> {
    channels: Channels,
    catalog: Catalog,
    clock: Time,
}

impl<Channels, Catalog, Time> ChannelAdmin<Channels, Catalog, Time>
where
    Channels: ReleaseChannels,
    Catalog: RuntimeReleaseCatalog,
    Time: Clock,
{
    /// The commands over these ports.
    pub fn new(channels: Channels, catalog: Catalog, clock: Time) -> Self {
        Self {
            channels,
            catalog,
            clock,
        }
    }

    /// Every channel, by name.
    pub async fn list(&self) -> AdminResult<Vec<ReleaseChannel>, Channels::Err> {
        Ok(self.channels.list().await?)
    }

    /// The channel named `name`.
    pub async fn get(&self, name: &ChannelName) -> AdminResult<ReleaseChannel, Channels::Err> {
        Ok(self
            .channels
            .get(name)
            .await?
            .ok_or_else(|| ReleaseChannelError::NotFound(name.clone()))?)
    }

    /// Create a channel with no target or candidate.
    pub async fn create(
        &self,
        channel: NewReleaseChannel,
    ) -> AdminResult<ReleaseChannel, Channels::Err> {
        Ok(self.channels.create(channel, self.clock.now()).await?)
    }

    /// Replace `name`'s settings, only while they are still `read` (what
    /// the operator was shown): a concurrent edit is refused, not undone.
    pub async fn edit(
        &self,
        name: &ChannelName,
        read: &ChannelSettings,
        settings: &ChannelSettings,
    ) -> AdminResult<ReleaseChannel, Channels::Err> {
        Ok(self
            .channels
            .update_settings(name, read, settings, self.clock.now())
            .await?)
    }

    /// Roll `version`, a release of the channel's major in the catalog, in
    /// batches: it becomes the candidate, and the target once every
    /// computer runs it.
    pub async fn set_candidate(
        &self,
        name: &ChannelName,
        version: &Version,
    ) -> AdminResult<ReleaseChannel, Channels::Err> {
        let channel = self.get(name).await?;
        check_promotable(&self.catalog, &channel, version).await?;
        Ok(self
            .channels
            .set_candidate(name, version, self.clock.now())
            .await?)
    }

    /// Make `version`, a release of the channel's major in the catalog, the
    /// target at once and drop the candidate.
    pub async fn set_target(
        &self,
        name: &ChannelName,
        version: &Version,
    ) -> AdminResult<ReleaseChannel, Channels::Err> {
        let channel = self.get(name).await?;
        check_promotable(&self.catalog, &channel, version).await?;
        Ok(self
            .channels
            .set_target(name, channel.target.as_ref(), version, self.clock.now())
            .await?)
    }

    /// Make the candidate the target now, without waiting for its rollout,
    /// only while it is still `candidate` and the channel is unpaused. False
    /// when it changed, was promoted already, or the channel is paused.
    pub async fn promote(
        &self,
        name: &ChannelName,
        candidate: &Version,
    ) -> AdminResult<bool, Channels::Err> {
        let channel = self.get(name).await?;
        Ok(self
            .channels
            .promote_candidate(&channel, candidate, self.clock.now())
            .await?)
    }

    /// Pause `name` for `reason`. True when this paused it; a paused
    /// channel keeps its first reason.
    pub async fn pause(
        &self,
        name: &ChannelName,
        reason: &PauseReason,
    ) -> AdminResult<bool, Channels::Err> {
        Ok(self.channels.pause(name, reason, self.clock.now()).await?)
    }

    /// Resume a paused channel. True when it was paused.
    pub async fn resume(&self, name: &ChannelName) -> AdminResult<bool, Channels::Err> {
        Ok(self.channels.unpause(name, self.clock.now()).await?)
    }

    /// Pin `computer` to `channel`, or with `None` return it to the default.
    /// Returns the channel it had.
    pub async fn pin(
        &self,
        computer: ComputerId,
        channel: Option<&ChannelName>,
    ) -> AdminResult<Option<ChannelName>, Channels::Err> {
        Ok(self
            .channels
            .set_computer_channel(computer, channel)
            .await?)
    }
}

#[cfg(test)]
mod test;
