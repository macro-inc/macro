//! The image convergence pass: every published release is staged on the
//! admitting hosts, and each family's live computers converge onto its
//! desired image ([`crate::domain::image_admin`]). While no image upgrade
//! is under way, the pass starts one: with no computers, staging the
//! newest release no upgrade staged, or else of the due computers of the
//! first family that has any; the upgrade pass carries it out. A release
//! whose staging failed, and a computer that failed, are tried again after
//! [`RETRY_DELAY`]; nothing pauses convergence.

use chrono::Duration;
use tracing::field::Empty;

use super::internal;
use crate::domain::image_admin::{ImageCatalog, ImageFileUrls, ImageRelease};
use crate::domain::image_upgrade::{
    ImageSource, ImageUpgrades, MAX_COMPUTERS, NewImageUpgrade, StartUpgradeError,
};
use crate::domain::operator::start_image_upgrade;
use crate::domain::service::{Clock, ComputerError};

/// How long a computer whose upgrade failed or rolled back waits before
/// it is tried again.
pub const RETRY_DELAY: Duration = Duration::minutes(30);
/// Computers under way at once in a convergence upgrade.
pub const BATCH_SIZE: u8 = 4;
/// How long a computer may stay in use before an upgrade skips it; it is
/// due again on the next pass.
pub const IDLE_WAIT: Duration = Duration::hours(1);
/// How long macrod has to come back after a boot.
pub const RECONNECT_TIMEOUT: Duration = Duration::minutes(10);
/// How long the hosts may fetch the files: the idle wait plus the upgrade's
/// grace, which bounds staging.
pub const FILE_URL_LIFETIME: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);
/// `created_by` of the upgrades this pass starts.
pub const CREATED_BY: &str = "image convergence";

/// Converges computers onto their family's desired image.
pub struct ImageConvergence<Catalog, Upgrades, Files, Time> {
    catalog: Catalog,
    upgrades: Upgrades,
    files: Files,
    clock: Time,
}

impl<Catalog, Upgrades, Files, Time> ImageConvergence<Catalog, Upgrades, Files, Time>
where
    Catalog: ImageCatalog,
    Upgrades: ImageUpgrades,
    Files: ImageFileUrls,
    Time: Clock,
{
    /// The pass over these ports.
    pub fn new(catalog: Catalog, upgrades: Upgrades, files: Files, clock: Time) -> Self {
        Self {
            catalog,
            upgrades,
            files,
            clock,
        }
    }

    /// The image catalog it converges by.
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// Count every family's computers and, unless an upgrade is under way,
    /// start one: staging the newest release no upgrade staged, if any,
    /// else moving the due computers of the first family that has some.
    #[tracing::instrument(
        name = "computer.image_convergence.pass",
        skip_all,
        fields(families = Empty, converged = Empty, drifted = Empty, due = Empty, image = Empty, started = Empty, upgrade_id = Empty, outcome = Empty),
        err
    )]
    pub async fn pass(&self) -> Result<(), ComputerError> {
        let span = tracing::Span::current();
        let now = self.clock.now();
        let desired = self.catalog.desired().await.map_err(internal)?;
        span.record("families", desired.len());
        let (mut converged, mut drifted, mut due_total) = (0u32, 0u32, 0usize);
        let mut first_due = None;
        for desired in &desired {
            let convergence = self
                .catalog
                .convergence(
                    desired.family,
                    &desired.version,
                    now - RETRY_DELAY,
                    MAX_COMPUTERS as u16,
                )
                .await
                .map_err(internal)?;
            converged += convergence.converged;
            drifted += convergence.drifted;
            due_total += convergence.due.len();
            if first_due.is_none() && !convergence.due.is_empty() {
                first_due = Some((desired.version.clone(), convergence.due));
            }
        }
        span.record("converged", converged);
        span.record("drifted", drifted);
        span.record("due", due_total);
        if self
            .catalog
            .open_upgrade()
            .await
            .map_err(internal)?
            .is_some()
        {
            span.record("outcome", "upgrade_open");
            return Ok(());
        }
        // A new release is staged first: until it is, it cannot be desired.
        let (release, computers) = match self
            .catalog
            .unstaged(now - RETRY_DELAY)
            .await
            .map_err(internal)?
        {
            Some(release) => (release, Vec::new()),
            None => {
                let Some((version, computers)) = first_due else {
                    span.record("outcome", "converged");
                    return Ok(());
                };
                let Some(release) = self.catalog.release(&version).await.map_err(internal)? else {
                    // Storage keeps a desired image published; never expected.
                    tracing::error!(image = %version, "the desired image is not published");
                    span.record("outcome", "not_published");
                    return Ok(());
                };
                (release, computers)
            }
        };
        span.record("image", release.version.as_str());
        let request = NewImageUpgrade {
            image: release.version.clone(),
            sources: self.sources(&release).await?,
            computers,
            batch_size: BATCH_SIZE,
            idle_wait: IDLE_WAIT,
            reconnect_timeout: RECONNECT_TIMEOUT,
            created_by: CREATED_BY.to_owned(),
        };
        match start_image_upgrade(&self.upgrades, &request, now)
            .await
            .map_err(internal)?
        {
            Ok(upgrade) => {
                span.record("started", request.computers.len());
                span.record("upgrade_id", tracing::field::display(upgrade.id));
                span.record(
                    "outcome",
                    if request.computers.is_empty() {
                        "staging"
                    } else {
                        "started"
                    },
                );
            }
            // Another replica started one first.
            Err(StartUpgradeError::AnotherUnderWay) => {
                span.record("outcome", "upgrade_open");
            }
            Err(refused) => {
                tracing::error!(error = %refused, "image convergence could not start an upgrade");
                span.record("outcome", "refused");
            }
        }
        Ok(())
    }

    async fn sources(&self, release: &ImageRelease) -> Result<Vec<ImageSource>, ComputerError> {
        let mut sources = Vec::new();
        for file in release.files.files() {
            sources.push(ImageSource {
                file: file.clone(),
                url: self
                    .files
                    .file_url(&release.version, file, FILE_URL_LIFETIME)
                    .await
                    .map_err(internal)?,
            });
        }
        Ok(sources)
    }
}

#[cfg(test)]
mod test;
