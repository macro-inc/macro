//! The control plane: carries out fleet effects, fires timers, reconciles
//! the fleet with the rows and turns macrod presence into lifecycle events. Runs in agent_harness_service, next to the fleet.

use harness_id::HarnessId;

use std::collections::HashMap;

use chrono::{DateTime, Duration, Utc};

use crate::domain::claude_sign_in::{self, ClaudeSignInNotices, ClaudeSignInPass, ClaudeSignIns};
use crate::domain::enrollment::{Enrollment, EnrollmentGeneration, EnrollmentIssueError};
use crate::domain::guest::command::{self, GuestCommandRetention};
use crate::domain::ids::{ComputerId, PairingId};
use crate::domain::lifecycle::{
    Backoff, DAEMON_GRACE, Effect, EffectWorker, Event, Failure, HostId, Phase, TimerKind, backoff,
};
use crate::domain::models::HostRecord;
use crate::domain::models::{Computer, ComputerRecord, ComputerStatus};
use crate::domain::ports::{
    Applied, ComputerRepo, DefaultAgent, Fleet, FleetEnrollment, FleetError, FleetHandle,
    FleetInstance, Fleets, Harnesses, HostScope, InstanceStatus, PendingEffect, SetupNotice,
    SetupNotices,
};
use crate::domain::service::{Clock, ComputerError};

mod agent_redelivery;
mod computer_admin;
mod effects;
mod goldens;
pub use goldens::{GoldenVerdict, GoldensPass, GoldensPrune, KeptImages, KeptReason};
mod hosts;
mod image_upgrade;
pub use image_upgrade::start_image_upgrade;
pub mod image_convergence;
pub use image_convergence::ImageConvergence;
mod moves;
mod release_rollout;
pub use release_rollout::ReleaseRollout;
mod relief;
#[cfg(feature = "outbound")]
mod runtime_update;
#[cfg(test)]
mod test;

pub use relief::{AgentWake, DispatchWake, Wake};

/// A fleet effect is retried this many times before the computer fails.
pub const MAX_EFFECT_ATTEMPTS: u32 = 5;
/// Retries of a failed fleet effect: 10 s doubling to 10 min.
pub const FLEET_EFFECT_BACKOFF: Backoff = Backoff {
    first: std::time::Duration::from_secs(10),
    max: std::time::Duration::from_secs(10 * 60),
};
/// Retries of host registration: 10 s doubling to 1 min.
pub const HOST_REGISTRATION_BACKOFF: Backoff = Backoff {
    first: std::time::Duration::from_secs(10),
    max: std::time::Duration::from_secs(60),
};
/// How soon a fleet effect of a computer held by a move is tried again.
pub const MOVE_HOLD_RETRY: Duration = Duration::seconds(10);
/// Minimum guest age before orphan deletion, to avoid racing creation.
pub const ORPHAN_GRACE: Duration = Duration::minutes(10);
const EFFECT_BATCH: u32 = 16;
const TIMER_BATCH: u32 = 64;
/// How long a leased effect stays hidden from other workers.
const EFFECT_LEASE: Duration = Duration::minutes(10);
/// Includes lease acquisition, fleet I/O and persistence; less than the lease.
const EFFECT_DEADLINE: std::time::Duration = std::time::Duration::from_secs(8 * 60);
/// Bound composite fleet calls below both the batch deadline and the lease.
const FLEET_CALL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(7 * 60);
/// Shutdown waits for the active effect before cancelling it and returning its lease.
const EFFECT_DRAIN: std::time::Duration = std::time::Duration::from_secs(30);

fn internal<Err: std::error::Error + Send + Sync + 'static>(error: Err) -> ComputerError {
    ComputerError::Internal(rootcause::Report::new(error).into_dynamic())
}

