//! The one place proto messages and `firecracker_host_api` types meet.
//!
//! API type → proto is infallible (`From`); proto → API type validates
//! (`TryFrom`) and fails with a [`ConversionError`] naming the field. A
//! request that names a computer converts to `(ComputerId, body)`.

use std::collections::BTreeMap;

use firecracker_host_api::exec::{ExecRequest, Frame, MAX_FRAME_BYTES};
use firecracker_host_api::moves::{
    AdoptComputer, ExpectMove, MoveHolding, MoveTicket, Replicate, Replication, ReplicationState,
};
use firecracker_host_api::{
    Action, Computer, ComputerId, ComputerResources, ComputerRole, ControlPlaneId, CreateComputer,
    DiskBackend, EnrollmentDocument, EnrollmentGeneration, GoldenImage, GoldenKey, GoldenState,
    GoldenUsage, GuestImage, HostInfo, HostLimits, ImageFileDigest, ImageFileName, ImageFileSource,
    ImageState, LaunchSource, LaunchTimings, NetworkSlots, PairingId, PowerState,
    ReplaceSystemDisk, SetEnrollment, Sha256Digest, SourceUrl, StageImage, StagedImage, Usage,
};
use macro_rpc::convert::{
    ConversionError, enumeration, invalid, narrow, optional_date_time, required, timestamp,
};

use macro_rpc::{date_time, narrow, required, required_into};

use crate::generated as proto;
use crate::service::{ExecInput, ExecOutput};

#[cfg(test)]
mod test;

pub(crate) fn computer_id(value: &str) -> Result<ComputerId, ConversionError> {
    ComputerId::parse_uuid_str(value).map_err(|error| invalid("computer_id", error))
}

fn pairing_id(value: &str) -> Result<PairingId, ConversionError> {
    PairingId::parse_uuid_str(value).map_err(|error| invalid("pairing_id", error))
}

fn control_plane_id(value: &str) -> Result<ControlPlaneId, ConversionError> {
    ControlPlaneId::try_new(value).map_err(|error| invalid("control_plane_id", error))
}

fn guest_image(value: &str, field: &'static str) -> Result<GuestImage, ConversionError> {
    GuestImage::try_new(value).map_err(|error| invalid(field, error))
}

fn sha256(value: String, field: &'static str) -> Result<Sha256Digest, ConversionError> {
    Sha256Digest::try_new(value).map_err(|error| invalid(field, error))
}

/// The enrollment document as JSON bytes. A `serde_json::Value` always
/// serializes (its map keys are strings).
fn enrollment_json(enrollment: &EnrollmentDocument) -> Vec<u8> {
    serde_json::to_vec(&enrollment.0).unwrap_or_default()
}

fn enrollment(json: &[u8]) -> Result<EnrollmentDocument, ConversionError> {
    serde_json::from_slice(json)
        .map(EnrollmentDocument)
        // The document carries a secret: name the failure, not the text.
        .map_err(|error| invalid("enrollment_json", format!("{:?} JSON", error.classify())))
}

// Enums.

impl From<Action> for proto::Action {
    fn from(action: Action) -> Self {
        match action {
            Action::Start => Self::Start,
            Action::Stop => Self::Stop,
            Action::Restart => Self::Restart,
            Action::Freeze => Self::Freeze,
            Action::Unfreeze => Self::Unfreeze,
            Action::Hibernate => Self::Hibernate,
        }
    }
}

pub(crate) fn action(value: i32) -> Result<Action, ConversionError> {
    enumeration(value, "action", |action| match action {
        proto::Action::Unspecified => None,
        proto::Action::Start => Some(Action::Start),
        proto::Action::Stop => Some(Action::Stop),
        proto::Action::Restart => Some(Action::Restart),
        proto::Action::Freeze => Some(Action::Freeze),
        proto::Action::Unfreeze => Some(Action::Unfreeze),
        proto::Action::Hibernate => Some(Action::Hibernate),
    })
}

impl From<ComputerRole> for proto::ComputerRole {
    fn from(role: ComputerRole) -> Self {
        match role {
            ComputerRole::Person => Self::Person,
            ComputerRole::Agent => Self::Agent,
        }
    }
}

fn computer_role(value: i32) -> Result<ComputerRole, ConversionError> {
    enumeration(value, "role", |role| match role {
        proto::ComputerRole::Unspecified => None,
        proto::ComputerRole::Person => Some(ComputerRole::Person),
        proto::ComputerRole::Agent => Some(ComputerRole::Agent),
    })
}

