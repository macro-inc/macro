//! Purchases: a reservation holds capacity under the purchase key and is
//! converted into a provisioning computer at once. Computers are free, so
//! nothing is charged; a reservation the request couldn't convert is left
//! to the confirm worker.

use chrono::Duration;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::{Clock, ComputerError, ComputerService, computer_name, internal};
use crate::domain::ids::ComputerId;
use crate::domain::models::{NewReservation, Purchase, PurchaseRequest, Reservation, Reserved};
use crate::domain::ports::{ComputerRepo, FleetAttachmentSource, PaidPlan, ReserveError};
use crate::domain::telemetry::invite_purchase_phase;

/// How long a reservation may stay unconverted before the confirm worker
/// reports it as stuck (it keeps its units until it converts).
pub const RESERVATION_TTL: Duration = Duration::minutes(15);
/// How old a reservation is before the confirm worker converts it, so it
/// does not race the purchase request that made it.
pub const CONFIRM_DELAY: Duration = Duration::minutes(2);
/// Reservations the confirm worker converts per pass.
const CONFIRM_BATCH: u32 = 16;

impl<Repo, Plan, Time, Attachment> ComputerService<Repo, Plan, Time, Attachment>
where
    Repo: ComputerRepo,
    Plan: PaidPlan,
    Time: Clock,
    Attachment: FleetAttachmentSource,
{
    /// Buy a computer for the team.
    #[tracing::instrument(skip(self, request), fields(team_id = %request.team_id), err)]
    pub async fn purchase_for_team(
        &self,
        request: PurchaseRequest,
    ) -> Result<Purchase, ComputerError> {
        self.require_rollout(&request.created_by).await?;
        self.require_attached().await?;
        self.purchase_linked(request, None).await
    }

    /// [`Self::purchase_for_team`] for a computer that runs an agent
    /// teammate: the same rollout and paid-plan check, with the computer
    /// linked to the agent's account. `request.created_by` is the admin
    /// buying it.
    #[tracing::instrument(skip(self, request, agent), fields(team_id = %request.team_id), err)]
    pub async fn purchase_for_agent(
        &self,
        request: PurchaseRequest,
        agent: MacroUserIdStr<'static>,
    ) -> Result<Purchase, ComputerError> {
        self.require_rollout(&request.created_by).await?;
        self.require_attached().await?;
        self.purchase_linked(request, Some(agent)).await
    }

    /// Reserve units and convert them into a provisioning computer at once.
    /// A retry with the same purchase key returns what the first attempt
    /// led to, so it never buys a second computer. A reservation that
    /// couldn't be converted is [`Purchase::Confirming`]; the confirm
    /// worker converts it.
    pub async fn purchase(&self, request: PurchaseRequest) -> Result<Purchase, ComputerError> {
        self.purchase_linked(request, None).await
    }

    #[tracing::instrument(
        name = "purchase",
        skip(self, request, agent),
        fields(team_id = %request.team_id, size = request.size.as_ref(), computer_id, outcome, for_agent = agent.is_some()),
        err
    )]
    async fn purchase_linked(
        &self,
        request: PurchaseRequest,
        agent: Option<MacroUserIdStr<'static>>,
    ) -> Result<Purchase, ComputerError> {
        self.require_attached().await?;
        let span = tracing::Span::current();
        let name = computer_name(request.name.as_deref())?;
        let entry = self.size_spec(request.size)?;
        // Computers are for paying teams: refused before anything is reserved.
        invite_purchase_phase(
            agent.is_some(),
            "paid_plan",
            self.plan.require_paid_plan(request.team_id),
        )
        .await?;

        let now = self.clock.now();
        let reserved = self
            .repo
            .reserve(
                NewReservation {
                    id: ComputerId::new_from_uuid(Uuid::now_v7()),
                    team_id: request.team_id,
                    purchase_key: request.purchase_key,
                    name,
                    size: request.size,
                    resources: entry.resources,
                    catalog_entry: entry.id.clone(),
                    created_by: request.created_by,
                    provision_traceparent: crate::domain::telemetry::traceparent(),
                    agent,
                },
                now,
                now + RESERVATION_TTL,
            )
            .await;
        let reservation = match reserved {
            Ok(Reserved::New(reservation)) => reservation,
            Ok(Reserved::Pending(reservation)) => {
                same_purchase(&reservation, request.team_id, request.size)?;
                span.record("outcome", "pending");
                return Ok(Purchase::Confirming(reservation.id));
            }
            Ok(Reserved::Purchased(record)) => {
                if record.team_id() != request.team_id
                    || record
                        .healthy()
                        .is_some_and(|computer| computer.size != request.size)
                {
                    return Err(ComputerError::PurchaseKeyConflict);
                }
                span.record("outcome", "purchased");
                return Ok(Purchase::Ready(record.id()));
            }
            Err(ReserveError::SoldOut) => return Err(ComputerError::SoldOut(request.size)),
            Err(ReserveError::Storage(error)) => return Err(internal(error)),
        };
        span.record("computer_id", tracing::field::display(reservation.id));

        match self.convert(&reservation).await {
            Ok(()) => {
                span.record("outcome", "ready");
                Ok(Purchase::Ready(reservation.id))
            }
            Err(error) => {
                tracing::error!(computer_id = %reservation.id, error = ?error,
                    "computer reserved but not converted; confirming later");
                span.record("outcome", "confirming");
                Ok(Purchase::Confirming(reservation.id))
            }
        }
    }

    /// Convert a reservation into its computer. Another worker may have
    /// converted it already, which is the same outcome.
    async fn convert(&self, reservation: &Reservation) -> Result<(), ComputerError> {
        let converted = invite_purchase_phase(
            reservation.agent.is_some(),
            "convert",
            self.repo
                .convert_reservation(reservation.id, self.clock.now()),
        )
        .await
        .map_err(internal)?;
        if converted.is_none()
            && self
                .repo
                .get(reservation.id)
                .await
                .map_err(internal)?
                .is_none()
        {
            return Err(ComputerError::Internal(rootcause::report!(
                "a reservation disappeared without becoming a computer"
            )));
        }
        Ok(())
    }

    /// Convert reservations whose purchase request didn't. Returns how many
    /// were converted.
    #[tracing::instrument(skip(self), err)]
    pub async fn confirm_reservations(&self) -> Result<usize, ComputerError> {
        let now = self.clock.now();
        let due = self
            .repo
            .reservations_created_before(now - CONFIRM_DELAY, CONFIRM_BATCH)
            .await
            .map_err(internal)?;
        let mut converted = 0;
        for reservation in due {
            match self.convert(&reservation).await {
                Ok(()) => converted += 1,
                // Past its expiry it still holds its units: say so loudly.
                Err(error) if reservation.expires_at <= now => {
                    crate::domain::telemetry::reservation_unconverted(reservation.team_id);
                    tracing::error!(computer_id = %reservation.id, team_id = %reservation.team_id,
                        error = ?error, "computer reservation unconverted");
                }
                Err(error) => {
                    tracing::warn!(computer_id = %reservation.id, error = ?error,
                        "computer reservation not converted yet");
                }
            }
        }
        Ok(converted)
    }
}

/// A key reused for another team's or size's purchase is a client bug, not a retry.
fn same_purchase(
    reservation: &Reservation,
    team_id: Uuid,
    size: crate::domain::size::ComputerSize,
) -> Result<(), ComputerError> {
    if reservation.team_id != team_id || reservation.size != size {
        return Err(ComputerError::PurchaseKeyConflict);
    }
    Ok(())
}
