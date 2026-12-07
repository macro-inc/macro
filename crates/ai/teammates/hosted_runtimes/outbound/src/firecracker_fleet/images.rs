//! [`HostImages`] through the host agent's image, golden and system disk RPCs,
//! and for [`ConfiguredFleet`], whose Docker backend upgrades nothing.

use firecracker_host_api::{
    ErrorCode, GoldenKey, ImageFileDigest, ImageFileSource, ImageState, ReplaceSystemDisk,
    Sha256Digest, SourceUrl, StageImage,
};
use firecracker_host_rpc::HostControl as _;

use super::{FirecrackerFleet, FirecrackerFleetError, host_resources};
use crate::configured_fleet::ConfiguredFleet;
use hosted_runtimes_core::ids::ComputerId;
use hosted_runtimes_core::image::GuestImage;
use hosted_runtimes_core::image_upgrade::{
    GoldenDeletion, GoldenState, HostGolden, HostImageError, HostImages, ImageFile, ImageFileName,
    ImageSource, ImageVersion, Sha256, StagedImage, SystemDiskState,
};
use hosted_runtimes_core::spec::ComputerResources;

fn wire_name(name: ImageFileName) -> firecracker_host_api::ImageFileName {
    match name {
        ImageFileName::Vmlinux => firecracker_host_api::ImageFileName::Vmlinux,
        ImageFileName::RootfsExt4 => firecracker_host_api::ImageFileName::RootfsExt4,
        ImageFileName::BootArgs => firecracker_host_api::ImageFileName::BootArgs,
    }
}

fn domain_name(name: firecracker_host_api::ImageFileName) -> ImageFileName {
    match name {
        firecracker_host_api::ImageFileName::Vmlinux => ImageFileName::Vmlinux,
        firecracker_host_api::ImageFileName::RootfsExt4 => ImageFileName::RootfsExt4,
        firecracker_host_api::ImageFileName::BootArgs => ImageFileName::BootArgs,
    }
}

fn domain_files(files: Vec<ImageFileDigest>) -> Result<Vec<ImageFile>, FirecrackerFleetError> {
    files
        .into_iter()
        .map(|file| {
            Ok(ImageFile {
                name: domain_name(file.name),
                sha256: Sha256::try_new(file.sha256.as_str())
                    .map_err(|error| FirecrackerFleetError::Image(error.to_string()))?,
                bytes: file.bytes,
            })
        })
        .collect()
}

fn staged(state: ImageState) -> Result<StagedImage, FirecrackerFleetError> {
    Ok(match state {
        ImageState::Ready { files } => StagedImage::Ready(files.map(domain_files).transpose()?),
        ImageState::Staging => StagedImage::Staging,
        ImageState::Failed { reason } => StagedImage::Failed(reason),
        ImageState::Conflict { files } => StagedImage::Conflict(domain_files(files)?),
    })
}

impl HostImageError for FirecrackerFleetError {
    fn is_golden_not_ready(&self) -> bool {
        matches!(self, Self::Client(error) if error.code() == Some(ErrorCode::GoldenNotReady))
    }

    fn is_refused(&self) -> bool {
        // Each of these is answered before the computer is stopped.
        matches!(self, Self::Client(error) if matches!(
            error.code(),
            Some(
                ErrorCode::NotFound
                    | ErrorCode::GenerationMismatch
                    | ErrorCode::InvalidRequest
                    | ErrorCode::ImageMissing
                    | ErrorCode::InvalidState
            )
        ))
    }
}

/// The host's golden key for `image` restored as computers of `shape`, with
/// the shape counted as creation counts it.
fn golden_key(
    image: &GuestImage,
    shape: ComputerResources,
) -> Result<GoldenKey, FirecrackerFleetError> {
    let resources = host_resources(shape)?;
    Ok(GoldenKey {
        image: image.clone(),
        vcpus: resources.vcpus,
        memory_mib: resources.memory_mib,
    })
}

fn golden_state(state: firecracker_host_api::GoldenState) -> GoldenState {
    match state {
        firecracker_host_api::GoldenState::Building => GoldenState::Building,
        firecracker_host_api::GoldenState::Ready { .. } => GoldenState::Ready,
        firecracker_host_api::GoldenState::Failed { message } => GoldenState::Failed(message),
    }
}

