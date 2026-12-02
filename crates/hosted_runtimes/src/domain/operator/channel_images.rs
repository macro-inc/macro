//! The channel image pass: hosts hold the guest images release channels
//! want, and nothing else is staged for them.
//!
//! Each tick, every unpaused channel that follows the newest release takes
//! the newest image release baking its runtime major as its image
//! candidate. Every image a channel targets or has as candidate is then
//! staged on each admitting Firecracker host this control plane drives, and
//! a candidate every such host holds becomes its channel's image target;
//! with no such host nothing shows it is held, so it stays the candidate.
//! An image nobody wants is never staged, so a host builds goldens only for
//! what a channel will run.
//!
//! A host added later (`hosts_awaiting_images`) takes no purchase until it
//! holds every one of those images: the pass stages them on it, then marks
//! it ([`ComputerRepo::mark_host_images_staged`]). One still waiting
//! [`HOST_IMAGE_DEADLINE`] after it was registered is logged as an error
//! every pass until it opens. Every replica runs the pass: staging the same
//! image twice is a no-op on the host, and promotion is conditional on the
//! candidate read.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use chrono::{DateTime, Utc};

use semver::Version;
use tracing::field::Empty;

use super::{ComputerOperator, internal};
use crate::domain::ids::HostId;
use crate::domain::image::ChannelImage;
use crate::domain::image_release::ImageRelease;

use crate::domain::image_release::ImageCatalogError;
use crate::domain::image_upgrade::{HostImages, StagedImage};
use crate::domain::models::HostRecord;
use crate::domain::ports::{
    ChannelResult, ComputerRepo, FleetHandle, Fleets, Harnesses, ImageReleaseCatalog,
    ReleaseChannels, SetupNotices,
};
use crate::domain::release_channel::{
    ChannelName, ReleaseChannel, ReleaseChannelError, RuntimeMajor,
};
use crate::domain::service::{Clock, ComputerError};

/// The image new computers pinned to no channel are created from: the
/// default channel's image target. Without one, those creations are refused
/// for good ([`ChannelImage`]); nothing else stands in.
pub async fn default_channel_image<Channels: ReleaseChannels>(
    channels: &Channels,
) -> ChannelResult<ChannelImage, Channels::Err> {
    Ok(match channels.default_channel().await? {
        None => ChannelImage::NoChannel,
        Some(channel) => ChannelImage::of(channel.name, channel.image_target.as_ref()),
    })
}

/// Check at startup whether new computers have an image, logging an error
/// (`computers.default_channel_image_missing = true`) when they do not. The
/// control plane runs either way: only creations without an image are
/// refused. Returns what it found.
pub async fn check_default_channel_image<Channels: ReleaseChannels>(
    channels: &Channels,
) -> ChannelResult<ChannelImage, Channels::Err> {
    let image = default_channel_image(channels).await?;
    match &image {
        ChannelImage::Target(image) => {
            tracing::info!(%image, "new computers are created from the default channel's image");
        }
        missing => log_missing_default_image(missing),
    }
    Ok(image)
}

/// The error the `computers-default-channel-image-missing` monitor keys on,
/// logged at startup and by every channel image pass while it holds.
fn log_missing_default_image(missing: &ChannelImage) {
    tracing::error!(
        computers.default_channel_image_missing = true,
        reason = %missing,
        "new computers have no image to be created from"
    );
}

