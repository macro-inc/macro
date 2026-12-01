//! The channel image pass: hosts hold the guest images release channels
//! want, and nothing else is staged for them.
//!
//! Each tick, every unpaused channel that follows the newest release takes
//! the newest image release baking its runtime major as its image
//! candidate. Every image a channel targets or has as candidate is then
//! staged on each admitting Firecracker host this control plane drives, and
//! a candidate every such host holds becomes its channel's image target. An
//! image nobody wants is never staged, so a host builds goldens only for
//! what a channel will run. Every replica runs the pass: staging the same
//! image twice is a no-op on the host, and promotion is conditional on the
//! candidate read.

use std::collections::{BTreeMap, BTreeSet};

use semver::Version;
use tracing::field::Empty;

use super::{ComputerOperator, internal};
use crate::domain::ids::HostId;
use crate::domain::image_release::ImageRelease;
use crate::domain::image_upgrade::{HostImages, StagedImage};
use crate::domain::ports::{
    ComputerRepo, Fleets, Harnesses, ImageReleaseCatalog, ReleaseChannels, SetupNotices,
};
use crate::domain::release_channel::ReleaseChannel;
use crate::domain::service::{Clock, ComputerError};

/// How long a host may take to fetch an image's files after it is asked.
pub const IMAGE_SOURCE_LIFETIME: std::time::Duration = std::time::Duration::from_secs(2 * 60 * 60);

/// What a channel image pass did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ChannelImagesPass {
    /// Images some channel targets or has as candidate.
    pub wanted: usize,
    /// Admitting hosts asked to hold them.
    pub hosts: usize,
    /// Stagings started this pass.
    pub staged: usize,
    /// Image candidates that became their channel's target.
    pub promoted: usize,
}

impl<Repo, Machines, Registry, Time, SetupNotifier>
    ComputerOperator<Repo, Machines, Registry, Time, SetupNotifier>
