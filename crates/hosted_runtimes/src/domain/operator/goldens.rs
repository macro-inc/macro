//! The goldens pass: every admitting Firecracker host keeps a ready golden
//! of each image new computers are created from, in every shape they are
//! created in, so creates rarely wait on a golden build. An image upgrade
//! builds its image's goldens before it rolls; this pass covers what it
//! does not: a host added later, and a golden a host lost.
//!
//! Every replica runs it: building a golden that is ready or building is a
//! no-op on the host. A golden whose build failed is logged as an error once
//! per replica when it fails (and at info once it recovers) and not built
//! again here, so a failure that repeats never keeps the host's one build
//! slot busy; a create or an image upgrade retries it. A host
//! without an image's files cannot build its golden (an image upgrade
//! stages them); that is logged, never fatal, and one unreachable host or
//! golden skips only itself.
//!
//! The goldens prune deletes the goldens no family needs: a golden of an
//! image that is not a family's desired image, the release before it, a
//! release after it or the image upgrade under way, which nothing on its
//! host uses (no dataset cloned from it, no computer on its image and
//! shape, no build under way). [`KeptImages::verdict`] decides; the host
//! checks again and refuses a golden in use, whatever the prune believed.
//! A family whose desired image is unset, or whose desired or previous
//! release is past the releases read, keeps every golden of its image
//! directory.

use std::collections::{HashMap, HashSet};

use tracing::field::Empty;

use super::{ComputerOperator, internal};
use crate::domain::image::GuestImage;
use crate::domain::image_admin::{DesiredImage, ImageCatalog, ImageRelease, MAX_LISTED};
use crate::domain::image_upgrade::{
    GoldenDeletion, GoldenState, HostGolden, HostImageError, HostImages, ImageVersion,
    new_computer_shapes,
};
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

/// What one goldens prune did, counted over every host's goldens.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct GoldensPrune {
    /// Firecracker hosts checked.
    pub hosts: usize,
    /// Goldens kept.
    pub kept: usize,
    /// Goldens deleted.
    pub deleted: usize,
    /// Goldens the host refused to delete: in use after all.
    pub refused: usize,
    /// Goldens whose delete failed.
    pub errors: usize,
    /// Hosts whose goldens could not be listed.
    pub unreachable: usize,
}

/// Why the goldens prune keeps a golden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum KeptReason {
    /// A family's desired image: new computers boot it.
    Desired,
    /// The newest release of a family published before its desired image:
    /// where the family goes back to.
    Previous,
    /// A release of a family published after its desired image: it may be
    /// set desired next.
    Newer,
    /// The image upgrade under way rolls it out.
    Upgrading,
    /// No desired image says where its family stands: none is set, or the
    /// desired or previous release is past the releases read.
    UnknownFamily,
    /// Being built.
    Building,
    /// Datasets on its host are cloned from it.
    Cloned,
    /// Computers on its host run its image in its shape.
    Computers,
}

/// What the goldens prune does with one golden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoldenVerdict {
    /// Keep it.
    Keep(KeptReason),
    /// Ask its host to delete it.
    Delete,
}

/// The images whose goldens every host keeps, whatever uses them, and the
/// families whose history says which of the rest are old.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct KeptImages {
    images: HashMap<GuestImage, KeptReason>,
    /// Image directories (`macro-box` of `macro-box/2026-12-04a`) of the
    /// families whose desired and previous releases are among those read.
    known_families: HashSet<String>,
}

/// An image's directory, which names its family: `macro-box-agent` of
/// `macro-box-agent/2026-12-04a`.
fn image_directory(image: &GuestImage) -> Option<&str> {
    image
        .as_str()
        .rsplit_once('/')
        .map(|(directory, _)| directory)
}

impl KeptImages {
    /// From each family's desired image, the newest releases (newest
    /// first; `every_release` when that is all of them) and the image
    /// upgrade under way.
    pub fn new(
        desired: &[DesiredImage],
        releases: &[ImageRelease],
        every_release: bool,
        upgrading: Option<&ImageVersion>,
    ) -> Self {
        let mut kept = Self::default();
        for desired in desired {
            let image = desired.version.image();
            kept.images.insert(image.clone(), KeptReason::Desired);
            let Some(family) = image_directory(image) else {
                continue;
            };
            let Some(position) = releases
                .iter()
                .position(|release| release.version == desired.version)
            else {
                continue;
            };

            // Releases are newest first: those before the desired one are
            // newer, the first of the family after it is the previous one.
            let of_family =
                |release: &&ImageRelease| image_directory(release.version.image()) == Some(family);
            for newer in releases[..position].iter().filter(of_family) {
                kept.images
                    .entry(newer.version.image().clone())
                    .or_insert(KeptReason::Newer);
            }
            match releases[position + 1..].iter().find(of_family) {
                Some(previous) => {
                    kept.images
                        .entry(previous.version.image().clone())
                        .or_insert(KeptReason::Previous);
                }
                // The previous release may lie past the releases read.
                None if !every_release => continue,
                None => {}
            }
            kept.known_families.insert(family.to_owned());
        }
        if let Some(upgrading) = upgrading {
            kept.images
                .entry(upgrading.image().clone())
                .or_insert(KeptReason::Upgrading);
        }
        kept
    }

