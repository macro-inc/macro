//! The `runtime` area of the teammates control plane (`POST /internal/admin`):
//! the environment's one desired teammate runtime, and one computer's
//! update. [`RuntimeCommand`] in, [`RuntimeOutcome`] out, run by
//! [`RuntimeAdmin::run`].
//!
//! The desired runtime is the default release channel's target, of any
//! major (the channel's major moves with it; a brain that can't run a
//! release is refused by the guest daemon, `incompatible`), rolled to every
//! computer at once: [`RuntimeAdmin`] keeps that channel's settings at
//! [`all_at_once`] whenever it sets the target, and creates the channel on
//! the first [`RuntimeCommand::SetDesired`]. The rollout pass
//! ([`crate::domain::operator`]) converges the computers.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use semver::Version;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::ids::ComputerId;
use crate::domain::ports::{BundleUrls, ReleaseChannels, RuntimeReleaseCatalog};
use crate::domain::release_channel::{
    BatchPlan, ChannelName, ChannelSettings, NewReleaseChannel, PromoteRefusal, ReleaseChannel,
    ReleaseChannelError, RuntimeMajor,
};
use crate::domain::runtime_release::{RuntimeCatalogError, RuntimeRelease};
use crate::domain::runtime_update::{
    AbandonReason, RuntimeBundle, RuntimeRefusal, RuntimeUpdateAbandoned, RuntimeUpdateAdmin,
    RuntimeUpdateHoldCleared, RuntimeUpdateOutcome, RuntimeUpdateRequested,
};
use crate::domain::service::{Clock, ComputerError};

#[cfg(test)]
mod test;

/// The name of the channel the first [`RuntimeCommand::SetDesired`]
/// creates.
pub const DEFAULT_CHANNEL: &str = "default";

/// Which runtime the environment's computers should run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum RuntimeChoice {
    /// The newest release of any major, prereleases excluded, now and (once
    /// the rollout follows it) as each newer one is released. A brain that
    /// can't run a release is refused by the guest daemon (`incompatible`).
    Newest,
    /// This release, until it is set again.
    Version {
        /// The release.
        #[cfg_attr(feature = "schema", schema(value_type = String))]
        version: Version,
    },
}

/// The environment's desired runtime, as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct DesiredRuntime {
    /// Whether it follows the newest release.
    pub follow_newest: bool,
    /// The major of `version`.
    pub major: RuntimeMajor,
    /// The release every computer should run; `None` before one is set.
    #[cfg_attr(feature = "schema", schema(value_type = Option<String>))]
    pub version: Option<Version>,
    /// A newer release on its way to becoming `version` while
    /// `follow_newest` rolls it; `None` when none is.
    #[cfg_attr(feature = "schema", schema(value_type = Option<String>))]
    pub rolling: Option<Version>,
    /// When it last changed.
    pub updated_at: DateTime<Utc>,
}

impl DesiredRuntime {
    fn of(channel: ReleaseChannel) -> Self {
        Self {
            follow_newest: channel.settings.follow_newest,
            major: channel.major,
            version: channel.target,
            rolling: channel.candidate,
            updated_at: channel.updated_at,
        }
    }
}

