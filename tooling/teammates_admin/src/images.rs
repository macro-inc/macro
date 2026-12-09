//! `teammates_admin images`: published images and the image each family of
//! computers should run, as the control plane's `images` commands
//! (`POST /internal/admin`). The harness converges every computer of a
//! family onto its desired image.

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use hosted_runtimes_core::image_admin::{
    Actor, ImageFamily, ImageRelease, ImagesCommand, ImagesOutcome, SourceSha,
};
use hosted_runtimes_core::image_upgrade::{ImageFile, ImageVersion};
use teammates_control_core::{AdminCommand, AdminOutcome};

use crate::cli::{Context, Exit, Failure, Outcome};
use crate::confirm;
use crate::control_plane::ControlPlane;
use crate::table;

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
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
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
    type Err = hosted_runtimes_core::image_upgrade::InvalidImageVersion;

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
fn publish(version: ImageVersion, manifest: &Path, by: Actor) -> Result<ImagesCommand, Failure> {
    let manifest: Manifest = serde_json::from_slice(
        &std::fs::read(manifest).map_err(Failure::failed)?,
    )
    .map_err(|error| {
        Failure::new(
            Exit::Invalid,
            rootcause::report!("the manifest is not an image's files.json: {error}"),
        )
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
    context: Context,
) -> Outcome {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let releases = match images(control_plane, ImagesCommand::Releases {}).await? {
            ImagesOutcome::Releases { releases } => releases,
            other => return Err(unexpected(&other)),
        };
        match staging(&releases, version) {
            Staging::Staged => {
                let staged = releases
                    .into_iter()
                    .filter(|release| release.version == *version)
                    .collect();
                return context.print(&ImagesOutcome::Releases { releases: staged }, human);
            }
            Staging::NotPublished => {
                return Err(Failure::new(
                    Exit::NotFound,
                    rootcause::report!("{version} is not published"),
                ));
            }
            Staging::Pending => {}
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(Failure::new(
                Exit::Unavailable,
                rootcause::report!("{version} is not staged yet"),
            ));
        }
        tokio::time::sleep(WAIT_INTERVAL).await;
    }
}

/// Run one `images` subcommand.
pub async fn run(command: ImagesCommandLine, context: Context) -> Outcome {
    let control_plane = ControlPlane::new(REQUEST_TIMEOUT, context.env)?;
    match command {
        ImagesCommandLine::Status => {
            let outcome = images(&control_plane, ImagesCommand::Status {}).await?;
            context.print(&outcome, human)
        }
        ImagesCommandLine::Releases => {
            let outcome = images(&control_plane, ImagesCommand::Releases {}).await?;
            context.print(&outcome, human)
        }
        ImagesCommandLine::Publish {
            version,
            manifest,
            by,
            yes,
        } => {
            confirm::confirmed(context.env, yes, "Publish this image", version.as_str())?;
            let outcome = images(&control_plane, publish(version, &manifest, by)?).await?;
            context.print(&outcome, human)
        }
        ImagesCommandLine::WaitStaged {
            version,
            timeout_minutes,
        } => {
            wait_staged(
                &control_plane,
                &version,
                Duration::from_secs(timeout_minutes.saturating_mul(60)),
                context,
            )
            .await
        }
        ImagesCommandLine::SetDesired {
            family,
            version,
            expected,
            by,
            yes,
        } => {
            confirm::require_terminal(yes)?;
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
            let from = expected
                .as_ref()
                .map_or_else(|| "unset".to_owned(), ToString::to_string);
            confirm::confirmed(
                context.env,
                yes,
                &format!("Move every {family} computer from {from} to {version}"),
                version.as_str(),
            )?;
            let command = ImagesCommand::SetDesired {
                family,
                version,
                expected,
                by,
            };
            let outcome = images(&control_plane, command).await?;
            context.print(&outcome, human)
        }
    }
}

async fn images(
    control_plane: &ControlPlane,
    command: ImagesCommand,
) -> Result<ImagesOutcome, Failure> {
    match control_plane.run(&AdminCommand::Images(command)).await? {
        AdminOutcome::Images(outcome) => Ok(outcome),
        other => Err(Failure::failed(format!(
            "the harness answered another area's outcome: {other:?}"
        ))),
    }
}

fn unexpected(outcome: &ImagesOutcome) -> Failure {
    Failure::failed(format!(
        "the harness answered another command's outcome: {outcome:?}"
    ))
}

/// An outcome as people read it.
fn human(outcome: &ImagesOutcome) -> String {
    match outcome {
        ImagesOutcome::Status { families, upgrade } => {
            let families = if families.is_empty() {
                "no desired image".to_owned()
            } else {
                table::render(
                    &[
                        "FAMILY",
                        "DESIRED",
                        "CONVERGED",
                        "DRIFTED",
                        "SET BY",
                        "SET AT",
                    ],
                    &families
                        .iter()
                        .map(|status| {
                            vec![
                                status.desired.family.to_string(),
                                status.desired.version.to_string(),
                                status.converged.to_string(),
                                status.drifted.to_string(),
                                status.desired.set_by.as_str().to_owned(),
                                status.desired.set_at.to_string(),
                            ]
                        })
                        .collect::<Vec<_>>(),
                )
            };
            let upgrade = upgrade.as_ref().map_or_else(
                || "no upgrade under way".to_owned(),
                |upgrade| {
                    format!(
                        "upgrade {} to {}: {}, {}/{} computers finished",
                        upgrade.id,
                        upgrade.image,
                        upgrade.state,
                        upgrade.finished,
                        upgrade.computers
                    )
                },
            );
            format!("{families}\n{upgrade}")
        }
        ImagesOutcome::Releases { releases } => releases_table(releases),
        ImagesOutcome::Published { release } => releases_table(std::slice::from_ref(release)),
        ImagesOutcome::Desired { desired } => format!(
            "desired {} image {} (set by {} at {})",
            desired.family,
            desired.version,
            desired.set_by.as_str(),
            desired.set_at
        ),
    }
}

fn releases_table(releases: &[ImageRelease]) -> String {
    table::render(
        &[
            "VERSION",
            "SOURCE",
            "STAGED",
            "PUBLISHED BY",
            "PUBLISHED AT",
        ],
        &releases
            .iter()
            .map(|release| {
                vec![
                    release.version.to_string(),
                    release.source_sha.as_str().to_owned(),
                    if release.staged { "yes" } else { "no" }.to_owned(),
                    release.published_by.as_str().to_owned(),
                    release.published_at.to_string(),
                ]
            })
            .collect::<Vec<_>>(),
    )
}
