//! `teammates_admin images`: published images and the image each family of
//! computers should run, as the control plane's `images` commands
//! (`POST /internal/admin`). The harness converges every computer of a
//! family onto its desired image.

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use hosted_runtimes::domain::image_admin::{
    Actor, DesiredImage, FamilyStatus, ImageFamily, ImageRelease, ImagesCommand, ImagesOutcome,
    SourceSha,
};
use hosted_runtimes::domain::image_upgrade::{ImageFile, ImageVersion};
use teammates_control::domain::{AdminCommand, AdminOutcome};

use crate::confirm;
use crate::control_plane::ControlPlane;

#[cfg(test)]
mod test;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// How often `wait-staged` asks.
const WAIT_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Debug, clap::Subcommand)]
pub enum ImagesCommandLine {
    /// Each family's desired image, how its computers stand, and the
    /// upgrade under way.
    Status,
    /// The newest published images.
    Releases,
    /// Publish an image whose files are uploaded.
    Publish {
        /// The image version, e.g. `macro-box-agent/2026-12-04a`.
        #[arg(long)]
        version: ImageVersion,
        /// The image workflow's `files.json`: `{source_sha, files}`.
        #[arg(long)]
        manifest: PathBuf,
        /// Who publishes it (a workflow run's URL, or your name).
        #[arg(long)]
        by: Actor,
    },
    /// Wait until a published image is staged on every admitting host, so
    /// it may be set desired; fails if it is not published or the wait
    /// runs out.
    WaitStaged {
        /// The published image version.
        version: ImageVersion,
        /// How long to wait: staging downloads the files and builds the
        /// goldens.
        #[arg(long, default_value_t = 180)]
        timeout_minutes: u64,
    },
    /// Set the image a family's computers should run.
    SetDesired {
        /// `regular` or `agent`.
        family: ImageFamily,
        /// A published image version.
        version: ImageVersion,
        /// The desired version you read (`unset` before any): refused if it
        /// changed since. Read now when left out.
        #[arg(long)]
        expected: Option<Expected>,
        /// Who sets it.
        #[arg(long)]
        by: Actor,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
}

/// An image version, or `unset`, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected(Option<ImageVersion>);

impl FromStr for Expected {
    type Err = hosted_runtimes::domain::image_upgrade::InvalidImageVersion;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text == "unset" {
            return Ok(Self(None));
        }
        ImageVersion::try_new(text).map(|version| Self(Some(version)))
    }
}

/// The image workflow's `files.json`.
#[derive(Debug, serde::Deserialize)]
struct Manifest {
    source_sha: SourceSha,
    files: Vec<ImageFile>,
}

/// The `publish` command from the workflow's manifest.
fn publish(
    version: ImageVersion,
    manifest: &Path,
    by: Actor,
) -> Result<ImagesCommand, rootcause::Report> {
    let manifest: Manifest =
        serde_json::from_slice(&std::fs::read(manifest)?).map_err(|error| {
            rootcause::report!("the manifest is not an image's files.json: {error}")
        })?;
    Ok(ImagesCommand::Publish {
        version,
        source_sha: manifest.source_sha,
        files: manifest.files,
        by,
    })
}

/// Where a release stands, from the newest releases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Staging {
    /// Staged: it may be set desired.
    Staged,
    /// Published, not staged yet.
    Pending,
    /// Not among the published releases.
    NotPublished,
}

fn staging(releases: &[ImageRelease], version: &ImageVersion) -> Staging {
    match releases.iter().find(|release| release.version == *version) {
        Some(release) if release.staged => Staging::Staged,
        Some(_) => Staging::Pending,
        None => Staging::NotPublished,
    }
}

/// Ask for the releases until `version` is staged.
async fn wait_staged(
    control_plane: &ControlPlane,
    version: &ImageVersion,
    timeout: Duration,
) -> Result<(), rootcause::Report> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let releases = match images(control_plane, ImagesCommand::Releases {}).await? {
            ImagesOutcome::Releases { releases } => releases,
            other => return Err(unexpected(&other)),
        };
        match staging(&releases, version) {
            Staging::Staged => {
                println!("{version} is staged");
                return Ok(());
            }
            Staging::NotPublished => {
                return Err(rootcause::report!("{version} is not published"));
            }
            Staging::Pending => {}
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(rootcause::report!("{version} is not staged yet"));
        }
        tokio::time::sleep(WAIT_INTERVAL).await;
    }
}