impl From<PowerState> for proto::PowerState {
    fn from(state: PowerState) -> Self {
        match state {
            PowerState::Running => Self::Running,
            PowerState::Paused => Self::Paused,
            PowerState::Hibernated => Self::Hibernated,
            PowerState::Stopped => Self::Stopped,
        }
    }
}

fn power_state(value: i32) -> Result<PowerState, ConversionError> {
    enumeration(value, "state", |state| match state {
        proto::PowerState::Unspecified => None,
        proto::PowerState::Running => Some(PowerState::Running),
        proto::PowerState::Paused => Some(PowerState::Paused),
        proto::PowerState::Hibernated => Some(PowerState::Hibernated),
        proto::PowerState::Stopped => Some(PowerState::Stopped),
    })
}

impl From<LaunchSource> for proto::LaunchSource {
    fn from(source: LaunchSource) -> Self {
        match source {
            LaunchSource::Golden => Self::Golden,
            LaunchSource::Hibernation => Self::Hibernation,
            LaunchSource::ColdBoot => Self::ColdBoot,
        }
    }
}

fn launch_source(value: i32) -> Result<LaunchSource, ConversionError> {
    enumeration(value, "last_launch.source", |source| match source {
        proto::LaunchSource::Unspecified => None,
        proto::LaunchSource::Golden => Some(LaunchSource::Golden),
        proto::LaunchSource::Hibernation => Some(LaunchSource::Hibernation),
        proto::LaunchSource::ColdBoot => Some(LaunchSource::ColdBoot),
    })
}

impl From<DiskBackend> for proto::DiskBackend {
    fn from(backend: DiskBackend) -> Self {
        match backend {
            DiskBackend::XfsReflink => Self::XfsReflink,
            DiskBackend::ZfsDatasetClone => Self::ZfsDatasetClone,
        }
    }
}

fn disk_backend(value: i32) -> Result<DiskBackend, ConversionError> {
    enumeration(value, "last_launch.disk_backend", |backend| match backend {
        proto::DiskBackend::Unspecified => None,
        proto::DiskBackend::XfsReflink => Some(DiskBackend::XfsReflink),
        proto::DiskBackend::ZfsDatasetClone => Some(DiskBackend::ZfsDatasetClone),
    })
}

impl From<ImageFileName> for proto::ImageFileName {
    fn from(name: ImageFileName) -> Self {
        match name {
            ImageFileName::Vmlinux => Self::Vmlinux,
            ImageFileName::RootfsExt4 => Self::RootfsExt4,
            ImageFileName::BootArgs => Self::BootArgs,
        }
    }
}

fn image_file_name(value: i32) -> Result<ImageFileName, ConversionError> {
    enumeration(value, "files.name", |name| match name {
        proto::ImageFileName::Unspecified => None,
        proto::ImageFileName::Vmlinux => Some(ImageFileName::Vmlinux),
        proto::ImageFileName::RootfsExt4 => Some(ImageFileName::RootfsExt4),
        proto::ImageFileName::BootArgs => Some(ImageFileName::BootArgs),
    })
}

// Computers.

impl From<ComputerResources> for proto::ComputerResources {
    fn from(resources: ComputerResources) -> Self {
        Self {
            vcpus: u32::from(resources.vcpus),
            memory_mib: resources.memory_mib,
            root_disk_gib: resources.root_disk_gib,
            home_disk_gib: resources.home_disk_gib,
        }
    }
}

impl TryFrom<proto::ComputerResources> for ComputerResources {
    type Error = ConversionError;

    fn try_from(resources: proto::ComputerResources) -> Result<Self, Self::Error> {
        Ok(Self {
            vcpus: narrow!(resources.vcpus)?,
            memory_mib: resources.memory_mib,
            root_disk_gib: resources.root_disk_gib,
            home_disk_gib: resources.home_disk_gib,
        })
    }
}

impl From<Usage> for proto::Usage {
    fn from(usage: Usage) -> Self {
        Self {
            resident_memory_bytes: usage.resident_memory_bytes,
            private_memory_bytes: usage.private_memory_bytes,
            swap_bytes: usage.swap_bytes,
            cpu_usage_microseconds: usage.cpu_usage_microseconds,
        }
    }
}