where
    Repo: ComputerRepo
        + crate::domain::agent::ComputerAgents
        + crate::domain::ports::OvercommitRepo
        + crate::domain::moves::ComputerMoves,
    Machines: Fleets,
    Machines::Fleet: HostImages,
    Registry: Harnesses,
    Time: Clock,
    SetupNotifier: SetupNotices,
{
    /// Stage the images release channels want on every admitting host, and
    /// promote the image candidates they all hold.
    #[tracing::instrument(
        name = "computer.channel_images.pass",
        skip_all,
        fields(channels = Empty, wanted = Empty, hosts = Empty, staged = Empty, promoted = Empty),
        err
    )]
    pub async fn stage_channel_images<Channels, Images>(
        &self,
        channels: &Channels,
        images: &Images,
    ) -> Result<ChannelImagesPass, ComputerError>
    where
        Channels: ReleaseChannels,
        Images: ImageReleaseCatalog,
    {
        let span = tracing::Span::current();
        let mut listed = channels.list().await.map_err(internal)?;
        span.record("channels", listed.len());
        for channel in &mut listed {
            if let Err(error) = self.follow_newest_image(channels, images, channel).await {
                tracing::warn!(channel = %channel.name, error = ?error, "could not follow the newest image");
            }
        }

        let mut wanted: BTreeMap<Version, ImageRelease> = BTreeMap::new();
        for version in listed
            .iter()
            .flat_map(|channel| [&channel.image_target, &channel.image_candidate])
            .flatten()
            .collect::<BTreeSet<_>>()
        {
            match images.get_image(version).await.map_err(internal)? {
                Some(release) => {
                    wanted.insert(version.clone(), release);
                }
                None => {
                    tracing::warn!(%version, "a channel's image is not in the image catalog");
                }
            }
        }
        let hosts = self.admitting_image_hosts().await?;
        let mut pass = ChannelImagesPass {
            wanted: wanted.len(),
            hosts: hosts.len(),
            ..ChannelImagesPass::default()
        };

        // Which wanted images every host holds.
        let mut everywhere: BTreeSet<Version> = wanted.keys().cloned().collect();
        for host in hosts {
            let fleet = self.fleet_for(host).await?;
            for (version, release) in &wanted {
                let image = release.image();
                let held = match fleet.staged_image(&image).await {
                    Ok(StagedImage::Ready(Some(files))) if release.files().held_by(&files) => true,
                    Ok(StagedImage::Ready(Some(_)) | StagedImage::Conflict(_)) => {
                        tracing::error!(host_id = %host, %image, "host holds the image with other files; image versions are immutable");
                        false
                    }
                    Ok(StagedImage::Staging) => false,
                    Ok(StagedImage::Absent | StagedImage::Ready(None) | StagedImage::Failed(_)) => {
                        // A failed staging is asked again: the host restarts it.
                        let sources = images
                            .image_sources(release, IMAGE_SOURCE_LIFETIME)
                            .await
                            .map_err(internal)?;
                        match fleet.stage_image(&image, &sources).await {
                            Ok(_) => {
                                pass.staged += 1;
                                tracing::info!(host_id = %host, %image, "staging a channel image");
                            }
                            Err(error) => {
                                tracing::warn!(host_id = %host, %image, error = ?error, "could not stage a channel image");
                            }
                        }
                        false
                    }
                    Err(error) => {
                        tracing::warn!(host_id = %host, %image, error = ?error, "could not read a host's image");
                        false
                    }
                };
                if !held {
                    everywhere.remove(version);
                }
            }
        }

        let now = self.clock.now();
        for channel in listed.iter().filter(|channel| channel.pause.is_none()) {
            let Some(candidate) = &channel.image_candidate else {
                continue;
            };
            if !everywhere.contains(candidate) {
                continue;
            }
            if channels
                .promote_image_candidate(&channel.name, candidate, now)
                .await
                .map_err(internal)?
            {
                pass.promoted += 1;
                tracing::info!(channel = %channel.name, image = %candidate, "a channel image is staged on every host and is now its target");
            }
        }
        span.record("wanted", pass.wanted);
        span.record("hosts", pass.hosts);
        span.record("staged", pass.staged);
        span.record("promoted", pass.promoted);
        Ok(pass)
    }

    /// A following channel's newest image of its runtime major becomes its
    /// candidate, unless it is already its target or candidate or older
    /// than either.
    async fn follow_newest_image<Channels, Images>(
        &self,
        channels: &Channels,
        images: &Images,
        channel: &mut ReleaseChannel,
    ) -> Result<(), ComputerError>
    where
        Channels: ReleaseChannels,
        Images: ImageReleaseCatalog,
    {
        if !channel.settings.follow_newest || channel.pause.is_some() {
            return Ok(());
        }
        let Some(newest) = images
            .newest_image_for_runtime_major(u64::from(channel.major.get()))
            .await
            .map_err(internal)?
        else {
            return Ok(());
        };
        let newest = newest.version();
        let behind = |known: &Option<Version>| known.as_ref().is_some_and(|known| known >= newest);
        if behind(&channel.image_target) || behind(&channel.image_candidate) {
            return Ok(());
        }
        *channel = channels
            .set_image_candidate(&channel.name, newest, self.clock.now())
            .await
            .map_err(internal)?;
        tracing::info!(channel = %channel.name, image = %newest, "a channel follows the newest image");
        Ok(())
    }

    /// The admitting hosts this control plane drives that stage images:
    /// those with a host agent (a Firecracker host; a local Docker host
    /// holds no image files).
    async fn admitting_image_hosts(&self) -> Result<Vec<HostId>, ComputerError> {
        let admitting: std::collections::HashSet<HostId> = self
            .repo
            .allocation()
            .await
            .map_err(internal)?
            .into_iter()
            .map(|allocation| allocation.host.id)
            .collect();
        let with_agent: std::collections::HashSet<HostId> = self
            .repo
            .hosts()
            .await
            .map_err(internal)?
            .into_iter()
            .filter(|record| record.connection.is_some())
            .map(|record| record.id)
            .collect();
        Ok(self
            .driven_hosts()
            .await?
            .into_iter()
            .filter(|host| admitting.contains(host) && with_agent.contains(host))
            .collect())
    }
}