/// Why an image target could not be set by hand.
#[derive(Debug, thiserror::Error)]
pub enum SetImageError<Err: std::error::Error + Send + Sync + 'static> {
    /// No image release has this version.
    #[error("image {0} is not released: the image catalog has no record of it")]
    NotReleased(Version),
    /// The image bakes a teammate runtime of another major than the
    /// channel's, so its agents could not run it.
    #[error(
        "image {version} bakes teammate runtime {runtime}, and channel {channel} runs major {major}"
    )]
    WrongRuntimeMajor {
        /// The channel.
        channel: ChannelName,
        /// The channel's runtime major.
        major: RuntimeMajor,
        /// The image.
        version: Version,
        /// The runtime it bakes.
        runtime: Version,
    },
    /// The catalog could not be read.
    #[error(transparent)]
    Catalog(#[from] ImageCatalogError),
    /// The channel could not be read or written.
    #[error(transparent)]
    Channel(#[from] ReleaseChannelError<Err>),
}

/// Make released image `version` `name`'s image target at once, for an
/// environment's first image or as a break-glass: unlike a candidate, it
/// waits for no host to stage it (the channel image pass stages it after,
/// and a host that lacks it refuses creations until then). Refused unless
/// the catalog has the release and it bakes the channel's runtime major.
/// `actor` and the time are stored on the channel (its `image_target_set`);
/// one event (`release_channel.image_set = true`) logs the channel, the
/// target replaced and the new one.
pub async fn set_image_target<Channels, Catalog>(
    channels: &Channels,
    catalog: &Catalog,
    name: &ChannelName,
    version: &Version,
    actor: &str,
    now: DateTime<Utc>,
) -> Result<ReleaseChannel, SetImageError<Channels::Err>>
where
    Channels: ReleaseChannels,
    Catalog: ImageReleaseCatalog,
{
    let channel = channels
        .get(name)
        .await?
        .ok_or_else(|| ReleaseChannelError::NotFound(name.clone()))?;
    let release = catalog
        .get_image(version)
        .await?
        .ok_or_else(|| SetImageError::NotReleased(version.clone()))?;
    let runtime = release.runtime_version();
    if runtime.major != u64::from(channel.major.get()) {
        return Err(SetImageError::WrongRuntimeMajor {
            channel: channel.name,
            major: channel.major,
            version: version.clone(),
            runtime: runtime.clone(),
        });
    }
    let previous = channels.set_image_target(name, version, actor, now).await?;
    tracing::warn!(
        release_channel.image_set = true,
        channel = %name,
        from = %previous
            .as_ref()
            .map_or_else(|| "none".to_owned(), ToString::to_string),
        to = %version,
        at = %now,
        "release channel image target set by hand"
    );
    Ok(channels
        .get(name)
        .await?
        .ok_or_else(|| ReleaseChannelError::NotFound(name.clone()))?)
}

/// How long a host may take to fetch an image's files after it is asked.
pub const IMAGE_SOURCE_LIFETIME: std::time::Duration = std::time::Duration::from_secs(2 * 60 * 60);

/// How long a host added later may wait for the channel images before each
/// pass logs it as an error: staging every image fits well inside it.
pub const HOST_IMAGE_DEADLINE: chrono::Duration = chrono::Duration::hours(2);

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
    /// Hosts added later still waiting for the images.
    pub awaiting: usize,
    /// Of those, the ones this pass opened to purchases.
    pub opened: usize,
    /// This control plane drives Firecracker hosts and the default channel
    /// has no image target, so new computers not pinned to a channel with
    /// one are refused.
    pub default_image_missing: bool,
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
        fields(
            channels = Empty,
            wanted = Empty,
            hosts = Empty,
            awaiting = Empty,
            opened = Empty,
            staged = Empty,
            promoted = Empty,
            held_back = Empty,
            default_image_missing = Empty,
        ),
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
        // A channel image the catalog lacks, or that could not be read,
        // can't be staged, so no host that stages images is known to hold
        // everything: none of them opens until it is resolved.
        let mut unknown = 0usize;
        for version in listed
            .iter()
            .flat_map(|channel| [&channel.image_target, &channel.image_candidate])
            .flatten()
            .collect::<BTreeSet<_>>()
        {
            match images.get_image(version).await {
                Ok(Some(release)) => {
                    wanted.insert(version.clone(), release);
                }
                Ok(None) => {
                    unknown += 1;
                    tracing::error!(%version, "a channel's image is not in the image catalog");
                }
                Err(error) => {
                    unknown += 1;
                    tracing::warn!(%version, error = ?error, "could not read a channel's image release");
                }
            }
        }
        let hosts = self.image_hosts().await?;
        // Every pass, so the alert stays raised while new computers have no
        // image and clears once one is set. Only a control plane driving
        // Firecracker hosts creates from released images.
        let drives_firecracker = !hosts.admitting.is_empty()
            || hosts.awaiting.iter().any(|(host, _)| host.stages_images);
        let default_image = match listed.iter().find(|channel| channel.settings.is_default) {
            None => ChannelImage::NoChannel,
            Some(channel) => ChannelImage::of(channel.name.clone(), channel.image_target.as_ref()),
        };
        let default_image_missing =
            drives_firecracker && !matches!(default_image, ChannelImage::Target(_));
        if default_image_missing {
            log_missing_default_image(&default_image);
        }
        let mut pass = ChannelImagesPass {
            wanted: wanted.len(),
            hosts: hosts.admitting.len(),
            awaiting: hosts.awaiting.len(),
            default_image_missing,
            ..ChannelImagesPass::default()
        };

        // Which wanted images every admitting host holds; a host that could
        // not be asked holds none of them.
        let mut everywhere: BTreeSet<Version> = wanted.keys().cloned().collect();
        for record in &hosts.admitting {
            let held = self
                .hold(record, hosts.home, &wanted, images, &mut pass)
                .await
                .unwrap_or_default();
            everywhere.retain(|version| held.contains(version));
        }

        let now = self.clock.now();
        for (host, registered_at) in &hosts.awaiting {
            let id = host.record.id;
            let missing = if host.stages_images {
                match self
                    .hold(&host.record, hosts.home, &wanted, images, &mut pass)
                    .await
                {
                    Some(held) => wanted.len() - held.len() + unknown,
                    // Not asked: it is not known to hold any.
                    None => wanted.len() + unknown.max(1),
                }
            } else {
                // No image files: nothing to wait for, whatever the catalog
                // says.
                0
            };
            if missing == 0 {
                match self.repo.mark_host_images_staged(id, now).await {
                    Ok(true) => {
                        pass.opened += 1;
                        tracing::info!(host_id = %id, images = wanted.len(), "a host holds every channel image and may take purchases");
                    }
                    Ok(false) => {}
                    Err(error) => {
                        tracing::warn!(host_id = %id, error = ?error, "could not open a host that holds every channel image");
                    }
                }
            } else if now - *registered_at >= HOST_IMAGE_DEADLINE {
                tracing::error!(host_id = %id, missing, waited_minutes = (now - *registered_at).num_minutes(), "a host still lacks channel images and takes no purchase");
            } else {
                tracing::warn!(host_id = %id, missing, "a host waits for channel images before it takes purchases");
            }
        }

        let mut held_back = 0usize;
        for channel in listed.iter().filter(|channel| channel.pause.is_none()) {
            let Some(candidate) = &channel.image_candidate else {
                continue;
            };
            if hosts.admitting.is_empty() {
                held_back += 1;
                tracing::info!(channel = %channel.name, image = %candidate, "no admitting Firecracker host holds the image candidate yet; it stays the candidate");
                continue;
            }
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
        span.record("awaiting", pass.awaiting);
        span.record("opened", pass.opened);
        span.record("staged", pass.staged);
        span.record("promoted", pass.promoted);
        span.record("held_back", held_back);
        span.record("default_image_missing", pass.default_image_missing);
        Ok(pass)
    }

    /// Which of `wanted` the host `record` holds, asking it to stage the
    /// others; `None` when its fleet can't be built.
    async fn hold<Images: ImageReleaseCatalog>(
        &self,
        record: &HostRecord,
        home: Option<HostId>,
        wanted: &BTreeMap<Version, ImageRelease>,
        images: &Images,
        pass: &mut ChannelImagesPass,
    ) -> Option<BTreeSet<Version>> {
        let host = record.id;
        let fleet = match (self.fleet.home(), home == Some(host)) {
            (Some(home), true) => FleetHandle::Home(home),
            _ => match self.fleet.fleet(record) {
                Ok(fleet) => fleet,
                Err(error) => {
                    tracing::warn!(host_id = %host, error = ?error, "could not reach a host for its channel images");
                    return None;
                }
            },
        };
        let mut held = BTreeSet::new();
        for (version, release) in wanted {
            let image = release.image();
            match fleet.staged_image(&image).await {
                Ok(StagedImage::Ready(Some(files))) if release.files().held_by(&files) => {
                    held.insert(version.clone());
                }
                Ok(StagedImage::Ready(Some(_)) | StagedImage::Conflict(_)) => {
                    tracing::error!(host_id = %host, %image, "host holds the image with other files; image versions are immutable");
                }
                Ok(StagedImage::Staging) => {}
                Ok(StagedImage::Absent | StagedImage::Ready(None) | StagedImage::Failed(_)) => {
                    // A failed staging is asked again: the host restarts it.
                    let sources = match images.image_sources(release, IMAGE_SOURCE_LIFETIME).await {
                        Ok(sources) => sources,
                        Err(error) => {
                            tracing::warn!(host_id = %host, %image, error = ?error, "could not presign a channel image's files");
                            continue;
                        }
                    };
                    match fleet.stage_image(&image, &sources).await {
                        Ok(_) => {
                            pass.staged += 1;
                            tracing::info!(host_id = %host, %image, "staging a channel image");
                        }
                        Err(error) => {
                            tracing::warn!(host_id = %host, %image, error = ?error, "could not stage a channel image");
                        }
                    }
                }
                Err(error) => {
                    tracing::warn!(host_id = %host, %image, error = ?error, "could not read a host's image");
                }
            }
        }
        Some(held)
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

    /// The hosts this control plane drives that the pass handles, from one
    /// read of the host rows: the admitting ones with a host agent (a
    /// Firecracker host; a local Docker host holds no image files), and
    /// those still awaiting the images. An awaiting row this control plane
    /// does not drive is logged each pass, so a mistyped row is seen.
    async fn image_hosts(&self) -> Result<ImageHosts, ComputerError> {
        let home = self.home_host().await?;
        let records = self.repo.hosts().await.map_err(internal)?;
        let admitting: HashSet<HostId> = self
            .repo
            .allocation()
            .await
            .map_err(internal)?
            .into_iter()
            .map(|allocation| allocation.host.id)
            .collect();
        let awaiting_rows = self.repo.hosts_awaiting_images().await.map_err(internal)?;
        let driven = |record: &HostRecord| Some(record.id) == home || self.fleet.drives(record);
        let mut awaiting = Vec::new();
        for (id, registered_at) in awaiting_rows {
            match records.iter().find(|record| record.id == id) {
                Some(record) if driven(record) => awaiting.push((
                    AwaitingHost {
                        record: record.clone(),
                        stages_images: record.connection.is_some(),
                    },
                    registered_at,
                )),
                Some(_) => {
                    tracing::warn!(host_id = %id, "a host awaiting channel images is not driven by this control plane; it takes no purchase until one stages them");
                }
                None => {
                    tracing::warn!(host_id = %id, "a host awaiting channel images has no host row");
                }
            }
        }
        let admitting = records
            .iter()
            .filter(|record| {
                driven(record) && record.connection.is_some() && admitting.contains(&record.id)
            })
            .cloned()
            .collect();
        Ok(ImageHosts {
            home,
            admitting,
            awaiting,
        })
    }
}

/// The hosts one channel image pass handles.
struct ImageHosts {
    /// This control plane's home host, if any.
    home: Option<HostId>,
    /// Admitting Firecracker hosts it drives.
    admitting: Vec<HostRecord>,
    /// Hosts it drives still awaiting the images, with when each was
    /// registered.
    awaiting: Vec<(AwaitingHost, DateTime<Utc>)>,
}

/// A host awaiting the channel images.
struct AwaitingHost {
    record: HostRecord,
    /// It has a host agent, which stages images.
    stages_images: bool,
}
