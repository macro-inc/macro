//! The goldens pass: every admitting Firecracker host keeps a ready golden
//! of each image new computers are created from, in every shape they are
//! created in, so creates rarely wait on a golden build. An image upgrade
//! builds its image's goldens before it rolls; this pass covers what it
//! does not: the images new computers are configured with switching to one
//! no upgrade prepared, a host added later, and a golden a host lost.
//!
//! Every replica runs it: building a golden that is ready or building is a
//! no-op on the host. A golden whose build failed is logged as an error once
//! per replica when it fails (and at info once it recovers) and not built
//! again here, so a failure that repeats never keeps the host's one build
//! slot busy; a create or an image upgrade retries it. A host
//! without an image's files cannot build its golden (an image upgrade
//! stages them); that is logged, never fatal, and one unreachable host or
//! golden skips only itself.

use tracing::field::Empty;

use super::{ComputerOperator, internal};
use crate::domain::image::GuestImage;
use crate::domain::image_upgrade::{GoldenState, HostImageError, HostImages, new_computer_shapes};
use crate::domain::lifecycle::HostId;
use crate::domain::models::HostRecord;
use crate::domain::ports::{ComputerRepo, Fleets, Harnesses, SetupNotices};
use crate::domain::service::{Clock, ComputerError};
use crate::domain::spec::ComputerResources;

/// One golden: a host's image, in one shape.
pub(super) type GoldenKey = (HostId, GuestImage, ComputerResources);

/// What one goldens pass found, counted per host, image and shape.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct GoldensPass {
    /// Admitting Firecracker hosts checked.
    pub hosts: usize,
    /// Goldens already ready.
    pub ready: usize,
    /// Goldens being built before this pass.
    pub building: usize,
    /// Builds this pass started, of goldens the host lacked.
    pub started: usize,
    /// Goldens whose last build failed; left for a create or an image
    /// upgrade to build again.
    pub failed: usize,
    /// Goldens of an image the host does not hold.
    pub image_missing: usize,
    /// Goldens that could not be read or built.
    pub errors: usize,
    /// Hosts whose fleet could not be built.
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
    /// golden of the configured images and new computers' shapes the host
    /// lacks.
    #[tracing::instrument(
        name = "computer.goldens.ensure",
        skip_all,
        fields(
            images = self.golden_images.len(),
            hosts = Empty,
            ready = Empty,
            building = Empty,
            started = Empty,
            failed = Empty,
            image_missing = Empty,
            errors = Empty,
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
        span.record("failed", pass.failed);
        span.record("image_missing", pass.image_missing);
        span.record("errors", pass.errors);
        span.record("unreachable", pass.unreachable);
        Ok(pass)
    }

    /// Build every golden `record`'s host lacks; counts each in `pass`.
    /// One golden that cannot be asked about skips only itself.
    async fn ensure_host_goldens(
        &self,
        record: &HostRecord,
        pass: &mut GoldensPass,
    ) -> Result<(), ComputerError> {
        let fleet = self.fleet.fleet(record).map_err(internal)?;
        for image in &self.golden_images {
            for shape in new_computer_shapes() {
                let state = match fleet.golden(image, shape).await {
                    Ok(state) => state,
                    Err(error) => {
                        pass.errors += 1;
                        tracing::warn!(host_id = %record.id, host = %record.name, %image, error = ?error, "could not read a host's golden");
                        continue;
                    }
                };
                let key = (record.id, image.clone(), shape);
                if !matches!(state, GoldenState::Failed(_)) && self.forget_failed_golden(&key) {
                    tracing::info!(host_id = %record.id, host = %record.name, %image, vcpus = shape.vcpus.get(), memory_gib = shape.memory_gib.get(), "a golden that failed to build is no longer failed");
                }
                match state {
                    GoldenState::Ready => pass.ready += 1,
                    GoldenState::Building => pass.building += 1,
                    // Not built again here: a deterministic failure would
                    // rebuild every pass, queued before the builds creates
                    // wait on. A create or an image upgrade retries it.
                    GoldenState::Failed(reason) => {
                        pass.failed += 1;
                        if self.remember_failed_golden(key) {
                            tracing::error!(host_id = %record.id, host = %record.name, %image, vcpus = shape.vcpus.get(), memory_gib = shape.memory_gib.get(), reason, "a golden of an image new computers are created from failed to build");
                        }
                    }
                    GoldenState::Absent => match fleet.build_golden(image, shape).await {
                        Ok(_) => {
                            pass.started += 1;
                            tracing::info!(host_id = %record.id, host = %record.name, %image, vcpus = shape.vcpus.get(), memory_gib = shape.memory_gib.get(), "building a golden a host lacked");
                        }
                        Err(error) if error.is_refused() => {
                            pass.image_missing += 1;
                            tracing::warn!(host_id = %record.id, host = %record.name, %image, error = ?error, "a host lacks an image new computers are created from; an image upgrade stages it");
                        }
                        Err(error) => {
                            pass.errors += 1;
                            tracing::warn!(host_id = %record.id, host = %record.name, %image, error = ?error, "could not build a host's golden");
                        }
                    },
                }
            }
        }
        Ok(())
    }

    /// Whether `key` was not already known failed.
    fn remember_failed_golden(&self, key: GoldenKey) -> bool {
        self.failed_goldens
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key)
    }

    /// Whether `key` was known failed.
    fn forget_failed_golden(&self, key: &GoldenKey) -> bool {
        self.failed_goldens
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(key)
    }
}
