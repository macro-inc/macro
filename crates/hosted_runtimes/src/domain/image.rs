//! The image a computer's root disk is built from, and how its disk quota
//! splits between that root disk and the data disk that survives updates.

use crate::domain::enrollment::Enrollment;
use crate::domain::size::ComputerResources;

/// The root disk's share of a computer's disk quota, in GiB: the NixOS
/// system, Docker images and anything else that an image update replaces.
pub const ROOT_DISK_GIB: u32 = 32;

pub use computer_types::{GuestImage, InvalidGuestImage};

use crate::domain::image_upgrade::ImageVersion;
use crate::domain::release_channel::ChannelName;

/// The released image a new guest is created from: the image target of the
/// computer's release channel (the channel it is pinned to, else the
/// default channel). Never anything else: a channel without a target
/// refuses the creation rather than falling back to another image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelImage {
    /// The channel's image target, `macro-box/<version>`.
    Target(GuestImage),
    /// The computer is pinned to no channel and no channel is the default.
    NoChannel,
    /// The computer's channel has no image target yet.
    NoTarget(ChannelName),
}

impl ChannelImage {
    /// The image target of a channel whose target is `version`, if any.
    pub fn of(channel: ChannelName, version: Option<&semver::Version>) -> Self {
        match version {
            Some(version) => Self::Target(ImageVersion::release(version).image().clone()),
            None => Self::NoTarget(channel),
        }
    }
}

impl std::fmt::Display for ChannelImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Target(image) => write!(f, "{image}"),
            Self::NoChannel => f.write_str(
                "no release channel is the default; create one with an image target \
                 (release-channel CLI)",
            ),
            Self::NoTarget(channel) => write!(
                f,
                "release channel {channel} has no image target; promote an image on it \
                 (release-channel CLI promote-image)"
            ),
        }
    }
}

/// A pair of local builds a fleet creates guests from: the regular guest, and
/// the same guest built in agent mode for computers that run an agent
/// teammate (the Docker fleet's `macro-box:latest` and
/// `macro-box-agent:latest`). Released images are one per release, for
/// every role ([`ChannelImage`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestImages<Image> {
    /// For computers without an agent.
    pub regular: Image,
    /// For agent teammate computers.
    pub agent: Image,
}

impl<Image> GuestImages<Image> {
    /// The image a new guest is created from: the agent image for an agent
    /// computer. A guest recreated after a loss enrolls with the same role,
    /// so an agent computer stays on the agent image.
    pub fn for_enrollment(&self, enrollment: &Enrollment) -> &Image {
        match enrollment.role {
            crate::domain::enrollment::ComputerRole::Agent => &self.agent,
            crate::domain::enrollment::ComputerRole::Person => &self.regular,
        }
    }
}

/// The `/home` sizes the current catalog sells, in GiB, smallest first.
pub fn sold_home_disk_gib() -> Vec<u32> {
    let mut sizes: Vec<u32> = crate::domain::size::SIZE_SPECS
        .iter()
        .map(|spec| spec.home_disk_gib.get())
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    sizes
}

/// The data disk's share of the disk quota: everything but [`ROOT_DISK_GIB`].
/// `None` when the quota leaves no data disk.
pub fn data_disk_gib(resources: ComputerResources) -> Option<u32> {
    resources
        .disk_gib
        .get()
        .checked_sub(ROOT_DISK_GIB)
        .filter(|gib| *gib > 0)
}

#[cfg(test)]
mod test;