/// One runtime command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, strum::EnumDiscriminants)]
#[serde(
    tag = "command",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[strum_discriminants(
    name(RuntimeCommandKind),
    doc = "Which command it is, without its fields.",
    derive(strum::EnumIter, strum::IntoStaticStr),
    strum(serialize_all = "camelCase")
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum RuntimeCommand {
    /// The desired runtime. A struct variant with no fields, not a unit
    /// one, so a stray field is refused: serde ignores the rest of the map
    /// for an internally tagged unit variant.
    Desired {},
    /// Set the desired runtime, only while its version is still `expected`
    /// (what the operator read; `None` before one is set).
    SetDesired {
        /// The runtime.
        choice: RuntimeChoice,
        /// The desired version the operator read.
        #[cfg_attr(feature = "schema", schema(value_type = Option<String>))]
        expected: Option<Version>,
    },
    /// Request one computer's update to a bundle, to try a build; the
    /// runtime update pass runs it.
    Update {
        /// The computer.
        computer: ComputerId,
        /// The bundle: its version, digest and presigned download URL.
        bundle: RuntimeBundle,
        /// The computer's id as the operator typed it.
        confirm: ComputerId,
    },
    /// A requested update's outcome.
    Status {
        /// The update.
        id: Uuid,
    },
    /// End an update its guest has not started, so it no longer holds its
    /// computer; refused once the guest reported a step of it.
    Abandon {
        /// The update.
        id: Uuid,
        /// Why, for the audit log.
        reason: AbandonReason,
        /// The update's id as the operator typed it.
        confirm: Uuid,
    },
    /// Clear the hold of an update that ended `needs_operator`, once the
    /// operator settled its computer, so it no longer holds it.
    ClearHold {
        /// The update.
        id: Uuid,
        /// The update's id as the operator typed it.
        confirm: Uuid,
    },
}

impl RuntimeCommand {
    /// Its kind, for spans and tests.
    pub fn kind(&self) -> RuntimeCommandKind {
        RuntimeCommandKind::from(self)
    }

    /// The version, computer or update it acts on, for spans.
    pub fn target(&self) -> Option<String> {
        match self {
            Self::Desired {}
            | Self::SetDesired {
                choice: RuntimeChoice::Newest,
                ..
            } => None,
            Self::SetDesired {
                choice: RuntimeChoice::Version { version },
                ..
            } => Some(version.to_string()),
            Self::Update { computer, .. } => Some(computer.to_string()),
            Self::Status { id } | Self::Abandon { id, .. } | Self::ClearHold { id, .. } => {
                Some(id.to_string())
            }
        }
    }

    /// Why it runs, for the audit log, for the commands that say.
    pub fn reason(&self) -> Option<&'static str> {
        match self {
            Self::Abandon { reason, .. } => Some((*reason).into()),
            Self::Desired {}
            | Self::SetDesired { .. }
            | Self::Update { .. }
            | Self::Status { .. }
            | Self::ClearHold { .. } => None,
        }
    }
}

/// Who abandoned a runtime update, as the control plane's audit log names
/// them: never a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum AbandonedBy {
    /// An operator's terminal.
    Operator,
    /// A workflow run.
    GithubRun {
        /// The run's id.
        run_id: u64,
    },
}

/// Who abandoned a runtime update, why and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct RuntimeAbandonment {
    /// Who.
    pub by: AbandonedBy,
    /// Why.
    pub reason: AbandonReason,
    /// When the command was sent.
    pub at: DateTime<Utc>,
}

/// What a [`RuntimeCommand`] did. Never carries a bundle's URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum RuntimeOutcome {
    /// The desired runtime as it now is (`Desired`, `SetDesired`); `None`
    /// before one is set.
    Desired {
        /// The desired runtime.
        desired: Option<DesiredRuntime>,
    },
    /// Recorded under `id` (`Update`).
    Recorded {
        /// The update.
        id: Uuid,
    },
    /// Not recorded: the bundle is not from this deployment's runtime
    /// bucket, which the computer's updater would refuse (`Update`).
    NotFromBucket,
    /// Not recorded: the computer is not a running agent teammate's on a
    /// host this control plane drives, or something else holds it
    /// (`Update`).
    Ineligible,
    /// An update's outcome (`Status`); `None` while it is pending.
    Status {
        /// The update.
        id: Uuid,
        /// Its outcome.
        result: Option<RuntimeUpdateOutcome>,
        /// Why the guest refused it, when it did.
        refusal: Option<RuntimeRefusal>,
        /// Who abandoned it and why, when an operator did: read from the
        /// control plane's audit log, which holds it (`None` from
        /// [`RuntimeAdmin`]).
        abandonment: Option<RuntimeAbandonment>,
    },
    /// Abandoned (`Abandon`): it no longer holds its computer.
    Abandoned {
        /// The update.
        id: Uuid,
    },
    /// Its hold is cleared (`ClearHold`): it no longer holds its computer.
    HoldCleared {
        /// The update.
        id: Uuid,
    },
}