impl From<proto::Usage> for Usage {
    fn from(usage: proto::Usage) -> Self {
        Self {
            resident_memory_bytes: usage.resident_memory_bytes,
            private_memory_bytes: usage.private_memory_bytes,
            swap_bytes: usage.swap_bytes,
            cpu_usage_microseconds: usage.cpu_usage_microseconds,
        }
    }
}

impl From<LaunchTimings> for proto::LaunchTimings {
    fn from(timings: LaunchTimings) -> Self {
        Self {
            source: proto::LaunchSource::from(timings.source).into(),
            disk_backend: proto::DiskBackend::from(timings.disk_backend).into(),
            disks_ms: timings.disks_ms,
            queue_ms: timings.queue_ms,
            jail_ms: timings.jail_ms,
            jailer_ms: timings.jailer_ms,
            snapshot_load_ms: timings.snapshot_load_ms,
            drives_patch_ms: timings.drives_patch_ms,
            mmds_ms: timings.mmds_ms,
            resume_ms: timings.resume_ms,
            guest_agent_ms: timings.guest_agent_ms,
            macro_restore_ms: timings.macro_restore_ms,
            macro_restore_attempts: timings.macro_restore_attempts.map(u32::from),
            total_ms: timings.total_ms,
            lock_wait_ms: timings.lock_wait_ms,
            create_disks_ms: timings.create_disks_ms,
            create_record_ms: timings.create_record_ms,
            other_ms: timings.other_ms,
        }
    }
}

impl TryFrom<proto::LaunchTimings> for LaunchTimings {
    type Error = ConversionError;

    fn try_from(timings: proto::LaunchTimings) -> Result<Self, Self::Error> {
        let macro_restore_attempts = timings
            .macro_restore_attempts
            .map(|attempts| narrow(attempts, "last_launch.macro_restore_attempts"))
            .transpose()?;
        Ok(Self {
            source: launch_source(timings.source)?,
            disk_backend: disk_backend(timings.disk_backend)?,
            disks_ms: timings.disks_ms,
            queue_ms: timings.queue_ms,
            jail_ms: timings.jail_ms,
            jailer_ms: timings.jailer_ms,
            snapshot_load_ms: timings.snapshot_load_ms,
            drives_patch_ms: timings.drives_patch_ms,
            mmds_ms: timings.mmds_ms,
            resume_ms: timings.resume_ms,
            guest_agent_ms: timings.guest_agent_ms,
            macro_restore_ms: timings.macro_restore_ms,
            macro_restore_attempts,
            total_ms: timings.total_ms,
            lock_wait_ms: timings.lock_wait_ms,
            create_disks_ms: timings.create_disks_ms,
            create_record_ms: timings.create_record_ms,
            other_ms: timings.other_ms,
        })
    }
}

impl From<Computer> for proto::Computer {
    fn from(computer: Computer) -> Self {
        Self {
            computer_id: computer.computer_id.to_string(),
            control_plane_id: computer.control_plane_id.as_str().to_owned(),
            generation: computer.generation.get(),
            pairing_id: computer
                .pairing_id
                .map(|pairing| pairing.as_uuid().to_string()),
            image: computer.image.as_str().to_owned(),
            previous_image: computer
                .previous_image
                .map(|image| image.as_str().to_owned()),
            role: proto::ComputerRole::from(computer.role).into(),
            resources: Some(computer.resources.into()),
            state: proto::PowerState::from(computer.state).into(),
            enrollment_present: computer.enrollment_present,
            created_at: Some(timestamp(computer.created_at)),
            usage: computer.usage.map(Into::into),
            restore_pending: computer.restore_pending,
            last_launch: computer.last_launch.map(Into::into),
        }
    }
}

impl TryFrom<proto::Computer> for Computer {
    type Error = ConversionError;

    fn try_from(computer: proto::Computer) -> Result<Self, Self::Error> {
        Ok(Self {
            computer_id: computer_id(&computer.computer_id)?,
            control_plane_id: control_plane_id(&computer.control_plane_id)?,
            generation: EnrollmentGeneration::new(computer.generation),
            pairing_id: computer.pairing_id.as_deref().map(pairing_id).transpose()?,
            image: guest_image(&computer.image, "image")?,
            previous_image: computer
                .previous_image
                .map(|image| guest_image(&image, "previous_image"))
                .transpose()?,
            role: computer_role(computer.role)?,
            resources: required_into!(computer.resources)?,
            state: power_state(computer.state)?,
            enrollment_present: computer.enrollment_present,
            created_at: date_time!(computer.created_at)?,
            usage: computer.usage.map(Into::into),
            restore_pending: computer.restore_pending,
            last_launch: computer.last_launch.map(TryInto::try_into).transpose()?,
        })
    }
}