fn disk_state(computer: firecracker_host_api::Computer) -> SystemDiskState {
    SystemDiskState {
        image: computer.image,
        previous_image: computer.previous_image,
        running: matches!(
            computer.state,
            firecracker_host_api::PowerState::Running | firecracker_host_api::PowerState::Paused
        ),
    }
}

impl HostImages for FirecrackerFleet {
    type Err = FirecrackerFleetError;

    #[tracing::instrument(name = "firecracker_fleet.stage_image", skip(self, sources), fields(host = %self.config.host_name), err)]
    async fn stage_image(
        &self,
        image: &ImageVersion,
        sources: &[ImageSource],
    ) -> Result<StagedImage, FirecrackerFleetError> {
        let files = sources
            .iter()
            .map(|source| {
                Ok(ImageFileSource {
                    name: wire_name(source.file.name),
                    url: SourceUrl(source.url.expose().to_owned()),
                    sha256: Sha256Digest::try_new(source.file.sha256.as_str())
                        .map_err(|error| FirecrackerFleetError::Image(error.to_string()))?,
                    bytes: source.file.bytes,
                })
            })
            .collect::<Result<Vec<_>, FirecrackerFleetError>>()?;
        let answer = self
            .agent
            .stage_image(StageImage {
                image: image.image().clone(),
                files,
            })
            .await?;
        staged(answer.state)
    }

    async fn staged_image(
        &self,
        image: &ImageVersion,
    ) -> Result<StagedImage, FirecrackerFleetError> {
        match self
            .agent
            .images()
            .await?
            .into_iter()
            .find(|staged| staged.image == *image.image())
        {
            Some(found) => staged(found.state),
            None => Ok(StagedImage::Absent),
        }
    }

    #[tracing::instrument(name = "firecracker_fleet.replace_system_disk", skip(self), fields(host = %self.config.host_name), err)]
    async fn replace_system_disk(
        &self,
        computer_id: ComputerId,
        image: &GuestImage,
    ) -> Result<SystemDiskState, FirecrackerFleetError> {
        let computer = self
            .agent
            .replace_system_disk(
                computer_id,
                ReplaceSystemDisk {
                    image: image.clone(),
                },
            )
            .await?;
        Ok(disk_state(computer))
    }

    async fn system_disk(
        &self,
        computer_id: ComputerId,
    ) -> Result<SystemDiskState, FirecrackerFleetError> {
        Ok(disk_state(self.agent.computer(computer_id).await?))
    }

    async fn golden(
        &self,
        image: &GuestImage,
        shape: ComputerResources,
    ) -> Result<GoldenState, FirecrackerFleetError> {
        let key = golden_key(image, shape)?;
        Ok(self
            .agent
            .goldens()
            .await?
            .into_iter()
            .find(|golden| golden.key == key)
            .map_or(GoldenState::Absent, |golden| golden_state(golden.state)))
    }

    #[tracing::instrument(name = "firecracker_fleet.build_golden", skip(self), fields(host = %self.config.host_name, image = %image, vcpus = shape.vcpus.get(), memory_gib = shape.memory_gib.get()), err)]
    async fn build_golden(
        &self,
        image: &GuestImage,
        shape: ComputerResources,
    ) -> Result<GoldenState, FirecrackerFleetError> {
        let golden = self.agent.build_golden(golden_key(image, shape)?).await?;
        Ok(golden_state(golden.state))
    }

    async fn goldens(&self) -> Result<Vec<HostGolden>, FirecrackerFleetError> {
        Ok(self
            .agent
            .golden_usage()
            .await?
            .into_iter()
            .map(|usage| HostGolden {
                image: usage.key.image,
                vcpus: usage.key.vcpus,
                memory_mib: usage.key.memory_mib,
                state: golden_state(usage.state),
                clones: usage.clones,
                computers: usage.computers,
            })
            .collect())
    }