/// Why a runtime command failed.
#[derive(Debug, thiserror::Error)]
pub enum RuntimeAdminError<Err: std::error::Error + Send + Sync + 'static> {
    /// The desired version is no longer what the operator read.
    #[error("the desired runtime changed since it was read: it is now {}", describe(.current))]
    Changed {
        /// The desired version now.
        current: Option<Version>,
    },
    /// The catalog has no release to follow.
    #[error("the release catalog has no release")]
    NoRelease,
    /// The version is not a release the runtime can take.
    #[error(transparent)]
    Refused(PromoteRefusal),
    /// The release catalog could not be read.
    #[error("the release catalog could not be read")]
    Catalog(#[source] RuntimeCatalogError),
    /// The command's `confirm` is not the computer or update it acts on.
    #[error("not confirmed: type {0} exactly to confirm")]
    Unconfirmed(String),
    /// No such runtime update.
    #[error("no runtime update {0}")]
    UnknownUpdate(Uuid),
    /// The update holds nothing to clear: it is pending, or it ended with
    /// another outcome than `needs_operator`.
    #[error("runtime update {id} holds nothing to clear: it {}", describe_not_held(.outcome))]
    NotHeld {
        /// The update.
        id: Uuid,
        /// How it ended, if it did.
        outcome: Option<RuntimeUpdateOutcome>,
    },
    /// The update already ended, so there is nothing to abandon.
    #[error("runtime update {id} already ended: {}", .outcome.as_ref())]
    AlreadyEnded {
        /// The update.
        id: Uuid,
        /// How it ended.
        outcome: RuntimeUpdateOutcome,
    },
    /// The guest reported a step of the update: a started transaction
    /// finishes or rolls back on the guest, never by an operator.
    #[error(
        "runtime update {0} was started by its guest: it finishes or rolls back there, so it can't be abandoned"
    )]
    Started(Uuid),
    /// The bundle is not a well-formed request.
    #[error("the request is not a runtime bundle")]
    Malformed,
    /// This service runs no computers, so it cannot update one.
    #[error("this service runs no computers")]
    NoFleet,
    /// Channel storage refused or failed.
    #[error(transparent)]
    Channel(ReleaseChannelError<Err>),
    /// The computer operator failed.
    #[error(transparent)]
    Computer(#[from] ComputerError),
}

fn describe_not_held(outcome: &Option<RuntimeUpdateOutcome>) -> String {
    outcome.as_ref().map_or_else(
        || "is still pending".to_owned(),
        |outcome| format!("ended {}", outcome.as_ref()),
    )
}

fn describe(version: &Option<Version>) -> String {
    version
        .as_ref()
        .map_or_else(|| "unset".to_owned(), ToString::to_string)
}

impl<Err: std::error::Error + Send + Sync + 'static> From<ReleaseChannelError<Err>>
    for RuntimeAdminError<Err>
{
    fn from(error: ReleaseChannelError<Err>) -> Self {
        Self::Channel(error)
    }
}

impl<Err: std::error::Error + Send + Sync + 'static> From<PromoteRefusal>
    for RuntimeAdminError<Err>
{
    fn from(refusal: PromoteRefusal) -> Self {
        match refusal {
            PromoteRefusal::Catalog(error) => Self::Catalog(error),
            refusal => Self::Refused(refusal),
        }
    }
}

/// The result of a runtime command.
pub type RuntimeAdminResult<T, Err> = Result<T, RuntimeAdminError<Err>>;

/// The desired runtime's channel settings: every computer at once, no pause
/// on a rollback (a computer that fails is tried again), following the
/// newest release when `follow_newest`. The default channel keeps its
/// downtime limit.
pub fn all_at_once(follow_newest: bool, stored: &ChannelSettings) -> ChannelSettings {
    ChannelSettings {
        follow_newest,
        batches: BatchPlan::all_at_once(),
        pause_on_rollback: false,
        max_unavailable: stored.max_unavailable,
        is_default: true,
    }
}

/// The release every computer in this environment should run, with its
/// record from the catalog (for its digest and bundle): the desired
/// runtime's version. `None` before one is set; a version the catalog no
/// longer holds is refused with [`PromoteRefusal::NotReleased`]. For a new
/// computer that installs the desired runtime before its agent's first start.
pub async fn desired_release<Channels, Catalog>(
    channels: &Channels,
    catalog: &Catalog,
) -> RuntimeAdminResult<Option<RuntimeRelease>, Channels::Err>
where
    Channels: ReleaseChannels,
    Catalog: RuntimeReleaseCatalog,
{
    let Some(version) = channels
        .default_channel()
        .await?
        .and_then(|channel| channel.target)
    else {
        return Ok(None);
    };
    catalog
        .get(&version)
        .await
        .map_err(RuntimeAdminError::Catalog)?
        .map(Some)
        .ok_or(RuntimeAdminError::Refused(PromoteRefusal::NotReleased(
            version,
        )))
}