/// A computer an answer must carry.
pub(crate) fn answered_computer(
    computer: Option<proto::Computer>,
) -> Result<Computer, ConversionError> {
    required(computer, "computer")?.try_into()
}

pub(crate) fn create_computer_request(
    computer_id: ComputerId,
    request: CreateComputer,
) -> proto::CreateComputerRequest {
    proto::CreateComputerRequest {
        computer_id: computer_id.to_string(),
        control_plane_id: request.control_plane_id.as_str().to_owned(),
        generation: request.generation.get(),
        pairing_id: request
            .pairing_id
            .map(|pairing| pairing.as_uuid().to_string()),
        image: request.image.as_str().to_owned(),
        role: proto::ComputerRole::from(request.role).into(),
        resources: Some(request.resources.into()),
        enrollment_json: enrollment_json(&request.enrollment),
        start: request.start,
        return_when_resumed: request.return_when_resumed,
    }
}

impl TryFrom<proto::CreateComputerRequest> for (ComputerId, CreateComputer) {
    type Error = ConversionError;

    fn try_from(request: proto::CreateComputerRequest) -> Result<Self, Self::Error> {
        let create = CreateComputer {
            control_plane_id: control_plane_id(&request.control_plane_id)?,
            generation: EnrollmentGeneration::new(request.generation),
            pairing_id: request.pairing_id.as_deref().map(pairing_id).transpose()?,
            image: guest_image(&request.image, "image")?,
            role: computer_role(request.role)?,
            resources: required_into!(request.resources)?,
            enrollment: enrollment(&request.enrollment_json)?,
            start: request.start,
            return_when_resumed: request.return_when_resumed,
        };
        Ok((computer_id(&request.computer_id)?, create))
    }
}

pub(crate) fn set_enrollment_request(
    computer_id: ComputerId,
    request: SetEnrollment,
) -> proto::SetEnrollmentRequest {
    proto::SetEnrollmentRequest {
        computer_id: computer_id.to_string(),
        generation: request.generation.get(),
        pairing_id: request
            .pairing_id
            .map(|pairing| pairing.as_uuid().to_string()),
        enrollment_json: enrollment_json(&request.enrollment),
    }
}

impl TryFrom<proto::SetEnrollmentRequest> for (ComputerId, SetEnrollment) {
    type Error = ConversionError;

    fn try_from(request: proto::SetEnrollmentRequest) -> Result<Self, Self::Error> {
        let set = SetEnrollment {
            generation: EnrollmentGeneration::new(request.generation),
            pairing_id: request.pairing_id.as_deref().map(pairing_id).transpose()?,
            enrollment: enrollment(&request.enrollment_json)?,
        };
        Ok((computer_id(&request.computer_id)?, set))
    }
}

impl TryFrom<proto::ReplaceSystemDiskRequest> for (ComputerId, ReplaceSystemDisk) {
    type Error = ConversionError;

    fn try_from(request: proto::ReplaceSystemDiskRequest) -> Result<Self, Self::Error> {
        let replace = ReplaceSystemDisk {
            image: guest_image(&request.image, "image")?,
        };
        Ok((computer_id(&request.computer_id)?, replace))
    }
}

// The host and its goldens.

impl From<GoldenKey> for proto::GoldenKey {
    fn from(key: GoldenKey) -> Self {
        Self {
            image: key.image.as_str().to_owned(),
            vcpus: u32::from(key.vcpus),
            memory_mib: key.memory_mib,
        }
    }
}

impl TryFrom<proto::GoldenKey> for GoldenKey {
    type Error = ConversionError;

    fn try_from(key: proto::GoldenKey) -> Result<Self, Self::Error> {
        Ok(Self {
            image: guest_image(&key.image, "key.image")?,
            vcpus: narrow!(key.vcpus)?,
            memory_mib: key.memory_mib,
        })
    }
}