    #[tracing::instrument(name = "firecracker_fleet.delete_golden", skip_all, fields(host = %self.config.host_name, image = %golden.image, vcpus = golden.vcpus, memory_mib = golden.memory_mib), err)]
    async fn delete_golden(
        &self,
        golden: &HostGolden,
    ) -> Result<GoldenDeletion, FirecrackerFleetError> {
        let key = GoldenKey {
            image: golden.image.clone(),
            vcpus: golden.vcpus,
            memory_mib: golden.memory_mib,
        };
        match self.agent.delete_golden(key).await {
            Ok(()) => Ok(GoldenDeletion::Deleted),
            Err(error) if error.code() == Some(ErrorCode::GoldenInUse) => Ok(GoldenDeletion::InUse),
            Err(error) => Err(error.into()),
        }
    }
}

/// Why a [`ConfiguredFleet`] could not upgrade.
#[derive(Debug, thiserror::Error)]
pub enum ConfiguredImageError {
    /// The Firecracker host failed.
    #[error(transparent)]
    Firecracker(#[from] FirecrackerFleetError),
    /// The local Docker fleet has no system disks to replace.
    #[error("the local Docker fleet does not upgrade images")]
    Unsupported,
}

impl HostImageError for ConfiguredImageError {
    fn is_golden_not_ready(&self) -> bool {
        match self {
            Self::Firecracker(error) => error.is_golden_not_ready(),
            Self::Unsupported => false,
        }
    }

    fn is_refused(&self) -> bool {
        match self {
            Self::Firecracker(error) => error.is_refused(),
            Self::Unsupported => true,
        }
    }
}

impl HostImages for ConfiguredFleet {
    type Err = ConfiguredImageError;

    async fn stage_image(
        &self,
        image: &ImageVersion,
        sources: &[ImageSource],
    ) -> Result<StagedImage, ConfiguredImageError> {
        match self {
            Self::Firecracker(fleet) => Ok(fleet.stage_image(image, sources).await?),
            Self::Docker(_) => Err(ConfiguredImageError::Unsupported),
        }
    }

    async fn staged_image(
        &self,
        image: &ImageVersion,
    ) -> Result<StagedImage, ConfiguredImageError> {
        match self {
            Self::Firecracker(fleet) => Ok(fleet.staged_image(image).await?),
            Self::Docker(_) => Err(ConfiguredImageError::Unsupported),
        }
    }

    async fn replace_system_disk(
        &self,
        computer_id: ComputerId,
        image: &GuestImage,
    ) -> Result<SystemDiskState, ConfiguredImageError> {
        match self {
            Self::Firecracker(fleet) => Ok(fleet.replace_system_disk(computer_id, image).await?),
            Self::Docker(_) => Err(ConfiguredImageError::Unsupported),
        }
    }

    async fn system_disk(
        &self,
        computer_id: ComputerId,
    ) -> Result<SystemDiskState, ConfiguredImageError> {
        match self {
            Self::Firecracker(fleet) => Ok(fleet.system_disk(computer_id).await?),
            Self::Docker(_) => Err(ConfiguredImageError::Unsupported),
        }
    }

    /// Docker containers start from their image directly: no golden, so
    /// always ready.
    async fn golden(
        &self,
        image: &GuestImage,
        shape: ComputerResources,
    ) -> Result<GoldenState, ConfiguredImageError> {
        match self {
            Self::Firecracker(fleet) => Ok(fleet.golden(image, shape).await?),
            Self::Docker(_) => Ok(GoldenState::Ready),
        }
    }

    async fn build_golden(
        &self,
        image: &GuestImage,
        shape: ComputerResources,
    ) -> Result<GoldenState, ConfiguredImageError> {
        match self {
            Self::Firecracker(fleet) => Ok(fleet.build_golden(image, shape).await?),
            Self::Docker(_) => Ok(GoldenState::Ready),
        }
    }

    /// Docker keeps no goldens.
    async fn goldens(&self) -> Result<Vec<HostGolden>, ConfiguredImageError> {
        match self {
            Self::Firecracker(fleet) => Ok(fleet.goldens().await?),
            Self::Docker(_) => Ok(Vec::new()),
        }
    }

    async fn delete_golden(
        &self,
        golden: &HostGolden,
    ) -> Result<GoldenDeletion, ConfiguredImageError> {
        match self {
            Self::Firecracker(fleet) => Ok(fleet.delete_golden(golden).await?),
            Self::Docker(_) => Err(ConfiguredImageError::Unsupported),
        }
    }
}
