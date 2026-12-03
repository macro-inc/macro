//! The team-facing computer service: buy, quote, read, power, retry, cancel,
//! restore and release. It runs where Stripe lives (authentication_service),
//! so it is also the one owner of computer billing: it confirms purchases,
//! carries out billing effects and decides what a subscription change means
//! for each computer ([`ComputerService::observe_subscription`]).

use macro_user_id::user_id::MacroUserIdStr;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::domain::ids::ComputerId;
use crate::domain::lifecycle::{Event, Rejected};
use crate::domain::models::{
    Computer, ComputerName, ComputerOffer, ComputerRecord, ComputerStatus, FleetUnavailable,
    HostAllocation, InvalidComputerName, PurchaseBilling, PurchaseOffer, PurchaseQuote, Quote,
    Reservation,
};
use crate::domain::ports::{
    Applied, Billing, BillingError, CompPolicy, ComputerRepo, FleetAttachmentSource, NoComps,
};
use crate::domain::runtime_update::RuntimeUpdates;
use crate::domain::size::ComputerSize;
use crate::domain::spec::CatalogEntry;

mod agent_invites;
pub use agent_invites::MAX_AGENT_ATTEMPTS;
mod billing;
pub use billing::{ObservedItem, SubscriptionObserved, SubscriptionStatus};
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
    /// The purchase is still being confirmed; the computer does not exist yet.
    #[error("this computer's purchase is still being confirmed")]
    NotPurchased,
    /// The caller is outside the computer rollout.
    #[error("Macro computers are not enabled for this user")]
    RolloutDisabled,
    /// No host has enough sale capacity for a computer.
    #[error("No capacity for a computer right now")]
    SoldOut,
    /// The display name is empty or too long.
    #[error(transparent)]
    InvalidName(#[from] InvalidComputerName),
    /// Comped purchases cannot carry subscription items.
    #[error("comped purchases cannot add subscription items")]
    CompedExtraItems,
    /// The purchase key belongs to another team's purchase.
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
    /// Subscription billing failed.
    #[error(transparent)]
    Billing(#[from] BillingError),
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

/// The computer with its price and whether any host can sell it now.
fn computer_offer(entry: &CatalogEntry, quote: Quote, hosts: &[HostAllocation]) -> ComputerOffer {
    let units = entry.resources.units();
    ComputerOffer {
        vcpus: entry.resources.vcpus.get(),
        memory_gb: entry.resources.memory_gib.get(),
        disk_gb: entry.resources.disk_gib.get(),
        quote,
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
pub struct ComputerService<Repo, Bill, Time, Attachment, Policy = NoComps> {
    rollout: crate::domain::rollout::ComputerRollout,
    comp_policy: Policy,
    offer: CatalogEntry,
    repo: Repo,
    billing: Bill,
    clock: Time,
    attachment: Attachment,
}

impl<Repo, Bill, Time, Attachment> ComputerService<Repo, Bill, Time, Attachment>
where
    Repo: ComputerRepo,
    Bill: Billing,
    Time: Clock,
    Attachment: FleetAttachmentSource,
{
    /// Compose the repository, billing provider, clock and attachment source.
    pub fn new(repo: Repo, billing: Bill, clock: Time, attachment: Attachment) -> Self {
        Self {
            rollout: Default::default(),
            comp_policy: NoComps,
            offer: crate::domain::spec::COMPUTER_SPEC.catalog_entry(),
            repo,
            billing,
            clock,
            attachment,
        }
    }

    /// Replace the default policy at the composition root.
    pub fn with_comp_policy<Policy: CompPolicy>(
        self,
        comp_policy: Policy,
    ) -> ComputerService<Repo, Bill, Time, Attachment, Policy> {
        ComputerService {
            rollout: self.rollout,
            repo: self.repo,
            billing: self.billing,
            clock: self.clock,
            attachment: self.attachment,
            comp_policy,
            offer: self.offer,
        }
    }
}

impl<
    Repo: ComputerRepo,
    Bill: Billing,
    Time: Clock,
    Attachment: FleetAttachmentSource,
    Policy: CompPolicy,
> ComputerService<Repo, Bill, Time, Attachment, Policy>
{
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
        let hibernated = record
            .healthy()
            .is_some_and(|computer| computer.hibernated_at.is_some());
        Ok(crate::domain::models::RosterStatus {
            status: self.status_of(&record).await?,
            attachment,
            awaiting_agent,
            hibernated,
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

    /// Sell `offer` instead of [`crate::domain::spec::COMPUTER_SPEC`]; tests
    /// use it to sell other resources.
    #[cfg(test)]
    pub(crate) fn with_offer(mut self, offer: CatalogEntry) -> Self {
        self.offer = offer;
        self
    }

    /// What every purchase buys.
    pub fn offer(&self) -> &CatalogEntry {
        &self.offer
    }

    /// Resolve complimentary eligibility on the server.
    #[tracing::instrument(skip(self), err)]
    async fn purchase_billing(&self, team_id: Uuid) -> Result<PurchaseBilling, ComputerError> {
        Ok(
            match self
                .comp_policy
                .comp_reason(team_id)
                .await
                .map_err(internal)?
            {
                Some(reason) => PurchaseBilling::Comped { reason },
                None => PurchaseBilling::Stripe,
            },
        )
    }

    /// The price of one computer for the team.
    #[tracing::instrument(skip(self, billing), err)]
    async fn quote(
        &self,
        team_id: Uuid,
        billing: &PurchaseBilling,
    ) -> Result<Quote, ComputerError> {
        self.require_attached().await?;
        if let PurchaseBilling::Stripe = billing {
            self.billing.require_paid_plan(team_id).await?;
        }
        let quote = self.billing.quote(team_id, ComputerSize::Standard).await;
        match billing {
            PurchaseBilling::Stripe => Ok(quote?),
            PurchaseBilling::Comped { .. } => {
                let mut quote = quote?;
                quote.amount = 0;
                Ok(quote)
            }
        }
    }

    /// The computer on sale, with its price and whether a host can sell one now.
    #[tracing::instrument(skip(self, user_id), err)]
    pub async fn offer_for(
        &self,
        team_id: Uuid,
        user_id: MacroUserIdStr<'static>,
    ) -> Result<ComputerOffer, ComputerError> {
        self.require_rollout(&user_id).await?;
        self.require_attached().await?;
        let hosts = self.repo.allocation().await.map_err(internal)?;
        let billing = self.purchase_billing(team_id).await?;
        let quote = self.quote(team_id, &billing).await?;
        Ok(computer_offer(&self.offer, quote, &hosts))
    }

    /// [`Self::offer_for`] for the buy dialog: also what buying it charges
    /// today, with the renewal date and the card charged, from one read of
    /// the team's billing.
    #[tracing::instrument(skip(self, user_id), fields(card = tracing::field::Empty), err)]
    pub async fn purchase_offer(
        &self,
        team_id: Uuid,
        user_id: MacroUserIdStr<'static>,
    ) -> Result<PurchaseOffer, ComputerError> {
        self.require_rollout(&user_id).await?;
        self.require_attached().await?;
        let hosts = self.repo.allocation().await.map_err(internal)?;

        let billing = self.purchase_billing(team_id).await?;
        let terms = self
            .billing
            .purchase_terms(team_id, &[ComputerSize::Standard], &billing)
            .await?;
        // A comped team is charged nothing, so no card is named.
        let card = match billing {
            PurchaseBilling::Stripe => terms.card,
            PurchaseBilling::Comped { .. } => None,
        };
        tracing::Span::current().record("card", card.is_some());
        let [
            PurchaseQuote {
                mut quote,
                due_today,
            },
        ] = <[PurchaseQuote; 1]>::try_from(terms.quotes).map_err(|quotes| {
            ComputerError::Internal(rootcause::report!(
                "billing answered {} quotes for one computer",
                quotes.len()
            ))
        })?;
        if let PurchaseBilling::Comped { .. } = billing {
            quote.amount = 0;
        }
        Ok(PurchaseOffer {
            offer: computer_offer(&self.offer, quote, &hosts),
            due_today,
            renews_at: terms.renews_at,
            card,
        })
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
        let policy = self.repo.policy();
        let mut statuses: Vec<ComputerStatus> = computers
            .iter()
            .map(|computer| {
                computer.status(
                    counts.get(&computer.id()).copied().unwrap_or(0),
                    now,
                    policy,
                )
            })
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

    /// Retry a computer that gave up restarting, without changing its billing.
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

    /// Stop billing and destroy the computer now, without a refund. The
    /// caller confirms by typing the computer's name.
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
            self.repo.policy(),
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