impl From<GoldenImage> for proto::GoldenImage {
    fn from(golden: GoldenImage) -> Self {
        let state = match golden.state {
            GoldenState::Building => proto::golden_image::State::Building(proto::GoldenBuilding {}),
            GoldenState::Ready { created_at } => {
                proto::golden_image::State::Ready(proto::GoldenReady {
                    created_at: Some(timestamp(created_at)),
                })
            }
            GoldenState::Failed { message } => {
                proto::golden_image::State::Failed(proto::GoldenFailed { message })
            }
        };
        Self {
            key: Some(golden.key.into()),
            state: Some(state),
        }
    }
}

impl TryFrom<proto::GoldenImage> for GoldenImage {
    type Error = ConversionError;

    fn try_from(golden: proto::GoldenImage) -> Result<Self, Self::Error> {
        let state = match required!(golden.state)? {
            proto::golden_image::State::Building(_) => GoldenState::Building,
            proto::golden_image::State::Ready(ready) => GoldenState::Ready {
                created_at: date_time!(ready.created_at)?,
            },
            proto::golden_image::State::Failed(failed) => GoldenState::Failed {
                message: failed.message,
            },
        };
        Ok(Self {
            key: required_into!(golden.key)?,
            state,
        })
    }
}

impl From<GoldenUsage> for proto::GoldenUsage {
    fn from(usage: GoldenUsage) -> Self {
        Self {
            golden: Some(
                GoldenImage {
                    key: usage.key,
                    state: usage.state,
                }
                .into(),
            ),
            clones: usage.clones,
            computers: usage.computers,
        }
    }
}

impl TryFrom<proto::GoldenUsage> for GoldenUsage {
    type Error = ConversionError;

    fn try_from(usage: proto::GoldenUsage) -> Result<Self, Self::Error> {
        let golden: GoldenImage = required_into!(usage.golden)?;
        Ok(Self {
            key: golden.key,
            state: golden.state,
            clones: usage.clones,
            computers: usage.computers,
        })
    }
}

impl From<HostLimits> for proto::HostLimits {
    fn from(limits: HostLimits) -> Self {
        Self {
            guest_memory_max_bytes: limits.guest_memory_max_bytes,
            squeeze_above_bytes: limits.squeeze_above_bytes,
            squeeze_below_bytes: limits.squeeze_below_bytes,
            home_disk_gib: limits.home_disk_gib,
        }
    }
}

impl TryFrom<proto::HostLimits> for HostLimits {
    type Error = ConversionError;

    fn try_from(limits: proto::HostLimits) -> Result<Self, Self::Error> {
        HostLimits::new(
            limits.guest_memory_max_bytes,
            limits.squeeze_above_bytes,
            limits.squeeze_below_bytes,
            limits.home_disk_gib,
        )
        .map_err(|error| invalid("limits", error))
    }
}

impl From<HostInfo> for proto::Host {
    fn from(host: HostInfo) -> Self {
        Self {
            name: host.name,
            firecracker_version: host.firecracker_version,
            agent_version: host.agent_version,
            limits: host.limits.map(Into::into),
            cpus: host.cpus,
            memory_total_bytes: host.memory_total_bytes,
            memory_available_bytes: host.memory_available_bytes,
            guest_resident_memory_bytes: host.guest_resident_memory_bytes,
            ksm_shared_bytes: host.ksm_shared_bytes,
            network_slots: Some(proto::NetworkSlots {
                total: host.network_slots.total,
                free: host.network_slots.free,
            }),
            images: host
                .images
                .into_iter()
                .map(|image| image.as_str().to_owned())
                .collect(),
            goldens: host.goldens.into_iter().map(Into::into).collect(),
            move_address: host.move_address,
        }
    }
}

impl TryFrom<proto::Host> for HostInfo {
    type Error = ConversionError;

    fn try_from(host: proto::Host) -> Result<Self, Self::Error> {
        let network_slots = required!(host.network_slots)?;
        Ok(Self {
            name: host.name,
            firecracker_version: host.firecracker_version,
            agent_version: host.agent_version,
            limits: host.limits.map(TryInto::try_into).transpose()?,
            cpus: host.cpus,
            memory_total_bytes: host.memory_total_bytes,
            memory_available_bytes: host.memory_available_bytes,
            guest_resident_memory_bytes: host.guest_resident_memory_bytes,
            ksm_shared_bytes: host.ksm_shared_bytes,
            network_slots: NetworkSlots {
                total: network_slots.total,
                free: network_slots.free,
            },
            images: host
                .images
                .iter()
                .map(|image| guest_image(image, "images"))
                .collect::<Result<_, _>>()?,
            goldens: host
                .goldens
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, _>>()?,
            move_address: host.move_address,
        })
    }
}