/// Drives every host's computers through [`Fleets`]: each host row it
/// drives (every Firecracker host), or the local home host its environment
/// configures, which registers itself.
pub struct ComputerOperator<Repo, Machines, Registry, Time, SetupNotifier> {
    repo: Repo,
    fleet: Machines,
    harnesses: Registry,
    notices: SetupNotifier,
    clock: Time,
    deployment: std::sync::Arc<dyn crate::domain::enrollment::DeploymentSource>,
    host: tokio::sync::Mutex<HostReadiness>,
    relief: relief::Relief,
    /// This replica, as the holder of the image upgrade lease.
    upgrade_holder: uuid::Uuid,
    /// Hosts this replica asked to stage each upgrade's image.
    staging_requested: std::sync::Mutex<
        std::collections::HashSet<(crate::domain::image_upgrade::UpgradeId, HostId)>,
    >,
    /// Hosts this replica asked to build each upgrade's goldens.
    goldens_requested: std::sync::Mutex<
        std::collections::HashSet<(crate::domain::image_upgrade::UpgradeId, HostId)>,
    >,
    /// The images new computers are created from, whose goldens the
    /// goldens pass keeps ready on every admitting Firecracker host.
    images: std::sync::Arc<dyn crate::domain::image::NewComputerImages>,
    /// Goldens the goldens pass last found failed, so it logs a failure
    /// when it starts and when it clears, not on every pass.
    failed_goldens: std::sync::Mutex<std::collections::HashSet<goldens::GoldenKey>>,
}

#[derive(Default)]
struct HostReadiness {
    id: Option<HostId>,
    retry_at: Option<DateTime<Utc>>,
    failures: u8,
}

impl<Repo, Machines, Registry, Time, SetupNotifier>
    ComputerOperator<Repo, Machines, Registry, Time, SetupNotifier>
