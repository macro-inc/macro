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

use hosted_runtimes_core::ids::ComputerId;
use hosted_runtimes_core::runtime_admin::{
    AbandonedBy, DesiredRuntime, RuntimeChoice, RuntimeCommand, RuntimeOutcome,
};
use hosted_runtimes_core::runtime_update::{AbandonReason, RuntimeBundle, RuntimeUpdateOutcome};
use semver::Version;
use teammates_control_core::{AdminCommand, AdminOutcome};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::cli::{Context, Exit, Failure, Outcome};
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
    /// End an update its guest has not started (no fence, replacement or
    /// restart reported), so it no longer holds its computer: for one stuck
    /// on a disconnected guest. Refused once the guest started it.
    Abandon {
        /// The update.
        id: Uuid,
        /// Why, for the audit log: a closed set, never free text.
        #[arg(long, value_enum)]
        reason: Reason,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Clear the hold of an update that ended `needs_operator`, once you
    /// settled its computer by hand (the guest reports the selected runtime
    /// and no transaction left), so it no longer holds that computer.
    ClearHold {
        /// The update.
        id: Uuid,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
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

/// Why an update is abandoned, as typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Reason {
    /// Its computer's agent is removed or recreated, which the update
    /// holds up.
    Recreate,
    /// None of these.
    Other,
}

impl From<Reason> for AbandonReason {
    fn from(reason: Reason) -> Self {
        match reason {
            Reason::Recreate => Self::Recreate,
            Reason::Other => Self::Other,
        }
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
pub async fn run(command: RuntimeCommandLine, context: Context) -> Outcome {
    let control_plane = || ControlPlane::new(REQUEST_TIMEOUT, context.env);
    match command {
        RuntimeCommandLine::Desired => {
            let control_plane = control_plane()?;
            let outcome = runtime(&control_plane, RuntimeCommand::Desired {}).await?;
            context.print(&outcome, human)
        }
        RuntimeCommandLine::SetDesired {
            choice,
            expected,
            yes,
        } => {
            confirm::require_terminal(yes)?;
            let control_plane = control_plane()?;
            let expected = match expected {
                Some(Expected(expected)) => expected,
                None => desired(&control_plane)
                    .await?
                    .and_then(|desired| desired.version),
            };
            let to = match &choice.0 {
                RuntimeChoice::Newest => "newest".to_owned(),
                RuntimeChoice::Version { version } => version.to_string(),
            };
            let from = expected
                .as_ref()
                .map_or_else(|| "unset".to_owned(), ToString::to_string);
            confirm::confirmed(
                context.env,
                yes,
                &format!("Move every computer from {from} to {to}"),
                &to,
            )?;
            let outcome = runtime(&control_plane, set_desired(choice, expected)).await?;
            context.print(&outcome, human)
        }
        RuntimeCommandLine::Update {
            computer,
            request,
            wait,
            yes,
        } => {
            let control_plane = control_plane()?;
            let bundle: RuntimeBundle = serde_json::from_slice(&Zeroizing::new(
                std::fs::read(request).map_err(Failure::failed)?,
            ))
            .map_err(|_| {
                Failure::new(
                    Exit::Invalid,
                    rootcause::report!("the request is not a runtime bundle"),
                )
            })?;
            confirm::confirmed(
                context.env,
                yes,
                &format!("Update computer {computer} to this build"),
                &computer.to_string(),
            )?;
            let outcome = runtime(
                &control_plane,
                RuntimeCommand::Update {
                    computer,
                    bundle,
                    confirm: computer,
                },
            )
            .await?;
            if !wait {
                context.print(&outcome, human)?;
            }
            match outcome {
                RuntimeOutcome::Recorded { id } if wait => {
                    eprintln!("Waiting for runtime update {id}");
                    wait_for(&control_plane, id, context).await
                }
                RuntimeOutcome::Recorded { .. } => Ok(()),
                RuntimeOutcome::NotFromBucket | RuntimeOutcome::Ineligible => Err(Failure::new(
                    Exit::Refused,
                    rootcause::report!(
                        "computer {computer}'s update was not recorded: {}",
                        human(&outcome)
                    ),
                )),
                other => Err(unexpected(&other)),
            }
        }
        RuntimeCommandLine::Status { id } => {
            let control_plane = control_plane()?;
            let outcome = runtime(&control_plane, RuntimeCommand::Status { id }).await?;
            context.print(&outcome, human)
        }
        RuntimeCommandLine::Abandon { id, reason, yes } => {
            let control_plane = control_plane()?;
            confirm::confirmed(
                context.env,
                yes,
                &format!("Abandon runtime update {id}"),
                &id.to_string(),
            )?;
            let outcome = runtime(
                &control_plane,
                RuntimeCommand::Abandon {
                    id,
                    reason: reason.into(),
                    confirm: id,
                },
            )
            .await?;
            context.print(&outcome, human)
        }
        RuntimeCommandLine::ClearHold { id, yes } => {
            let control_plane = control_plane()?;
            confirm::confirmed(
                context.env,
                yes,
                &format!("Clear the operator hold of runtime update {id}"),
                &id.to_string(),
            )?;
            let outcome = runtime(
                &control_plane,
                RuntimeCommand::ClearHold { id, confirm: id },
            )
            .await?;
            context.print(&outcome, human)
        }
        #[cfg(feature = "release")]
        RuntimeCommandLine::Publish(args) => Box::pin(publish::run(args, context)).await,
    }
}

/// One runtime command's outcome.
pub async fn runtime(
    control_plane: &ControlPlane,
    command: RuntimeCommand,
) -> Result<RuntimeOutcome, Failure> {
    match control_plane.run(&AdminCommand::Runtime(command)).await? {
        AdminOutcome::Runtime(outcome) => Ok(outcome),
        other => Err(Failure::failed(format!(
            "the harness answered another area's outcome: {other:?}"
        ))),
    }
}

async fn desired(control_plane: &ControlPlane) -> Result<Option<DesiredRuntime>, Failure> {
    match runtime(control_plane, RuntimeCommand::Desired {}).await? {
        RuntimeOutcome::Desired { desired } => Ok(desired),
        other => Err(unexpected(&other)),
    }
}

fn unexpected(outcome: &RuntimeOutcome) -> Failure {
    Failure::failed(format!(
        "the harness answered another command's outcome: {outcome:?}"
    ))
}

/// An outcome as people read it.
pub fn human(outcome: &RuntimeOutcome) -> String {
    match outcome {
        RuntimeOutcome::Desired { desired: None } => {
            "no desired runtime: computers keep their image's runtime".to_owned()
        }
        RuntimeOutcome::Desired {
            desired: Some(desired),
        } => {
            let version = desired
                .version
                .as_ref()
                .map_or_else(|| "unset".to_owned(), ToString::to_string);
            let follows = if desired.follow_newest {
                format!(", following the newest {}.x", desired.major)
            } else {
                String::new()
            };
            let rolling = desired
                .rolling
                .as_ref()
                .map_or_else(String::new, |rolling| format!("; rolling {rolling}"));
            format!(
                "desired runtime {version}{follows} (since {}){rolling}",
                desired.updated_at
            )
        }
        RuntimeOutcome::Recorded { id } => format!("runtime update {id} recorded"),
        RuntimeOutcome::NotFromBucket => {
            "not recorded: the bundle is not from this deployment's runtime bucket".to_owned()
        }
        RuntimeOutcome::Ineligible => {
            "not recorded: the computer is not a running agent teammate's, or something else holds it"
                .to_owned()
        }
        RuntimeOutcome::Status {
            id,
            result,
            refusal,
            abandonment,
        } => {
            let result = result.as_ref().map_or("pending", |result| result.as_ref());
            match (refusal, abandonment) {
                (Some(refusal), _) => {
                    format!("runtime update {id}: {result} ({})", refusal.as_ref())
                }
                (None, Some(abandonment)) => {
                    let by = match abandonment.by {
                        AbandonedBy::Operator => "an operator".to_owned(),
                        AbandonedBy::GithubRun { run_id } => format!("GitHub run {run_id}"),
                    };
                    let reason: &str = abandonment.reason.into();
                    format!(
                        "runtime update {id}: {result} by {by} at {} ({reason})",
                        abandonment.at
                    )
                }
                (None, None) => format!("runtime update {id}: {result}"),
            }
        }
        RuntimeOutcome::Abandoned { id } => {
            format!("runtime update {id} abandoned: it no longer holds its computer")
        }
        RuntimeOutcome::HoldCleared { id } => {
            format!("runtime update {id}: its hold is cleared, so it no longer holds its computer")
        }
    }
}

/// Ask for `id`'s outcome until it has one.
async fn wait_for(control_plane: &ControlPlane, id: Uuid, context: Context) -> Outcome {
    let deadline = tokio::time::Instant::now() + WAIT_LIMIT;
    loop {
        let outcome = runtime(control_plane, RuntimeCommand::Status { id }).await?;
        let RuntimeOutcome::Status { result, .. } = outcome else {
            return Err(unexpected(&outcome));
        };
        if let Some(result) = result {
            context.print(&outcome, human)?;
            return match result {
                RuntimeUpdateOutcome::Applied => Ok(()),
                RuntimeUpdateOutcome::Refused
                | RuntimeUpdateOutcome::RolledBack
                | RuntimeUpdateOutcome::RollbackFailed
                | RuntimeUpdateOutcome::Expired
                | RuntimeUpdateOutcome::NeedsOperator
                | RuntimeUpdateOutcome::Busy
                | RuntimeUpdateOutcome::Incompatible
                | RuntimeUpdateOutcome::Abandoned => Err(Failure::new(
                    Exit::Failed,
                    rootcause::report!("runtime update {id} did not apply"),
                )),
            };
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(Failure::new(
                Exit::Unavailable,
                rootcause::report!("runtime update {id} has no outcome yet"),
            ));
        }
        tokio::time::sleep(WAIT_INTERVAL).await;
    }
}