// Images.

impl From<ImageFileSource> for proto::ImageFileSource {
    fn from(source: ImageFileSource) -> Self {
        Self {
            name: proto::ImageFileName::from(source.name).into(),
            url: source.url.0,
            sha256: source.sha256.into(),
            bytes: source.bytes,
        }
    }
}

impl TryFrom<proto::ImageFileSource> for ImageFileSource {
    type Error = ConversionError;

    fn try_from(source: proto::ImageFileSource) -> Result<Self, Self::Error> {
        Ok(Self {
            name: image_file_name(source.name)?,
            url: SourceUrl(source.url),
            sha256: sha256(source.sha256, "files.sha256")?,
            bytes: source.bytes,
        })
    }
}

impl From<StageImage> for proto::StageImageRequest {
    fn from(request: StageImage) -> Self {
        Self {
            image: request.image.as_str().to_owned(),
            files: request.files.into_iter().map(Into::into).collect(),
        }
    }
}

impl TryFrom<proto::StageImageRequest> for StageImage {
    type Error = ConversionError;

    fn try_from(request: proto::StageImageRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            image: guest_image(&request.image, "image")?,
            files: request
                .files
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, _>>()?,
        })
    }
}

impl From<ImageFileDigest> for proto::ImageFileDigest {
    fn from(digest: ImageFileDigest) -> Self {
        Self {
            name: proto::ImageFileName::from(digest.name).into(),
            sha256: digest.sha256.into(),
            bytes: digest.bytes,
        }
    }
}

impl TryFrom<proto::ImageFileDigest> for ImageFileDigest {
    type Error = ConversionError;

    fn try_from(digest: proto::ImageFileDigest) -> Result<Self, Self::Error> {
        Ok(Self {
            name: image_file_name(digest.name)?,
            sha256: sha256(digest.sha256, "files.sha256")?,
            bytes: digest.bytes,
        })
    }
}

fn digests(files: Vec<proto::ImageFileDigest>) -> Result<Vec<ImageFileDigest>, ConversionError> {
    files.into_iter().map(TryInto::try_into).collect()
}

impl From<StagedImage> for proto::StagedImage {
    fn from(staged: StagedImage) -> Self {
        let files = |files: Vec<ImageFileDigest>| files.into_iter().map(Into::into).collect();
        let state = match staged.state {
            ImageState::Ready { files: ready } => {
                proto::staged_image::State::Ready(proto::ImageReady {
                    files: ready.map(|ready| proto::ImageFileDigests {
                        files: files(ready),
                    }),
                })
            }
            ImageState::Staging => proto::staged_image::State::Staging(proto::ImageStaging {}),
            ImageState::Failed { reason } => {
                proto::staged_image::State::Failed(proto::ImageFailed { reason })
            }
            ImageState::Conflict { files: held } => {
                proto::staged_image::State::Conflict(proto::ImageConflict { files: files(held) })
            }
        };
        Self {
            image: staged.image.as_str().to_owned(),
            state: Some(state),
        }
    }
}

impl TryFrom<proto::StagedImage> for StagedImage {
    type Error = ConversionError;

    fn try_from(staged: proto::StagedImage) -> Result<Self, Self::Error> {
        let state = match required!(staged.state)? {
            proto::staged_image::State::Ready(ready) => ImageState::Ready {
                files: ready.files.map(|ready| digests(ready.files)).transpose()?,
            },
            proto::staged_image::State::Staging(_) => ImageState::Staging,
            proto::staged_image::State::Failed(failed) => ImageState::Failed {
                reason: failed.reason,
            },
            proto::staged_image::State::Conflict(conflict) => ImageState::Conflict {
                files: digests(conflict.files)?,
            },
        };
        Ok(Self {
            image: guest_image(&staged.image, "image.image")?,
            state,
        })
    }
}

// Moves.

pub(crate) fn expect_move_request(
    computer_id: ComputerId,
    request: ExpectMove,
) -> proto::ExpectMoveRequest {
    proto::ExpectMoveRequest {
        computer_id: computer_id.to_string(),
        ticket: request.ticket.expose().to_owned(),
        expires_at: Some(timestamp(request.expires_at)),
    }
}