where
    Repo: ComputerRepo
        + crate::domain::agent::ComputerAgents
        + crate::domain::ports::OvercommitRepo
        + crate::domain::moves::ComputerMoves,
    Machines: Fleets,
    Registry: Harnesses,
    Time: Clock,
    SetupNotifier: SetupNotices,
{
    /// Build the operator; unavailable host discovery is retried by its passes.
    #[tracing::instrument(skip_all, err)]
    pub async fn start(
        repo: Repo,
        fleet: Machines,
        harnesses: Registry,
        notices: SetupNotifier,
        clock: Time,
        deployment: std::sync::Arc<dyn crate::domain::enrollment::DeploymentSource>,
        images: std::sync::Arc<dyn crate::domain::image::NewComputerImages>,
    ) -> Result<Self, ComputerError> {
        let operator = Self {
            repo,
            fleet,
            harnesses,
            notices,
            clock,
            deployment,
            host: tokio::sync::Mutex::new(HostReadiness::default()),
            relief: relief::Relief::default(),
            upgrade_holder: uuid::Uuid::now_v7(),
            staging_requested: std::sync::Mutex::default(),
            goldens_requested: std::sync::Mutex::default(),
            images,
            failed_goldens: std::sync::Mutex::default(),
        };
        // Fleet connectivity is independent of the harness's other routes.
        // Keep the operator so its periodic passes can recover registration.
        let _ = operator.home_host().await;
        Ok(operator)
    }

    /// The same operator with other images for new computers.
    #[cfg(test)]
    pub(crate) fn with_new_computer_images(
        mut self,
        images: std::sync::Arc<dyn crate::domain::image::NewComputerImages>,
    ) -> Self {
        self.images = images;
        self
    }

    /// Fire due timers; returns how many were due. A timer whose computer
    /// can't be read stays due for the next pass: never fired as if the
    /// computer had no instance, which reads a database blip as macrod gone.
    pub async fn fire_timers(&self) -> Result<usize, ComputerError> {
        let hosts = self.driven_hosts().await?;
        let now = self.clock.now();
        let due = self
            .repo
            .due_timers(HostScope::Only(hosts), now, TIMER_BATCH)
            .await
            .map_err(internal)?;
        let count = due.len();
        for timer in due {
            let computer_id = timer.computer_id;
            let computer = match self.repo.get(computer_id).await {
                Ok(record) => record.and_then(|record| record.into_healthy().ok()),
                Err(error) => {
                    tracing::warn!(
                        computer_id = %computer_id,
                        kind = timer.kind.as_ref(),
                        error = ?error,
                        "could not read a due timer's computer; it fires next pass"
                    );
                    continue;
                }
            };
            let instance_status = match (&computer, timer.kind) {
                (Some(computer), TimerKind::DaemonMissing) => {
                    let fleet = self.fleet_for(computer.host).await?;
                    fleet
                        .instances()
                        .await
                        .map_err(internal)?
                        .into_iter()
                        .find(|instance| {
                            instance.computer_id == computer_id
                                && &instance.control_plane_id == fleet.control_plane_id()
                        })
                        .map(|instance| instance.status)
                }
                _ => None,
            };
            use tracing::Instrument;
            let span = tracing::info_span!("computer.timer", computer_id = %computer_id, kind = timer.kind.as_ref());
            if let Some(computer) = &computer {
                super::telemetry::adopt(&span, &computer.state);
            }
            self.repo
                .fire_timer(timer, instance_status, now)
                .instrument(span)
                .await
                .inspect_err(|error| tracing::warn!(computer_id = %computer_id, error = ?error, "timer failed"))
                .ok();
        }
        Ok(count)
    }

    /// Tell signers and team admins about Claude sign-ins running out; see
    /// [`claude_sign_in`](crate::domain::claude_sign_in).
    pub async fn notify_claude_sign_ins<SignIns, Notices>(
        &self,
        sign_ins: &SignIns,
        notices: &Notices,
    ) -> Result<ClaudeSignInPass, ComputerError>
    where
        SignIns: ClaudeSignIns,
        Notices: ClaudeSignInNotices,
    {
        claude_sign_in::notify_due(self.clock.now(), sign_ins, notices)
            .await
            .map_err(internal)
    }

    /// Expire teammate guest commands that will get no outcome, and delete
    /// those past their retention; see [`command::prune`].
    pub async fn prune_guest_commands<Store: GuestCommandRetention>(
        &self,
        store: &Store,
    ) -> Result<command::Pruned, ComputerError> {
        command::prune(store, self.clock.now())
            .await
            .map_err(internal)
    }

    /// Every awake computer that has a harness, as `(harness, computer)`.
    pub async fn awake_computers(&self) -> Result<Vec<(HarnessId, ComputerId)>, ComputerError> {
        self.repo.awake_computers().await.map_err(internal)
    }

    /// The awake computers whose Claude sign-in state the control plane
    /// refreshes: a person's, as an agent teammate's runs no harnessd.
    pub async fn awake_person_computers(
        &self,
    ) -> Result<Vec<(HarnessId, ComputerId)>, ComputerError> {
        self.repo.awake_person_computers().await.map_err(internal)
    }

    /// The computer `harness_id` runs on, if any.
    async fn computer_of(
        &self,
        harness_id: HarnessId,
    ) -> Result<Option<ComputerId>, ComputerError> {
        self.harnesses
            .computer_for(harness_id)
            .await
            .map_err(internal)
    }

    /// Where the computer `harness_id` runs on stands in its setup; `None`
    /// when it is not a computer's.
    pub async fn computer_setup(
        &self,
        harness_id: HarnessId,
    ) -> Result<Option<ComputerSetup>, ComputerError> {
        let Some(computer_id) = self.computer_of(harness_id).await? else {
            return Ok(None);
        };
        if self
            .repo
            .agent_of(computer_id)
            .await
            .map_err(internal)?
            .is_some()
        {
            return Ok(Some(ComputerSetup::AgentTeammate));
        }
        let completed = self
            .computer(computer_id)
            .await?
            .setup_completed_at
            .is_some();
        Ok(Some(if completed {
            ComputerSetup::Completed
        } else {
            ComputerSetup::Unfinished
        }))
    }

    /// macrod connected on `harness_id`: whether it is a person's computer,
    /// and whether connecting bound the computer's first agent to it. An
    /// agent teammate's computer runs no macrod: its presence is the guest
    /// daemon's socket ([`Self::guest_connected`]), so a macrod there changes
    /// nothing.
    #[tracing::instrument(skip(self), err)]
    pub async fn macrod_connected(
        &self,
        harness_id: HarnessId,
    ) -> Result<MacrodConnected, ComputerError> {
        self.relief.macrod_connected(harness_id);
        let Some(computer_id) = self.computer_of(harness_id).await? else {
            return Ok(MacrodConnected::NotAComputer);
        };
        let computer = self.computer(computer_id).await?;
        use tracing::Instrument;
        let span = tracing::info_span!("computer.macrod.connected", computer_id = %computer.id, team_id = %computer.team_id, first = computer.enrolled_at.is_none());
        super::telemetry::adopt(&span, &computer.state);
        self.record_macrod_connected(harness_id, computer)
            .instrument(span)
            .await
    }

    async fn record_macrod_connected(
        &self,
        harness_id: HarnessId,
        computer: Computer,
    ) -> Result<MacrodConnected, ComputerError> {
        if self.is_agent_computer(computer.id).await? {
            tracing::warn!(computer_id = %computer.id, "macrod connected on an agent teammate's computer; its presence is the guest daemon");
            return Ok(MacrodConnected::Computer);
        }
        let now = self.clock.now();
        self.repo
            .set_harness(computer.id, harness_id)
            .await
            .map_err(internal)?;
        let first = self
            .record_connected(&computer, Event::MacrodConnected, now)
            .await?;
        let mut connected = MacrodConnected::Computer;
        // A convenience: the span records a failure, and setup carries on.
        if first
            && let Ok(DefaultAgent::Created { .. }) =
                self.create_default_agent(&computer, harness_id).await
        {
            connected = MacrodConnected::AgentBound;
        }
        Ok(connected)
    }

    /// The teammate guest daemon's socket on `computer_id` was admitted:
    /// the presence of an agent teammate's computer, as macrod's connection
    /// is a person's.
    #[tracing::instrument(skip(self), err)]
    pub async fn guest_connected(&self, computer_id: ComputerId) -> Result<(), ComputerError> {
        let computer = self.computer(computer_id).await?;
        use tracing::Instrument;
        let span = tracing::info_span!("computer.guest.connected", computer_id = %computer.id, team_id = %computer.team_id, first = computer.enrolled_at.is_none());
        super::telemetry::adopt(&span, &computer.state);
        self.record_connected(&computer, Event::GuestConnected, self.clock.now())
            .instrument(span)
            .await
            .map(|_| ())
    }

    /// `computer_id`'s guest installed `installed` as its first runtime,
    /// before its agent first started: record it as what the computer runs,
    /// so the release rollout doesn't send it the same bundle again.
    /// Whether it was recorded (not when the computer already records one).
    #[tracing::instrument(
        name = "computer.guest.first_runtime_recorded",
        skip_all,
        fields(
            computer_id = %computer_id,
            bundle = %installed.bundle.commit,
            release = installed.release.as_ref().map(tracing::field::display),
            recorded = tracing::field::Empty,
        ),
        err
    )]
    pub async fn record_first_runtime(
        &self,
        computer_id: ComputerId,
        installed: &crate::domain::runtime_update::RunningRuntime,
    ) -> Result<bool, ComputerError> {
        let recorded = self
            .repo
            .record_first_runtime(computer_id, installed)
            .await
            .map_err(internal)?;
        tracing::Span::current().record("recorded", recorded);
        Ok(recorded)
    }

    /// Apply a connection `event`, mark the computer enrolled and remove its
    /// one-time enrollment; whether this was its first connection.
    async fn record_connected(
        &self,
        computer: &Computer,
        event: Event,
        now: DateTime<Utc>,
    ) -> Result<bool, ComputerError> {
        self.repo
            .mark_enrolled(computer.id, now)
            .await
            .map_err(internal)?;
        self.repo
            .apply(computer.id, event, now)
            .await
            .map_err(internal)?;
        let first = computer.enrolled_at.is_none();
        if first {
            super::telemetry::provisioned(
                (now - computer.created_at).num_milliseconds() as f64 / 1000.0,
            );
        }
        // The enrollment's secret is used, so the copy is useless; remove it anyway.
        let fleet = self.fleet_for(computer.host).await?;
        fleet
            .clear_enrollment(computer.id)
            .await
            .inspect_err(|error| tracing::warn!(computer_id = %computer.id, error = ?error, "could not clear enrollment"))
            .ok();
        Ok(first)
    }

    async fn is_agent_computer(&self, computer_id: ComputerId) -> Result<bool, ComputerError> {
        Ok(self
            .repo
            .agent_of(computer_id)
            .await
            .map_err(internal)?
            .is_some())
    }

    /// Give the team its first agent on a computer that just became ready.
    /// Only the first connection asks, so an agent the team deleted or moved
    /// is never recreated. An agent teammate's computer gets none: it runs
    /// no macrod.
    #[tracing::instrument(
        name = "computer.default_agent",
        skip_all,
        fields(computer_id = %computer.id, team_id = %computer.team_id, harness_id = %harness_id, outcome = tracing::field::Empty),
        err
    )]
    async fn create_default_agent(
        &self,
        computer: &Computer,
        harness_id: HarnessId,
    ) -> Result<DefaultAgent, ComputerError> {
        let outcome = self
            .harnesses
            .create_default_agent(computer, harness_id)
            .await
            .map_err(internal)?;
        if let DefaultAgent::Created { agent_id } = outcome {
            self.repo
                .set_default_agent(computer.id, agent_id)
                .await
                .map_err(internal)?;
        }
        let name: &'static str = outcome.into();
        tracing::Span::current().record("outcome", name);
        Ok(outcome)
    }

    /// Record a lost macrod connection for a person's computer harness.
    #[tracing::instrument(skip(self), err)]
    pub async fn macrod_disconnected(&self, harness_id: HarnessId) -> Result<(), ComputerError> {
        let Some(computer_id) = self.computer_of(harness_id).await? else {
            return Ok(());
        };
        if self.is_agent_computer(computer_id).await? {
            return Ok(());
        }
        self.repo
            .apply(computer_id, Event::MacrodDisconnected, self.clock.now())
            .await
            .map_err(internal)?;
        Ok(())
    }

    /// Record that the guest daemon's socket on `computer_id` closed.
    #[tracing::instrument(skip(self), err)]
    pub async fn guest_disconnected(&self, computer_id: ComputerId) -> Result<(), ComputerError> {
        self.repo
            .apply(computer_id, Event::GuestDisconnected, self.clock.now())
            .await
            .map_err(internal)?;
        Ok(())
    }

    /// An operator's retry of a computer that gave up: what the team's Retry
    /// does, except that it is not the team's, so giving up again pages.
    /// The lifecycle refuses a computer that has not given up.
    #[tracing::instrument(name = "computer.operator_retry", skip(self), fields(%computer_id), err)]
    pub async fn retry(&self, computer_id: ComputerId) -> Result<ComputerStatus, ComputerError> {
        self.computer(computer_id).await?;

        let now = self.clock.now();
        let applied = self
            .repo
            .apply(computer_id, Event::OperatorRetry, now)
            .await
            .map_err(internal)?
            .ok_or(ComputerError::NotFound)?;
        let computer = match applied {
            Applied::Changed(computer) => *computer,
            Applied::Rejected(rejected) => return Err(rejected.into()),
        };

        let counts = self
            .repo
            .agent_counts(&[computer_id])
            .await
            .map_err(internal)?;
        Ok(computer.status(counts.get(&computer_id).copied().unwrap_or(0), now))
    }

    async fn computer(&self, computer_id: ComputerId) -> Result<Computer, ComputerError> {
        self.repo
            .get(computer_id)
            .await
            .map_err(internal)?
            .ok_or(ComputerError::NotFound)?
            .into_healthy()
            .map_err(|_| ComputerError::NeedsAttention)
    }
}

/// What macrod connecting on a harness did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacrodConnected {
    /// The harness is not a computer's.
    NotAComputer,
    /// A computer's macrod connected; the agents bound to it are unchanged.
    Computer,
    /// A computer's macrod connected and its first agent was bound to it.
    AgentBound,
}

/// Where a computer stands in its setup, as [`Operator::computer_setup`]
/// reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComputerSetup {
    /// An agent teammate's computer: the teammate flow sets it up, and the
    /// agent runs on Macro's model access, never a Claude sign-in.
    AgentTeammate,
    /// The team has not finished the guided setup yet.
    Unfinished,
    /// The team finished the guided setup.
    Completed,
}

impl MacrodConnected {
    /// Whether the harness is a computer's.
    #[must_use]
    pub fn is_computer(self) -> bool {
        !matches!(self, Self::NotAComputer)
    }
}
