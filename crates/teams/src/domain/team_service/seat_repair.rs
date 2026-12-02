//! Repairing a paying team whose subscription bills fewer seats than it has
//! members, before teams billed one seat per member on every path. Each
//! plan's seat count is raised to the members on that plan with no
//! proration: nothing is charged now, and the next invoice (the renewal, or
//! the first charge when a trial ends) bills every seat.

use std::collections::BTreeMap;

use crate::domain::{
    customer_repo::CustomerRepository,
    model::{CustomerError, ItemProration, SeatPlan, TeamError},
    team_repo::TeamRepository,
};

/// Whether a repair only reports what it would change or changes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepairMode {
    /// Read and report; change nothing.
    DryRun,
    /// Raise the seat counts.
    Apply,
}

/// One plan's seats on a team's subscription.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanSeats {
    /// The plan.
    pub plan: SeatPlan,
    /// Seats the subscription bills on the plan.
    pub billed: u64,
    /// Billable members on the plan (included seats, such as agent
    /// teammates, are not counted).
    pub members: u64,
}

impl PlanSeats {
    /// Members the subscription does not bill a seat for.
    pub fn unbilled(&self) -> u64 {
        self.members.saturating_sub(self.billed)
    }
}

/// What a repair found, and did, for one team.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeatRepair {
    /// Nothing to bill: an enterprise team, a free team, or a lapsed one.
    Skipped {
        /// Why.
        reason: SkipReason,
    },
    /// The team's subscription and each plan's seats. `applied` when the
    /// unbilled seats were added for the next invoice; a plan billing more
    /// seats than it has members is reported, never lowered.
    Seats {
        /// The team's subscription.
        subscription_id: stripe::SubscriptionId,
        /// Every plan that has members or billed seats.
        plans: Vec<PlanSeats>,
        /// The seat counts were raised.
        applied: bool,
    },
}

/// Why a team was skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
#[strum(serialize_all = "snake_case")]
pub enum SkipReason {
    /// Enterprise teams have no per-seat subscription.
    Enterprise,
    /// The team has no subscription.
    NoSubscription,
    /// The team's subscription is not paying.
    NotPaying,
}

/// A repair that could not finish.
#[derive(Debug, thiserror::Error)]
pub enum SeatRepairError {
    /// Reading the team failed.
    #[error(transparent)]
    Team(#[from] TeamError),
    /// Reading or changing the subscription failed.
    #[error(transparent)]
    Customer(#[from] CustomerError),
}

/// Bills a paying team's unbilled members at its next invoice: under the
/// team billing guard, each plan's seat count is raised to the members on
/// it, with no proration. A plan already billing at least its members is
/// left as it is, so running it again changes nothing.
#[tracing::instrument(
    name = "team.seat_repair",
    skip(teams, customers),
    fields(unbilled = tracing::field::Empty, outcome = tracing::field::Empty),
    err
)]
pub async fn bill_unbilled_seats_at_renewal<TR, CR>(
    teams: &TR,
    customers: &CR,
    team_id: &uuid::Uuid,
    mode: RepairMode,
) -> Result<SeatRepair, SeatRepairError>
where
    TR: TeamRepository,
    CR: CustomerRepository,
{
    let span = tracing::Span::current();
    let _billing = customers.lock_team_billing(team_id).await?;
    let skipped = |reason: SkipReason| -> Result<SeatRepair, SeatRepairError> {
        span.record("outcome", tracing::field::display(reason));
        Ok(SeatRepair::Skipped { reason })
    };
    if teams.get_team_enterprise_status(team_id).await? {
        return skipped(SkipReason::Enterprise);
    }
    let Some(subscription_id) = teams.get_team_subscription_id(team_id).await? else {
        return skipped(SkipReason::NoSubscription);
    };
    if !teams.get_team_payment_status(team_id).await? {
        return skipped(SkipReason::NotPaying);
    }

    let billed = customers.seat_counts(&subscription_id).await?;
    let mut members: BTreeMap<SeatPlan, u64> = BTreeMap::new();
    for member in teams.get_billable_team_members(team_id).await? {
        *members.entry(member.plan).or_default() += 1;
    }
    let plans: Vec<PlanSeats> = SeatPlan::ALL
        .into_iter()
        .map(|plan| PlanSeats {
            plan,
            billed: billed.get(&plan).copied().unwrap_or(0),
            members: members.get(&plan).copied().unwrap_or(0),
        })
        .filter(|seats| seats.billed > 0 || seats.members > 0)
        .collect();
    let unbilled: u64 = plans.iter().map(PlanSeats::unbilled).sum();
    span.record("unbilled", unbilled);

    let apply = mode == RepairMode::Apply && unbilled > 0;
    if apply {
        for seats in plans.iter().filter(|seats| seats.unbilled() > 0) {
            customers
                .set_seat_count(
                    &subscription_id,
                    seats.plan,
                    seats.members,
                    ItemProration::NoProration,
                )
                .await?;
        }
    }
    span.record("outcome", if apply { "applied" } else { "reported" });
    Ok(SeatRepair::Seats {
        subscription_id,
        plans,
        applied: apply,
    })
}
