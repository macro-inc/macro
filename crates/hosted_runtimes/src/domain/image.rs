//! The image a computer's root disk is built from, and how its disk quota
//! splits between that root disk and the data disk that survives updates.

use crate::domain::enrollment::ComputerRole;
use crate::domain::spec::{ComputerResources, DiskGib};

/// The root disk's share of a computer's disk quota, in GiB: the NixOS
/// system, Docker images and anything else that an image update replaces.
pub const ROOT_DISK_GIB: u32 = 32;

pub use computer_types::{GuestImage, InvalidGuestImage};

/// The images a fleet creates guests from: the regular guest, and the same
/// guest built in agent mode for computers that run an agent teammate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestImages<Image> {
    /// For computers without an agent, e.g. `macro-box/2026-11-10`.
    pub regular: Image,
    /// For agent teammate computers, e.g. `macro-box-agent/2026-11-10`.
    pub agent: Image,
}

impl<Image> GuestImages<Image> {
    /// Convert both images, failing on the first that does not convert.
    pub fn try_map<Other, Error>(
        self,
        mut convert: impl FnMut(Image) -> Result<Other, Error>,
    ) -> Result<GuestImages<Other>, Error> {
        Ok(GuestImages {
            regular: convert(self.regular)?,
            agent: convert(self.agent)?,
        })
    }
}

/// Why no image could be named for a new computer.
#[derive(Debug, thiserror::Error)]
pub enum NewImageError {
    /// The family has no desired image yet.
    #[error(
        "no desired {0} image: publish one and set it with `teammates_admin images set-desired`"
    )]
    NotSet(crate::domain::image_admin::ImageFamily),
    /// The desired images could not be read.
    #[error("the desired images could not be read")]
    Unavailable(#[source] Box<dyn std::error::Error + Send + Sync + 'static>),
}

/// A boxed [`NewComputerImages`] answer.
pub type NewImagesFuture<'a, T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<T, NewImageError>> + Send + 'a>>;

/// The images new computers are created from, by role. Object-safe (boxed
/// futures) so the operator holds it as `Arc<dyn _>`.
pub trait NewComputerImages: Send + Sync + 'static {
    /// The image a new computer of `role` boots.
    fn image_for(&self, role: ComputerRole) -> NewImagesFuture<'_, GuestImage>;

    /// Every image a new computer may boot now, for the goldens pass.
    fn every(&self) -> NewImagesFuture<'_, Vec<GuestImage>>;
}

/// Fixed images, as the local Docker fleet is configured: its images are
/// local tags, never published releases.
impl NewComputerImages for GuestImages<GuestImage> {
    fn image_for(&self, role: ComputerRole) -> NewImagesFuture<'_, GuestImage> {
        let image = match role {
            ComputerRole::Agent => self.agent.clone(),
            ComputerRole::Person => self.regular.clone(),
        };
        Box::pin(async move { Ok(image) })
    }

    fn every(&self) -> NewImagesFuture<'_, Vec<GuestImage>> {
        let images = vec![self.regular.clone(), self.agent.clone()];
        Box::pin(async move { Ok(images) })
    }
}

/// The `/home` sizes hosts prepare, in GiB, smallest first: what a new
/// computer gets, and the data disk of every computer that still holds
/// capacity (`held_disk_gib`), so a computer bought at a larger size before
/// there was one computer can still be created again on any host.
pub fn sold_home_disk_gib(held_disk_gib: impl IntoIterator<Item = DiskGib>) -> Vec<u32> {
    let mut sizes: Vec<u32> = held_disk_gib
        .into_iter()
        .filter_map(|disk_gib| {
            data_disk_gib(ComputerResources {
                disk_gib,
                ..crate::domain::spec::COMPUTER_SPEC.resources()
            })
        })
        .chain([crate::domain::spec::COMPUTER_SPEC.home_disk_gib.get()])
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