/// Run one `images` subcommand.
pub async fn run(command: ImagesCommandLine) -> Result<(), rootcause::Report> {
    let control_plane = ControlPlane::new(REQUEST_TIMEOUT)?;
    match command {
        ImagesCommandLine::Status => {
            match images(&control_plane, ImagesCommand::Status {}).await? {
                ImagesOutcome::Status { families, upgrade } => {
                    if families.is_empty() {
                        println!("no desired image");
                    }
                    families.iter().for_each(print_family);
                    match upgrade {
                        Some(upgrade) => println!(
                            "upgrade {} to {}: {}, {}/{} computers finished",
                            upgrade.id,
                            upgrade.image,
                            upgrade.state,
                            upgrade.finished,
                            upgrade.computers
                        ),
                        None => println!("no upgrade under way"),
                    }
                }
                other => return Err(unexpected(&other)),
            }
        }
        ImagesCommandLine::Releases => {
            match images(&control_plane, ImagesCommand::Releases {}).await? {
                ImagesOutcome::Releases { releases } => releases.iter().for_each(print_release),
                other => return Err(unexpected(&other)),
            }
        }
        ImagesCommandLine::Publish {
            version,
            manifest,
            by,
        } => match images(&control_plane, publish(version, &manifest, by)?).await? {
            ImagesOutcome::Published { release } => print_release(&release),
            other => return Err(unexpected(&other)),
        },
        ImagesCommandLine::WaitStaged {
            version,
            timeout_minutes,
        } => {
            wait_staged(
                &control_plane,
                &version,
                Duration::from_secs(timeout_minutes.saturating_mul(60)),
            )
            .await?;
        }
        ImagesCommandLine::SetDesired {
            family,
            version,
            expected,
            by,
            yes,
        } => {
            let expected = match expected {
                Some(Expected(expected)) => expected,
                None => match images(&control_plane, ImagesCommand::Status {}).await? {
                    ImagesOutcome::Status { families, .. } => families
                        .into_iter()
                        .find(|status| status.desired.family == family)
                        .map(|status| status.desired.version),
                    other => return Err(unexpected(&other)),
                },
            };
            if !yes {
                let from = expected
                    .as_ref()
                    .map_or_else(|| "unset".to_owned(), ToString::to_string);
                confirm::typed(
                    &format!("Move every {family} computer from {from} to {version}"),
                    version.as_str(),
                )?;
            }
            let command = ImagesCommand::SetDesired {
                family,
                version,
                expected,
                by,
            };
            match images(&control_plane, command).await? {
                ImagesOutcome::Desired { desired } => print_desired(&desired),
                other => return Err(unexpected(&other)),
            }
        }
    }
    Ok(())
}

async fn images(
    control_plane: &ControlPlane,
    command: ImagesCommand,
) -> Result<ImagesOutcome, rootcause::Report> {
    match control_plane.run(&AdminCommand::Images(command)).await? {
        AdminOutcome::Images(outcome) => Ok(outcome),
        other => Err(rootcause::report!(
            "the harness answered another area's outcome: {other:?}"
        )),
    }
}

fn unexpected(outcome: &ImagesOutcome) -> rootcause::Report {
    rootcause::report!("the harness answered another command's outcome: {outcome:?}")
}

fn print_desired(desired: &DesiredImage) {
    println!(
        "desired {} image {} (set by {} at {})",
        desired.family,
        desired.version,
        desired.set_by.as_str(),
        desired.set_at
    );
}

fn print_family(status: &FamilyStatus) {
    print_desired(&status.desired);
    println!(
        "  {} computers on it, {} on another image",
        status.converged, status.drifted
    );
}

fn print_release(release: &ImageRelease) {
    println!(
        "{} from {} (published by {} at {}), {}",
        release.version,
        release.source_sha.as_str(),
        release.published_by.as_str(),
        release.published_at,
        if release.staged {
            "staged"
        } else {
            "not staged yet"
        }
    );
}