impl TryFrom<proto::ExpectMoveRequest> for (ComputerId, ExpectMove) {
    type Error = ConversionError;

    fn try_from(request: proto::ExpectMoveRequest) -> Result<Self, Self::Error> {
        let expect = ExpectMove {
            ticket: MoveTicket::new(request.ticket),
            expires_at: date_time!(request.expires_at)?,
        };
        Ok((computer_id(&request.computer_id)?, expect))
    }
}

pub(crate) fn replicate_request(
    computer_id: ComputerId,
    request: Replicate,
) -> proto::ReplicateRequest {
    proto::ReplicateRequest {
        computer_id: computer_id.to_string(),
        target: request.target,
        ticket: request.ticket.expose().to_owned(),
    }
}

impl TryFrom<proto::ReplicateRequest> for (ComputerId, Replicate) {
    type Error = ConversionError;

    fn try_from(request: proto::ReplicateRequest) -> Result<Self, Self::Error> {
        let replicate = Replicate {
            target: request.target,
            ticket: MoveTicket::new(request.ticket),
        };
        Ok((computer_id(&request.computer_id)?, replicate))
    }
}

pub(crate) fn adopt_request(
    computer_id: ComputerId,
    request: AdoptComputer,
) -> proto::AdoptRequest {
    proto::AdoptRequest {
        computer_id: computer_id.to_string(),
        control_plane_id: request.control_plane_id.as_str().to_owned(),
        generation: request.generation.get(),
    }
}

impl TryFrom<proto::AdoptRequest> for (ComputerId, AdoptComputer) {
    type Error = ConversionError;

    fn try_from(request: proto::AdoptRequest) -> Result<Self, Self::Error> {
        let adopt = AdoptComputer {
            control_plane_id: control_plane_id(&request.control_plane_id)?,
            generation: EnrollmentGeneration::new(request.generation),
        };
        Ok((computer_id(&request.computer_id)?, adopt))
    }
}

impl From<MoveHolding> for proto::MoveHolding {
    fn from(holding: MoveHolding) -> Self {
        Self {
            computer_id: holding.computer_id.to_string(),
            live: holding.live,
            staged: holding.staged,
            snapshots: holding.snapshots,
        }
    }
}

impl TryFrom<proto::MoveHolding> for MoveHolding {
    type Error = ConversionError;

    fn try_from(holding: proto::MoveHolding) -> Result<Self, Self::Error> {
        Ok(Self {
            computer_id: computer_id(&holding.computer_id)?,
            live: holding.live,
            staged: holding.staged,
            snapshots: holding.snapshots,
        })
    }
}

/// A holding an answer must carry.
pub(crate) fn answered_holding(
    holding: Option<proto::MoveHolding>,
) -> Result<MoveHolding, ConversionError> {
    required(holding, "holding")?.try_into()
}

impl From<Replication> for proto::Replication {
    fn from(replication: Replication) -> Self {
        let state = match replication.state {
            ReplicationState::Idle => proto::replication::State::Idle(proto::ReplicationIdle {}),
            ReplicationState::Running => {
                proto::replication::State::Running(proto::ReplicationRunning {})
            }
            ReplicationState::Done => proto::replication::State::Done(proto::ReplicationDone {}),
            ReplicationState::Failed { message } => {
                proto::replication::State::Failed(proto::ReplicationFailed { message })
            }
        };
        Self {
            state: Some(state),
            released: replication.released,
            snapshot: replication.snapshot,
            incremental_from: replication.incremental_from,
            bytes: replication.bytes,
            started_at: replication.started_at.map(timestamp),
            finished_at: replication.finished_at.map(timestamp),
        }
    }
}

impl TryFrom<proto::Replication> for Replication {
    type Error = ConversionError;

    fn try_from(replication: proto::Replication) -> Result<Self, Self::Error> {
        let state = match required!(replication.state)? {
            proto::replication::State::Idle(_) => ReplicationState::Idle,
            proto::replication::State::Running(_) => ReplicationState::Running,
            proto::replication::State::Done(_) => ReplicationState::Done,
            proto::replication::State::Failed(failed) => ReplicationState::Failed {
                message: failed.message,
            },
        };
        Ok(Self {
            state,
            released: replication.released,
            snapshot: replication.snapshot,
            incremental_from: replication.incremental_from,
            bytes: replication.bytes,
            started_at: optional_date_time(replication.started_at, "replication.started_at")?,
            finished_at: optional_date_time(replication.finished_at, "replication.finished_at")?,
        })
    }
}