/// The desired release and its bundle.
#[derive(Debug, Clone)]
pub struct DesiredBundle {
    /// The release, which the computer records once its guest installs it.
    pub release: Version,
    /// What its guest downloads.
    pub bundle: RuntimeBundle,
}

/// The desired release's bundle, downloadable for
/// [`BUNDLE_URL_LIFETIME`](crate::domain::release_rollout::BUNDLE_URL_LIFETIME):
/// what a computer's guest installs (`runtime.install`) when it has no
/// runtime, before its agent first starts. `None` before a desired runtime
/// is set.
pub async fn desired_bundle<Channels, Catalog>(
    channels: &Channels,
    catalog: &Catalog,
) -> RuntimeAdminResult<Option<DesiredBundle>, Channels::Err>
where
    Channels: ReleaseChannels,
    Catalog: RuntimeReleaseCatalog + BundleUrls,
{
    let Some(release) = desired_release(channels, catalog).await? else {
        return Ok(None);
    };
    let url = catalog
        .bundle_url(
            &release,
            crate::domain::release_rollout::BUNDLE_URL_LIFETIME,
        )
        .await
        .map_err(RuntimeAdminError::Catalog)?;
    Ok(Some(DesiredBundle {
        release: release.version().clone(),
        bundle: release.bundle(url),
    }))
}

/// The runtime commands over channel storage, the release catalog and,
/// where this service runs computers, the computer operator.
pub struct RuntimeAdmin<Channels, Catalog, Time, Updates> {
    channels: Channels,
    catalog: Catalog,
    clock: Time,
    updates: Option<Arc<Updates>>,
}

