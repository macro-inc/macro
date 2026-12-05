//! `teammates_admin runtime`: the environment's desired teammate runtime,
//! and one computer's update to try a build, as the control plane's
//! `runtime` commands (`POST /internal/admin`). The harness rolls the
//! desired runtime to every computer at once.
//!
//! An update's request file holds a presigned URL: it is read, never
//! printed.

use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

use hosted_runtimes::domain::ids::ComputerId;
use hosted_runtimes::domain::runtime_admin::{
    DesiredRuntime, RuntimeChoice, RuntimeCommand, RuntimeOutcome,
};
use hosted_runtimes::domain::runtime_update::{RuntimeBundle, RuntimeUpdateOutcome};
use semver::Version;
use teammates_control::domain::{AdminCommand, AdminOutcome};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::confirm;
use crate::control_plane::ControlPlane;

#[cfg(feature = "release")]
mod publish;
#[cfg(test)]
mod test;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Longer than an update's deadline, so `--wait` sees its outcome.
const WAIT_LIMIT: Duration = Duration::from_secs(95 * 60);
/// How often `--wait` asks for the outcome.
const WAIT_INTERVAL: Duration = Duration::from_secs(10);

#[derive(Debug, clap::Subcommand)]
pub enum RuntimeCommandLine {
    /// The runtime every computer should run.
    Desired,
    /// Set the runtime every computer should run: a released version, or
    /// `newest` to follow the newest release of its major.
    SetDesired {
        /// A released version, or `newest`.
        choice: Choice,
        /// The desired version you read (`unset` before any): refused if it
        /// changed since. Read now when left out.
        #[arg(long)]
        expected: Option<Expected>,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Request one computer's update to a build, to try it.
    Update {
        /// The teammate's computer.
        #[arg(long)]
        computer: ComputerId,
        /// JSON `{version, digest, url}`: the bundle's version, its SHA-256
        /// and a presigned download URL from this environment's bucket.
        #[arg(long)]
        request: PathBuf,
        /// Wait for its outcome, and fail unless it applied.
        #[arg(long)]
        wait: bool,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// A requested update's outcome.
    Status { id: Uuid },
    /// Release the runtime `main` builds to the catalog, straight to the
    /// runtime bucket with CI's key (the release workflow's): plan first,
    /// then publish the built bundle. Feature `release` only.
    #[cfg(feature = "release")]
    Publish(publish::PublishArgs),
}

/// `newest` or a version, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice(RuntimeChoice);

impl FromStr for Choice {
    type Err = semver::Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text == "newest" {
            return Ok(Self(RuntimeChoice::Newest));
        }
        Ok(Self(RuntimeChoice::Version {
            version: Version::parse(text)?,
        }))
    }
}

/// A version, or `unset`, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected(Option<Version>);

impl FromStr for Expected {
    type Err = semver::Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text == "unset" {
            return Ok(Self(None));
        }
        Version::parse(text).map(|version| Self(Some(version)))
    }
}

/// The control plane command for `set-desired`.
fn set_desired(choice: Choice, expected: Option<Version>) -> RuntimeCommand {
    RuntimeCommand::SetDesired {
        choice: choice.0,
        expected,
    }
}