/// A replication an answer must carry.
pub(crate) fn answered_replication(
    replication: Option<proto::Replication>,
) -> Result<Replication, ConversionError> {
    required(replication, "replication")?.try_into()
}

// Exec. The client's first message names the computer and the program;
// `trace_id` never travels (the agent stamps its own, from the call's
// `traceparent`).

pub(crate) fn exec_start(computer_id: ComputerId, request: ExecRequest) -> proto::ExecRequest {
    proto::ExecRequest {
        frame: Some(proto::exec_request::Frame::Start(proto::ExecStart {
            computer_id: computer_id.to_string(),
            argv: request.argv,
            uid: request.uid,
            gid: request.gid,
            env: request.env.into_iter().collect(),
            cwd: request.cwd,
        })),
    }
}

impl From<ExecInput> for proto::ExecRequest {
    fn from(input: ExecInput) -> Self {
        let frame = match input {
            ExecInput::Stdin(bytes) => proto::exec_request::Frame::Stdin(bytes),
            ExecInput::CloseStdin => proto::exec_request::Frame::CloseStdin(proto::CloseStdin {}),
        };
        Self { frame: Some(frame) }
    }
}

/// An exec request message as the server reads it: the start, or input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExecMessage {
    /// The first message: what to run, where.
    Start {
        computer_id: ComputerId,
        request: ExecRequest,
    },
    /// A later message.
    Input(ExecInput),
}

/// An encoded frame of `length` bytes fits the agent's frame limit.
fn within_one_frame(length: usize, field: &'static str) -> Result<(), ConversionError> {
    let limit = usize::try_from(MAX_FRAME_BYTES).unwrap_or(usize::MAX);
    if length > limit {
        return Err(invalid(
            field,
            format!("a {length}-byte frame, over the {limit}-byte limit"),
        ));
    }
    Ok(())
}

impl TryFrom<proto::ExecRequest> for ExecMessage {
    type Error = ConversionError;

    fn try_from(message: proto::ExecRequest) -> Result<Self, Self::Error> {
        Ok(match required!(message.frame)? {
            proto::exec_request::Frame::Start(start) => {
                let request = ExecRequest {
                    argv: start.argv,
                    uid: start.uid,
                    gid: start.gid,
                    env: start.env.into_iter().collect::<BTreeMap<_, _>>(),
                    cwd: start.cwd,
                    trace_id: None,
                };
                // The agent passes the start on as one frame.
                let encoded = Frame::Start(request.clone())
                    .encode()
                    .map_err(|error| invalid("frame.start", error))?;
                within_one_frame(encoded.len(), "frame.start")?;
                Self::Start {
                    computer_id: computer_id(&start.computer_id)?,
                    request,
                }
            }
            proto::exec_request::Frame::Stdin(bytes) => {
                // The agent passes stdin on as frames, a kind byte and the
                // bytes.
                within_one_frame(bytes.len() + 1, "frame.stdin")?;
                Self::Input(ExecInput::Stdin(bytes))
            }
            proto::exec_request::Frame::CloseStdin(_) => Self::Input(ExecInput::CloseStdin),
        })
    }
}

impl From<ExecOutput> for proto::ExecResponse {
    fn from(output: ExecOutput) -> Self {
        let frame = match output {
            ExecOutput::Stdout(bytes) => proto::exec_response::Frame::Stdout(bytes),
            ExecOutput::Stderr(bytes) => proto::exec_response::Frame::Stderr(bytes),
            ExecOutput::Exited(code) => proto::exec_response::Frame::Exited(code),
            ExecOutput::Failed(message) => proto::exec_response::Frame::Failed(message),
        };
        Self { frame: Some(frame) }
    }
}

impl TryFrom<proto::ExecResponse> for ExecOutput {
    type Error = ConversionError;

    fn try_from(message: proto::ExecResponse) -> Result<Self, Self::Error> {
        Ok(match required!(message.frame)? {
            proto::exec_response::Frame::Stdout(bytes) => Self::Stdout(bytes),
            proto::exec_response::Frame::Stderr(bytes) => Self::Stderr(bytes),
            proto::exec_response::Frame::Exited(code) => Self::Exited(code),
            proto::exec_response::Frame::Failed(message) => Self::Failed(message),
        })
    }
}