    /// Delete a golden only when its image is old for a known family and
    /// nothing on its host uses it.
    pub fn verdict(&self, golden: &HostGolden) -> GoldenVerdict {
        if let Some(reason) = self.images.get(&golden.image) {
            return GoldenVerdict::Keep(*reason);
        }
        let known = image_directory(&golden.image)
            .is_some_and(|family| self.known_families.contains(family));
        if !known {
            GoldenVerdict::Keep(KeptReason::UnknownFamily)
        } else if golden.state == GoldenState::Building {
            GoldenVerdict::Keep(KeptReason::Building)
        } else if golden.clones > 0 {
            GoldenVerdict::Keep(KeptReason::Cloned)
        } else if golden.computers > 0 {
            GoldenVerdict::Keep(KeptReason::Computers)
        } else {
            GoldenVerdict::Delete
        }
    }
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
    /// One goldens pass: on every admitting Firecracker host, build each
    /// golden of the images new computers are created from, in new
    /// computers' shapes, that the host lacks.
    #[tracing::instrument(
        name = "computer.goldens.ensure",
        skip_all,
        fields(
            images = Empty,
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
        let mut images = self.images.every().await.map_err(internal)?;
        images.sort_unstable();
        images.dedup();
        tracing::Span::current().record("images", images.len());
        if images.is_empty() {
            return Ok(pass);
        }
        let hosts = self.admitting_firecracker_hosts().await?;
        pass.hosts = hosts.len();
        for record in &hosts {
            if let Err(error) = self.ensure_host_goldens(record, &images, &mut pass).await {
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
        images: &[GuestImage],
        pass: &mut GoldensPass,
    ) -> Result<(), ComputerError> {
        let fleet = self.fleet.fleet(record).map_err(internal)?;
        for image in images {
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

    /// One goldens prune: on every Firecracker host, delete the goldens
    /// [`KeptImages::verdict`] lets go. Without a desired image nothing is
    /// known, so nothing is deleted.
    #[tracing::instrument(
        name = "computer.goldens.prune",
        skip_all,
        fields(
            families = Empty,
            hosts = Empty,
            kept = Empty,
            deleted = Empty,
            refused = Empty,
            errors = Empty,
            unreachable = Empty,
        ),
        err
    )]
    pub async fn prune_goldens<Catalog: ImageCatalog>(
        &self,
        catalog: &Catalog,
    ) -> Result<GoldensPrune, ComputerError> {
        let mut pass = GoldensPrune::default();
        let desired = catalog.desired().await.map_err(internal)?;
        tracing::Span::current().record("families", desired.len());
        if desired.is_empty() {
            return Ok(pass);
        }
        let releases = catalog.releases(MAX_LISTED).await.map_err(internal)?;
        let upgrade = catalog.open_upgrade().await.map_err(internal)?;
        let kept = KeptImages::new(
            &desired,
            &releases,
            releases.len() < usize::from(MAX_LISTED),
            upgrade.as_ref().map(|upgrade| &upgrade.image),
        );
        let hosts = self.firecracker_hosts().await?;
        pass.hosts = hosts.len();
        for record in &hosts {
            if let Err(error) = self.prune_host_goldens(record, &kept, &mut pass).await {
                pass.unreachable += 1;
                tracing::warn!(host_id = %record.id, host = %record.name, error = ?error, "could not prune a host's goldens");
            }
        }
        let span = tracing::Span::current();
        span.record("hosts", pass.hosts);
        span.record("kept", pass.kept);
        span.record("deleted", pass.deleted);
        span.record("refused", pass.refused);
        span.record("errors", pass.errors);
        span.record("unreachable", pass.unreachable);
        Ok(pass)
    }

    /// Delete the goldens `kept` lets go on `record`'s host; counts each in
    /// `pass`. One golden whose delete fails skips only itself.
    #[tracing::instrument(
        name = "computer.goldens.prune_host",
        skip_all,
        fields(host_id = %record.id, host = %record.name, goldens = Empty, kept = Empty, deleted = Empty),
        err
    )]
    async fn prune_host_goldens(
        &self,
        record: &HostRecord,
        kept: &KeptImages,
        pass: &mut GoldensPrune,
    ) -> Result<(), ComputerError> {
        let fleet = self.fleet.fleet(record).map_err(internal)?;
        let goldens = fleet.goldens().await.map_err(internal)?;
        let (mut kept_here, mut deleted_here) = (0usize, 0usize);
        for golden in &goldens {
            if let GoldenVerdict::Keep(reason) = kept.verdict(golden) {
                kept_here += 1;
                pass.kept += 1;
                tracing::debug!(host_id = %record.id, host = %record.name, image = %golden.image, vcpus = golden.vcpus, memory_mib = golden.memory_mib, kept_reason = <&'static str>::from(reason), "golden kept");
                continue;
            }
            match fleet.delete_golden(golden).await {
                Ok(GoldenDeletion::Deleted) => {
                    deleted_here += 1;
                    pass.deleted += 1;
                    tracing::info!(host_id = %record.id, host = %record.name, image = %golden.image, vcpus = golden.vcpus, memory_mib = golden.memory_mib, "deleted a golden no family needs and nothing uses");
                }
                Ok(GoldenDeletion::InUse) => {
                    pass.refused += 1;
                    tracing::info!(host_id = %record.id, host = %record.name, image = %golden.image, vcpus = golden.vcpus, memory_mib = golden.memory_mib, "the host kept a golden still in use");
                }
                Err(error) => {
                    pass.errors += 1;
                    tracing::warn!(host_id = %record.id, host = %record.name, image = %golden.image, vcpus = golden.vcpus, memory_mib = golden.memory_mib, error = ?error, "could not delete a golden");
                }
            }
        }
        let span = tracing::Span::current();
        span.record("goldens", goldens.len());
        span.record("kept", kept_here);
        span.record("deleted", deleted_here);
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
