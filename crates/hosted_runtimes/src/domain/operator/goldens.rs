//! The goldens pass: every admitting Firecracker host keeps a ready golden
//! of each image new computers are created from, in every shape they are
//! created in, so no create waits on a golden build. An image upgrade
//! builds its image's goldens before it rolls; this pass covers what it
//! does not: the images new computers are configured with switching to one
//! no upgrade prepared, a host added later, and a golden a host lost.
//!
//! Every replica runs it: building a golden that is ready or building is a
//! no-op on the host. A host without an image's files cannot build its
//! golden (an image upgrade stages them); that is logged, never fatal, and
//! one unreachable host skips only itself.

use tracing::field::Empty;

use super::{ComputerOperator, internal};
use crate::domain::image::GuestImage;
use crate::domain::image_upgrade::{GoldenState, HostImageError, HostImages, new_computer_shapes};
use crate::domain::models::HostRecord;
use crate::domain::ports::{ComputerRepo, Fleets, Harnesses, SetupNotices};
use crate::domain::service::{Clock, ComputerError};

/// What one goldens pass found, counted per host, image and shape.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct GoldensPass {
    /// Admitting Firecracker hosts checked.
    pub hosts: usize,
    /// Goldens already ready.
    pub ready: usize,
    /// Goldens being built before this pass.
    pub building: usize,
    /// Builds this pass started (absent or failed before).
    pub started: usize,
    /// Of those, builds of a golden whose last build failed.
    pub retried: usize,
    /// Goldens of an image the host does not hold.
    pub image_missing: usize,
    /// Hosts that could not be asked.
    pub unreachable: usize,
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
    /// Keep ready goldens of `images`, the images new computers are created
    /// from (deduplicated here), on every admitting Firecracker host.
    pub fn with_golden_images(mut self, mut images: Vec<GuestImage>) -> Self {
        images.sort_unstable();
        images.dedup();
        self.golden_images = images;
        self
    }

    /// One goldens pass: on every admitting Firecracker host, build each
    /// golden of the configured images and new computers' shapes that is not
    /// ready or building.
    #[tracing::instrument(
        name = "computer.goldens.ensure",
        skip_all,
        fields(
            images = self.golden_images.len(),
            hosts = Empty,
            ready = Empty,
            building = Empty,
            started = Empty,
            retried = Empty,
            image_missing = Empty,
            unreachable = Empty,
        ),
        err
    )]
    pub async fn ensure_goldens(&self) -> Result<GoldensPass, ComputerError> {
        let mut pass = GoldensPass::default();
        if self.golden_images.is_empty() {
            return Ok(pass);
        }
        let hosts = self.admitting_firecracker_hosts().await?;
        pass.hosts = hosts.len();
        for record in &hosts {
            if let Err(error) = self.ensure_host_goldens(record, &mut pass).await {
                pass.unreachable += 1;
                tracing::warn!(host_id = %record.id, host = %record.name, error = ?error, "could not keep a host's goldens ready");
            }
        }
        let span = tracing::Span::current();
        span.record("hosts", pass.hosts);
        span.record("ready", pass.ready);
        span.record("building", pass.building);
        span.record("started", pass.started);
        span.record("retried", pass.retried);
        span.record("image_missing", pass.image_missing);
        span.record("unreachable", pass.unreachable);
        Ok(pass)
    }

    /// Build every golden `record`'s host lacks; counts each in `pass`.
    async fn ensure_host_goldens(
        &self,
        record: &HostRecord,
        pass: &mut GoldensPass,
    ) -> Result<(), ComputerError> {
        let fleet = self.fleet.fleet(record).map_err(internal)?;
        for image in &self.golden_images {
            for shape in new_computer_shapes() {
                let failure = match fleet.golden(image, shape).await.map_err(internal)? {
                    GoldenState::Ready => {
                        pass.ready += 1;
                        continue;
                    }
                    GoldenState::Building => {
                        pass.building += 1;
                        continue;
                    }
                    GoldenState::Absent => None,
                    GoldenState::Failed(reason) => Some(reason),
                };
                match fleet.build_golden(image, shape).await {
                    Ok(_) => {
                        pass.started += 1;
                        if let Some(reason) = &failure {
                            pass.retried += 1;
                            tracing::warn!(host_id = %record.id, host = %record.name, %image, vcpus = shape.vcpus.get(), memory_gib = shape.memory_gib.get(), reason, "building a golden again after its build failed");
                        } else {
                            tracing::info!(host_id = %record.id, host = %record.name, %image, vcpus = shape.vcpus.get(), memory_gib = shape.memory_gib.get(), "building a golden a host lacked");
                        }
                    }
                    Err(error) if error.is_refused() => {
                        pass.image_missing += 1;
                        tracing::warn!(host_id = %record.id, host = %record.name, %image, error = ?error, "a host lacks an image new computers are created from; an image upgrade stages it");
                    }
                    Err(error) => return Err(internal(error)),
                }
            }
        }
        Ok(())
    }
}
