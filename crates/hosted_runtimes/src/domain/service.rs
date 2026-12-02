//! The team-facing computer service: buy, list, power, retry and release.
//! Computers are free; buying one is for paying teams only ([`PaidPlan`]).

use macro_user_id::user_id::MacroUserIdStr;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::domain::ids::ComputerId;
use crate::domain::lifecycle::{Event, Rejected};
use crate::domain::models::{
    Computer, ComputerName, ComputerRecord, ComputerStatus, FleetUnavailable, HostAllocation,
    InvalidComputerName, PurchaseOffers, Reservation, SizeOffer,
};
use crate::domain::ports::{Applied, ComputerRepo, FleetAttachmentSource, PaidPlan, PaidPlanError};
use crate::domain::runtime_update::RuntimeUpdates;
use crate::domain::size::{CatalogEntry, ComputerSize};

mod agent_invites;
pub use agent_invites::MAX_AGENT_ATTEMPTS;
mod purchase;
pub use purchase::{CONFIRM_DELAY, RESERVATION_TTL};
mod team_release;
mod usage;
pub use team_release::TeamComputerRelease;

#[cfg(test)]
pub(crate) mod test;

/// Errors from the computer service.
#[derive(Debug, thiserror::Error)]
pub enum ComputerError {
    /// No fleet operator is currently attached.
    #[error(transparent)]
    FleetUnavailable(#[from] FleetUnavailable),
    /// No computer exists for this team and identity.
    #[error("computer not found")]
    NotFound,
    /// The purchase is reserved; the computer does not exist yet.
    #[error("this computer is still being made")]
    NotPurchased,
    /// The caller is outside the computer rollout.
    #[error("Macro computers are not enabled for this user")]
    RolloutDisabled,
    /// No host has enough sale capacity for this size.
    #[error("No capacity for {} right now", .0.label())]
    SoldOut(ComputerSize),
    /// The catalog does not offer this size.
    #[error("size is not offered")]
    SizeNotOffered,
    /// The display name is empty or too long.
    #[error(transparent)]
    InvalidName(#[from] InvalidComputerName),
    /// The purchase key belongs to another team's or another size's purchase.
    #[error("this purchase key was used for a different purchase")]
    PurchaseKeyConflict,
    /// Stored data requires operator repair.
    #[error("computer needs attention; contact support")]
    NeedsAttention,
    /// The lifecycle refused the request in the computer's current state.
    #[error(transparent)]
    Rejected(#[from] Rejected),
    /// The request could not be read (an invalid principal or identifier).
    #[error("{0}")]
    BadRequest(String),
    /// Confirmation does not match the computer name.
    #[error("type the computer's name to release it")]
    ConfirmationMismatch,
    /// The team may not buy a computer, or its plan could not be read.
    #[error(transparent)]
    PaidPlan(#[from] PaidPlanError),
    /// An adapter operation failed.
    #[error("internal computer error: {0:?}")]
    Internal(rootcause::Report),
}

impl ComputerError {
    /// True when storage could not be reached at all
    /// ([`crate::domain::ports::StorageUnavailable`]): the work is retried on
    /// the next pass, not counted as a failed attempt or logged as an error.
    pub fn is_storage_unavailable(&self) -> bool {
        let Self::Internal(report) = self else {
            return false;
        };
        report.iter_reports().any(|node| {
            node.downcast_current_context::<crate::domain::ports::StorageUnavailable>()
                .is_some()
                || std::iter::successors(node.current_context_error_source(), |error| {
                    error.source()
                })
                .any(|error| error.is::<crate::domain::ports::StorageUnavailable>())
        })
    }
}

impl From<rootcause::Report> for ComputerError {
    fn from(report: rootcause::Report) -> Self {
        Self::Internal(report)
    }
}

/// A listed size with whether any host can sell it now.
fn size_offer(entry: &CatalogEntry, hosts: &[HostAllocation]) -> SizeOffer {
    let units = entry.resources.units();
    SizeOffer {
        size: entry.size,
        vcpus: entry.resources.vcpus.get(),
        memory_gb: entry.resources.memory_gib.get(),
        disk_gb: entry.resources.disk_gib.get(),
        sold_out: !hosts.iter().any(|host| host.sells(units)),
    }
}

pub(crate) fn internal<Err: std::error::Error + Send + Sync + 'static>(
    error: Err,
) -> ComputerError {
    ComputerError::Internal(rootcause::Report::new(error).into_dynamic())
}

/// Clock seam so tests control time.
pub trait Clock: Send + Sync + 'static {
    /// Return the current time.
    fn now(&self) -> DateTime<Utc>;
}

/// The wall clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// Buy, read and manage a team's computers.
///
/// Callers authorize first: team routes require an admin receipt for writes
/// and a member receipt for reads, and pass the receipt's team id here.
pub struct ComputerService<Repo, Plan, Time, Attachment> {
    rollout: crate::domain::rollout::ComputerRollout,
    catalog: Vec<crate::domain::size::CatalogEntry>,
    repo: Repo,
    plan: Plan,
    clock: Time,
    attachment: Attachment,
}

impl<Repo, Plan, Time, Attachment> ComputerService<Repo, Plan, Time, Attachment>
where
    Repo: ComputerRepo,
    Plan: PaidPlan,
    Time: Clock,
    Attachment: FleetAttachmentSource,
{
    /// Compose the repository, the paid-plan check, clock and attachment source.
    pub fn new(repo: Repo, plan: Plan, clock: Time, attachment: Attachment) -> Self {
        Self {
            rollout: Default::default(),
            catalog: crate::domain::size::current_catalog(),
            repo,
            plan,
            clock,
            attachment,
        }
    }
    /// Fleet attachment gate that HTTP-facing use cases run first.
    ///
    /// Callers outside this crate, including `team_agents` discovery, use this
    /// before any repository read. Detached fleets return
    /// [`ComputerError::FleetUnavailable`]; source failures return
    /// [`ComputerError::Internal`].
    pub async fn require_attached(&self) -> Result<(), ComputerError> {
        self.attachment
            .attachment(self.clock.now())
            .await
            .map_err(internal)?
            .require_attached()?;
        Ok(())
    }

    /// An agent teammate's computer status for the team roster, with the
    /// fleet's current availability. Unlike `status`, a detached fleet is not
    /// refused: the roster still shows the durable state.
    #[tracing::instrument(skip(self), err)]
    pub async fn status_for_roster(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
    ) -> Result<crate::domain::models::RosterStatus, ComputerError> {
        let attachment = self
            .attachment
            .attachment(self.clock.now())
            .await
            .map_err(internal)?;
        let record = self.team_record(team_id, computer_id).await?;
        let awaiting_agent = record
            .healthy()
            .is_some_and(|computer| computer.state.awaiting_agent);
        Ok(crate::domain::models::RosterStatus {
            status: self.status_of(&record).await?,
            attachment,
            awaiting_agent,
        })
    }

    /// Release an agent teammate's computer when the agent is removed: the
    /// lifecycle's normal release, without fleet access or name confirmation.
    #[tracing::instrument(skip(self), err)]
    pub async fn request_release(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
    ) -> Result<ComputerStatus, ComputerError> {
        self.apply_for_team(team_id, computer_id, Event::ReleaseNow)
            .await
    }

    /// Configure the fail-closed rollout at the composition root.
    pub fn with_rollout(mut self, rollout: crate::domain::rollout::ComputerRollout) -> Self {
        self.rollout = rollout;
        self
    }

    /// Whether the caller sees and may buy computers: the check purchases
    /// and offers make, so the web follows the same rollout (flag and dev
    /// allowlist).
    pub async fn rollout_enabled(&self, user_id: &MacroUserIdStr<'static>) -> bool {
        self.rollout.enabled(user_id).await
    }

    /// Refuse a buyer the computers rollout doesn't include, before anything
    /// is reserved: callers that create other things for a purchase (an agent
    /// teammate's account) ask first, so a refusal leaves nothing to undo.
    pub async fn require_rollout(
        &self,
        user_id: &MacroUserIdStr<'static>,
    ) -> Result<(), ComputerError> {
        if !self.rollout.enabled(user_id).await {
            return Err(ComputerError::RolloutDisabled);
        }
        Ok(())
    }

    /// Select the purchase catalog at the composition root.
    pub fn with_catalog(mut self, catalog: Vec<crate::domain::size::CatalogEntry>) -> Self {
        self.catalog = catalog;
        self
    }

    /// The purchase catalog selected at composition.
    pub fn catalog(&self) -> &[crate::domain::size::CatalogEntry] {
        &self.catalog
    }

    /// The configured offer for a size, or an error when that size is not offered.
    pub fn size_spec(
        &self,
        size: ComputerSize,
    ) -> Result<&crate::domain::size::CatalogEntry, ComputerError> {
        self.catalog
            .iter()
            .find(|entry| entry.size == size)
            .ok_or(ComputerError::SizeNotOffered)
    }

    /// Every size some host can run awake, with whether it can be bought
    /// now. A size too large for every host is left out rather than sold
    /// out: waiting for capacity would never make it available. Refused for
    /// a team that may not buy ([`PaidPlan`]).
    #[tracing::instrument(skip(self, user_id), fields(sizes = tracing::field::Empty), err)]
    pub async fn purchase_offers(
        &self,
        team_id: Uuid,
        user_id: MacroUserIdStr<'static>,
    ) -> Result<PurchaseOffers, ComputerError> {
        self.require_rollout(&user_id).await?;
        self.require_attached().await?;
        self.plan.require_paid_plan(team_id).await?;
        let hosts = self.repo.allocation().await.map_err(internal)?;
        let sizes: Vec<SizeOffer> = self
            .listed_sizes(&hosts)
            .into_iter()
            .map(|entry| size_offer(entry, &hosts))
            .collect();
        tracing::Span::current().record("sizes", sizes.len());
        Ok(PurchaseOffers { sizes })
    }

    /// The catalog sizes some host can run awake.
    fn listed_sizes(&self, hosts: &[HostAllocation]) -> Vec<&CatalogEntry> {
        self.catalog
            .iter()
            .filter(|entry| {
                let units = entry.resources.units();
                hosts.iter().any(|host| host.runs(units))
            })
            .collect()
    }

    /// One of the team's computers, or its purchase while it is being
    /// confirmed. Tests read single computers through it; no route does.
    #[cfg(test)]
    pub(crate) async fn status(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
    ) -> Result<ComputerStatus, ComputerError> {
        self.require_attached().await?;
        match self.team_record(team_id, computer_id).await {
            Ok(record) => self.status_of(&record).await,
            Err(ComputerError::NotPurchased) => Ok(self
                .team_reservation(team_id, computer_id)
                .await?
                .ok_or(ComputerError::NotFound)?
                .status()),
            Err(error) => Err(error),
        }
    }

    /// The team's computers and purchases being confirmed, oldest first. Not
    /// gated on an attached fleet: every team member's Settings lists them,
    /// and a team without any must see an empty list rather than an outage.
    #[tracing::instrument(skip(self), err)]
    pub async fn list(&self, team_id: Uuid) -> Result<Vec<ComputerStatus>, ComputerError> {
        let computers = self.repo.list_for_team(team_id).await.map_err(internal)?;
        let reservations = self
            .repo
            .team_reservations(team_id)
            .await
            .map_err(internal)?;
        let ids: Vec<ComputerId> = computers.iter().map(ComputerRecord::id).collect();
        let counts = self.repo.agent_counts(&ids).await.map_err(internal)?;
        let now = self.clock.now();
        let mut statuses: Vec<ComputerStatus> = computers
            .iter()
            .map(|computer| computer.status(counts.get(&computer.id()).copied().unwrap_or(0), now))
            .chain(reservations.iter().map(Reservation::status))
            .collect();
        statuses.sort_by_key(|status| status.created_at);
        Ok(statuses)
    }

    /// Apply the team-requested power state.
    #[tracing::instrument(skip(self), err)]
    pub async fn set_power(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
        on: bool,
    ) -> Result<ComputerStatus, ComputerError> {
        self.require_attached().await?;
        let event = if on { Event::PowerOn } else { Event::PowerOff };
        self.apply_for_team(team_id, computer_id, event).await
    }

    /// The agent teammate the computer runs reported itself online, which
    /// ends its first start and its setup: the teammate flow set it up, so
    /// it never offers the person's guided setup. Not gated on an attached
    /// fleet: it changes only the computer's record. Telling it again
    /// changes nothing. The first report after a runtime update's restart
    /// also ends that update's downtime.
    #[tracing::instrument(skip(self), err)]
    pub async fn agent_online(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
    ) -> Result<(), ComputerError>
    where
        Repo: RuntimeUpdates,
    {
        self.team_computer(team_id, computer_id).await?;
        self.apply(computer_id, Event::AgentOnline).await?;
        self.repo
            .complete_setup(computer_id, self.clock.now())
            .await
            .map_err(internal)?
            .ok_or(ComputerError::NotFound)?;
        self.end_runtime_update_downtime(computer_id).await;
        Ok(())
    }

    /// Best effort: a stamp that cannot be written loses only timing.
    async fn end_runtime_update_downtime(&self, computer_id: ComputerId)
    where
        Repo: RuntimeUpdates,
    {
        let downtime = match self
            .repo
            .runtime_update_back_online(computer_id, self.clock.now())
            .await
        {
            Ok(Some(downtime)) => downtime,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(
                    computer_id = %computer_id,
                    error = ?error,
                    "could not stamp a runtime update's online report"
                );
                return;
            }
        };
        let span = tracing::info_span!(
            "computer.runtime_update.back_online",
            computer_id = %computer_id,
            update_id = %downtime.id,
            from_version = downtime.from_version.as_deref(),
            to_version = %downtime.to_version,
            outcome = downtime.outcome.as_ref().map(|outcome| outcome.as_ref()),
            unavailable_ms = downtime.unavailable().map(|unavailable| unavailable.num_milliseconds()),
            offline_ms = downtime.offline().num_milliseconds(),
        );
        span.in_scope(|| tracing::info!("agent back online after a runtime update"));
    }

    /// Retry a computer that gave up restarting.
    #[tracing::instrument(skip(self), err)]
    pub async fn retry(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
    ) -> Result<ComputerStatus, ComputerError> {
        self.require_attached().await?;
        self.apply_for_team(team_id, computer_id, Event::TeamRetry)
            .await
    }

    /// Record that the team finished the guided setup after buying the
    /// computer. Idempotent: the first time is kept. Callers authorize the
    /// team's owner or an admin, who manage its Claude Code sign-in too.
    #[tracing::instrument(skip(self), err)]
    pub async fn complete_setup(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
    ) -> Result<ComputerStatus, ComputerError> {
        self.require_attached().await?;
        self.team_computer(team_id, computer_id).await?;

        let computer = self
            .repo
            .complete_setup(computer_id, self.clock.now())
            .await
            .map_err(internal)?
            .ok_or(ComputerError::NotFound)?;
        self.status_of(&computer).await
    }

    /// Destroy the computer now. The caller confirms by typing the
    /// computer's name.
    #[tracing::instrument(skip(self, confirm_name), err)]
    pub async fn release_now(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
        confirm_name: &str,
    ) -> Result<ComputerStatus, ComputerError> {
        self.require_attached().await?;
        let computer = self.team_computer(team_id, computer_id).await?;
        if confirm_name.trim() != computer.name.as_str() {
            return Err(ComputerError::ConfirmationMismatch);
        }
        self.apply_for_team(team_id, computer_id, Event::ReleaseNow)
            .await
    }

    /// A computer's status, with the agents bound to its harness counted.
    async fn status_of(&self, record: &ComputerRecord) -> Result<ComputerStatus, ComputerError> {
        let counts = self
            .repo
            .agent_counts(&[record.id()])
            .await
            .map_err(internal)?;
        Ok(record.status(
            counts.get(&record.id()).copied().unwrap_or(0),
            self.clock.now(),
        ))
    }

    async fn team_reservation(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
    ) -> Result<Option<Reservation>, ComputerError> {
        Ok(self
            .repo
            .reservation(computer_id)
            .await
            .map_err(internal)?
            .filter(|reservation| reservation.team_id == team_id))
    }

    /// The team's computer record; a purchase still being confirmed is
    /// [`ComputerError::NotPurchased`].
    async fn team_record(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
    ) -> Result<ComputerRecord, ComputerError> {
        if let Some(record) = self
            .repo
            .get(computer_id)
            .await
            .map_err(internal)?
            .filter(|computer| computer.team_id() == team_id)
        {
            return Ok(record);
        }
        match self.team_reservation(team_id, computer_id).await? {
            Some(_) => Err(ComputerError::NotPurchased),
            None => Err(ComputerError::NotFound),
        }
    }

    async fn team_computer(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
    ) -> Result<Computer, ComputerError> {
        self.team_record(team_id, computer_id)
            .await?
            .into_healthy()
            .map_err(|_| ComputerError::NeedsAttention)
    }

    /// Apply a request to one of the team's computers; the lifecycle decides
    /// whether it applies.
    async fn apply_for_team(
        &self,
        team_id: Uuid,
        computer_id: ComputerId,
        event: Event,
    ) -> Result<ComputerStatus, ComputerError> {
        self.team_computer(team_id, computer_id).await?;
        let computer = self.apply(computer_id, event).await?;
        self.status_of(&computer.into()).await
    }

    /// Apply an event, mapping a lifecycle rejection to its typed error.
    async fn apply(
        &self,
        computer_id: ComputerId,
        event: Event,
    ) -> Result<Computer, ComputerError> {
        match self
            .repo
            .apply(computer_id, event, self.clock.now())
            .await
            .map_err(internal)?
            .ok_or(ComputerError::NotFound)?
        {
            Applied::Changed(computer) => Ok(*computer),
            Applied::Rejected(rejected) => Err(rejected.into()),
        }
    }
}

fn computer_name(name: Option<&str>) -> Result<ComputerName, ComputerError> {
    const DEFAULT_NAME: &str = "Macro computer";
    Ok(ComputerName::try_new(name.unwrap_or(DEFAULT_NAME))?)
}