impl<Channels, Catalog, Time, Updates> RuntimeAdmin<Channels, Catalog, Time, Updates>
where
    Channels: ReleaseChannels,
    Catalog: RuntimeReleaseCatalog,
    Time: Clock,
    Updates: RuntimeUpdateAdmin,
{
    /// The commands over these ports; `updates` is `None` where this service
    /// runs no computers.
    pub fn new(
        channels: Channels,
        catalog: Catalog,
        clock: Time,
        updates: Option<Arc<Updates>>,
    ) -> Self {
        Self {
            channels,
            catalog,
            clock,
            updates,
        }
    }

    /// Run one command.
    pub async fn run(
        &self,
        command: RuntimeCommand,
    ) -> RuntimeAdminResult<RuntimeOutcome, Channels::Err> {
        match command {
            RuntimeCommand::Desired {} => Ok(RuntimeOutcome::Desired {
                desired: self
                    .channels
                    .default_channel()
                    .await?
                    .map(DesiredRuntime::of),
            }),
            RuntimeCommand::SetDesired { choice, expected } => Ok(RuntimeOutcome::Desired {
                desired: Some(self.set_desired(choice, expected).await?),
            }),
            RuntimeCommand::Update {
                computer,
                bundle,
                confirm,
            } => {
                if computer != confirm {
                    return Err(RuntimeAdminError::Unconfirmed(computer.to_string()));
                }
                if !bundle.well_formed() {
                    return Err(RuntimeAdminError::Malformed);
                }
                let updates = self.updates.as_ref().ok_or(RuntimeAdminError::NoFleet)?;
                Ok(match updates.request(computer, &bundle).await? {
                    RuntimeUpdateRequested::Recorded(id) => RuntimeOutcome::Recorded { id },
                    RuntimeUpdateRequested::NotFromBucket => RuntimeOutcome::NotFromBucket,
                    RuntimeUpdateRequested::Ineligible => RuntimeOutcome::Ineligible,
                })
            }
            RuntimeCommand::Status { id } => {
                let updates = self.updates.as_ref().ok_or(RuntimeAdminError::NoFleet)?;
                let result = updates.outcome(id).await?;
                Ok(RuntimeOutcome::Status {
                    id,
                    result: result.map(|result| result.outcome),
                    refusal: result.and_then(|result| result.refusal),
                    abandonment: None,
                })
            }
            RuntimeCommand::Abandon { id, confirm, .. } => {
                if id != confirm {
                    return Err(RuntimeAdminError::Unconfirmed(id.to_string()));
                }
                let updates = self.updates.as_ref().ok_or(RuntimeAdminError::NoFleet)?;
                match updates.abandon(id).await? {
                    RuntimeUpdateAbandoned::Abandoned => Ok(RuntimeOutcome::Abandoned { id }),
                    RuntimeUpdateAbandoned::NotFound => Err(RuntimeAdminError::UnknownUpdate(id)),
                    RuntimeUpdateAbandoned::Settled(outcome) => {
                        Err(RuntimeAdminError::AlreadyEnded { id, outcome })
                    }
                    RuntimeUpdateAbandoned::Started => Err(RuntimeAdminError::Started(id)),
                }
            }
            RuntimeCommand::ClearHold { id, confirm } => {
                if id != confirm {
                    return Err(RuntimeAdminError::Unconfirmed(id.to_string()));
                }
                let updates = self.updates.as_ref().ok_or(RuntimeAdminError::NoFleet)?;
                match updates.clear_hold(id).await? {
                    RuntimeUpdateHoldCleared::Cleared => Ok(RuntimeOutcome::HoldCleared { id }),
                    RuntimeUpdateHoldCleared::NotFound => Err(RuntimeAdminError::UnknownUpdate(id)),
                    RuntimeUpdateHoldCleared::NotHeld(outcome) => {
                        Err(RuntimeAdminError::NotHeld { id, outcome })
                    }
                }
            }
        }
    }

    /// Make `choice` the desired runtime while its version is `expected`.
    async fn set_desired(
        &self,
        choice: RuntimeChoice,
        expected: Option<Version>,
    ) -> RuntimeAdminResult<DesiredRuntime, Channels::Err> {
        let now = self.clock.now();
        let follow_newest = matches!(choice, RuntimeChoice::Newest);
        let version = match choice {
            RuntimeChoice::Version { version } => {
                if self
                    .catalog
                    .get(&version)
                    .await
                    .map_err(RuntimeAdminError::Catalog)?
                    .is_none()
                {
                    return Err(RuntimeAdminError::Refused(PromoteRefusal::NotReleased(
                        version,
                    )));
                }
                version
            }
            RuntimeChoice::Newest => self
                .catalog
                .newest()
                .await
                .map_err(RuntimeAdminError::Catalog)?
                .ok_or(RuntimeAdminError::NoRelease)?
                .version()
                .clone(),
        };
        let channel = match self.channels.default_channel().await? {
            Some(channel) => channel,
            None => {
                if expected.is_some() {
                    return Err(RuntimeAdminError::Changed { current: None });
                }
                let major = RuntimeMajor::try_new(version.major).map_err(|_| {
                    RuntimeAdminError::Refused(PromoteRefusal::NotReleased(version.clone()))
                })?;
                let name = ChannelName::try_new(DEFAULT_CHANNEL).map_err(|_| {
                    RuntimeAdminError::Refused(PromoteRefusal::NotReleased(version.clone()))
                })?;
                self.channels
                    .create(
                        NewReleaseChannel {
                            name,
                            major,
                            settings: all_at_once(follow_newest, &ChannelSettings::default()),
                        },
                        now,
                    )
                    .await?
            }
        };
        if channel.target != expected {
            return Err(RuntimeAdminError::Changed {
                current: channel.target,
            });
        }
        let settings = all_at_once(follow_newest, &channel.settings);
        let channel = if channel.settings == settings {
            channel
        } else {
            self.channels
                .update_settings(&channel.name, &channel.settings, &settings, now)
                .await?
        };
        let channel = if channel.target.as_ref() == Some(&version) && channel.candidate.is_none() {
            channel
        } else {
            match self
                .channels
                .set_target(&channel.name, expected.as_ref(), &version, now)
                .await
            {
                Ok(channel) => channel,
                Err(ReleaseChannelError::Changed(_)) => {
                    return Err(RuntimeAdminError::Changed {
                        current: self
                            .channels
                            .get(&channel.name)
                            .await?
                            .and_then(|now| now.target),
                    });
                }
                Err(error) => return Err(error.into()),
            }
        };
        Ok(DesiredRuntime::of(channel))
    }
}