/// Run one `runtime` subcommand.
pub async fn run(command: RuntimeCommandLine) -> Result<(), rootcause::Report> {
    // Releases are build artifacts: no control plane is involved.
    #[cfg(feature = "release")]
    let command = match command {
        RuntimeCommandLine::Publish(args) => return publish::run(args).await,
        command => command,
    };
    let control_plane = ControlPlane::new(REQUEST_TIMEOUT)?;
    match command {
        RuntimeCommandLine::Desired => {
            print_desired(
                desired(&control_plane, RuntimeCommand::Desired {})
                    .await?
                    .as_ref(),
            );
        }
        RuntimeCommandLine::SetDesired {
            choice,
            expected,
            yes,
        } => {
            let expected = match expected {
                Some(Expected(expected)) => expected,
                None => desired(&control_plane, RuntimeCommand::Desired {})
                    .await?
                    .and_then(|desired| desired.version),
            };
            if !yes {
                let to = match &choice.0 {
                    RuntimeChoice::Newest => "newest".to_owned(),
                    RuntimeChoice::Version { version } => version.to_string(),
                };
                let from = expected
                    .as_ref()
                    .map_or_else(|| "unset".to_owned(), ToString::to_string);
                confirm::typed(&format!("Move every computer from {from} to {to}"), &to)?;
            }
            print_desired(
                desired(&control_plane, set_desired(choice, expected))
                    .await?
                    .as_ref(),
            );
        }
        RuntimeCommandLine::Update {
            computer,
            request,
            wait,
            yes,
        } => {
            let bundle: RuntimeBundle =
                serde_json::from_slice(&Zeroizing::new(std::fs::read(request)?))
                    .map_err(|_| rootcause::report!("the request is not a runtime bundle"))?;
            let confirm = if yes {
                computer
            } else {
                let typed = confirm::answer(
                    &format!("Update computer {computer} to this build"),
                    &computer.to_string(),
                )?;
                typed
                    .parse()
                    .map_err(|_| rootcause::report!("not confirmed: nothing changed"))?
            };
            let id = match runtime(
                &control_plane,
                RuntimeCommand::Update {
                    computer,
                    bundle,
                    confirm,
                },
            )
            .await?
            {
                RuntimeOutcome::Recorded { id } => id,
                RuntimeOutcome::NotFromBucket => {
                    return Err(rootcause::report!(
                        "the bundle is not from this deployment's runtime bucket"
                    ));
                }
                RuntimeOutcome::Ineligible => {
                    return Err(rootcause::report!(
                        "computer {computer} is not a running agent teammate's, \
                         or something else holds it"
                    ));
                }
                other => return Err(unexpected(&other)),
            };
            println!("runtime update {id} recorded");
            if wait {
                return wait_for(&control_plane, id).await;
            }
        }
        RuntimeCommandLine::Status { id } => match status(&control_plane, id).await? {
            Some(outcome) => println!("runtime update {id}: {}", outcome.as_ref()),
            None => println!("runtime update {id}: pending"),
        },
        #[cfg(feature = "release")]
        RuntimeCommandLine::Publish(_) => {
            return Err(rootcause::report!(
                "runtime publish runs without a control plane"
            ));
        }
    }
    Ok(())
}

async fn runtime(
    control_plane: &ControlPlane,
    command: RuntimeCommand,
) -> Result<RuntimeOutcome, rootcause::Report> {
    match control_plane.run(&AdminCommand::Runtime(command)).await? {
        AdminOutcome::Runtime(outcome) => Ok(outcome),
        other => Err(rootcause::report!(
            "the control_plane answered another area's outcome: {other:?}"
        )),
    }
}

async fn desired(
    control_plane: &ControlPlane,
    command: RuntimeCommand,
) -> Result<Option<DesiredRuntime>, rootcause::Report> {
    match runtime(control_plane, command).await? {
        RuntimeOutcome::Desired { desired } => Ok(desired),
        other => Err(unexpected(&other)),
    }
}

async fn status(
    control_plane: &ControlPlane,
    id: Uuid,
) -> Result<Option<RuntimeUpdateOutcome>, rootcause::Report> {
    match runtime(control_plane, RuntimeCommand::Status { id }).await? {
        RuntimeOutcome::Status { result, .. } => Ok(result),
        other => Err(unexpected(&other)),
    }
}

fn unexpected(outcome: &RuntimeOutcome) -> rootcause::Report {
    rootcause::report!("the control_plane answered another command's outcome: {outcome:?}")
}

fn print_desired(desired: Option<&DesiredRuntime>) {
    let Some(desired) = desired else {
        println!("no desired runtime: computers keep their image's runtime");
        return;
    };
    let version = desired
        .version
        .as_ref()
        .map_or_else(|| "unset".to_owned(), ToString::to_string);
    let follows = if desired.follow_newest {
        format!(", following the newest {}.x", desired.major)
    } else {
        String::new()
    };
    println!(
        "desired runtime {version}{follows} (since {})",
        desired.updated_at
    );
    if let Some(rolling) = &desired.rolling {
        println!("  rolling {rolling}");
    }
}

/// Ask for `id`'s outcome until it has one.
async fn wait_for(control_plane: &ControlPlane, id: Uuid) -> Result<(), rootcause::Report> {
    let deadline = tokio::time::Instant::now() + WAIT_LIMIT;
    loop {
        if let Some(outcome) = status(control_plane, id).await? {
            println!("runtime update {id}: {}", outcome.as_ref());
            return match outcome {
                RuntimeUpdateOutcome::Applied => Ok(()),
                RuntimeUpdateOutcome::Refused
                | RuntimeUpdateOutcome::RolledBack
                | RuntimeUpdateOutcome::RollbackFailed
                | RuntimeUpdateOutcome::Expired
                | RuntimeUpdateOutcome::NeedsOperator
                | RuntimeUpdateOutcome::Busy
                | RuntimeUpdateOutcome::Incompatible => {
                    Err(rootcause::report!("runtime update {id} did not apply"))
                }
            };
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(rootcause::report!("runtime update {id} has no outcome yet"));
        }
        tokio::time::sleep(WAIT_INTERVAL).await;
    }
}
