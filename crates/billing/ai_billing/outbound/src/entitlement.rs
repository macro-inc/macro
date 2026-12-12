//! Resolves a user's plan and payer from their roles and team membership.

use ai_billing_core::period::{PeriodBindingSource, SubscriptionPeriod};
use ai_billing_core::{
    BillingError, BillingTeam, Entitlement, EntitlementSource, PayerScope, PlanTier, Result,
    TeamSeats, UserPlan,
};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use roles_and_permissions_core::port::UserRolesAndPermissionsService;

/// [`EntitlementSource`] over the roles service and team membership ([`TeamSeats`]).
///
/// - A member of a paying (or enterprise) team is billed through the team
///   owner: every seat keeps its own plan allowance, while credits and overage
///   are shared by the owner (a team may mix Premium and Max seats). Each
///   member's plan is the one recorded on their membership; enterprise teams
///   are unlimited.
/// - Everyone else is a personal account on whatever tier their roles say.
#[derive(Clone)]
pub struct RolesTeamsEntitlementSource<P, T> {
    permissions: P,
    teams: T,
}

impl<P, T> RolesTeamsEntitlementSource<P, T> {
    /// Build the resolver.
    pub fn new(permissions: P, teams: T) -> Self {
        Self { permissions, teams }
    }
}

fn entitlement_err(e: impl std::error::Error + Send + Sync + 'static) -> BillingError {
    BillingError::Entitlement(e.into())
}

impl<P, T> RolesTeamsEntitlementSource<P, T>
where
    P: UserRolesAndPermissionsService,
    T: TeamSeats,
{
    async fn tier_of(&self, user: &MacroUserIdStr<'_>) -> Result<PlanTier> {
        let roles = self
            .permissions
            .get_user_roles(user)
            .await
            .map_err(entitlement_err)?;
        Ok(PlanTier::from_roles(&roles))
    }

    /// Whether the team bills its members' seats: an enterprise team, or a
    /// paying team with a subscription (`TeamService::team_bills_per_seat`).
    /// A canceled subscription leaves its id on the team, so the id alone
    /// does not mean the team pays.
    #[tracing::instrument(
        skip(self, team),
        fields(team_id = %team.id, bills_seats = tracing::field::Empty),
        err
    )]
    async fn team_bills_seats(&self, team: &BillingTeam) -> Result<bool> {
        let bills_seats = if team.enterprise {
            true
        } else {
            let paying = self
                .teams
                .team_payment_status(&team.id)
                .await
                .map_err(entitlement_err)?;
            paying
                && self
                    .teams
                    .team_subscription_id(&team.id)
                    .await
                    .map_err(entitlement_err)?
                    .is_some()
        };
        tracing::Span::current().record("bills_seats", bills_seats);
        Ok(bills_seats)
    }
}

impl<P, T> PeriodBindingSource for RolesTeamsEntitlementSource<P, T>
where
    P: UserRolesAndPermissionsService,
    T: TeamSeats,
{
    async fn seats(
        &self,
        payer: &MacroUserIdStr<'_>,
        observation: &SubscriptionPeriod,
    ) -> Result<Option<Vec<MacroUserIdStr<'static>>>> {
        // The user/customer mapping is unique in the owning domain. Email is only
        // an existing webhook candidate, never sufficient evidence of ownership.
        let customer = self
            .teams
            .stripe_customer_id(payer)
            .await
            .map_err(entitlement_err)?;
        if customer.as_deref() != Some(observation.customer_id.as_str()) {
            return Ok(None);
        }
        let Some(team_id) = observation.team_id else {
            if observation.quantity != 1 || observation.item_count != 1 {
                return Ok(None);
            }
            // Do not bind a personal subscription to a seat currently billed by
            // another subscription. This uses team facts, not role fallback.
            for team in self
                .teams
                .user_teams(payer)
                .await
                .map_err(entitlement_err)?
            {
                if self.team_bills_seats(&team).await? {
                    return Ok(None);
                }
            }
            return Ok(Some(vec![payer.clone().into_owned()]));
        };
        let Some(owner) = self
            .teams
            .team_owner(&team_id)
            .await
            .map_err(entitlement_err)?
        else {
            return Ok(None);
        };
        let subscription = self
            .teams
            .team_subscription_id(&team_id)
            .await
            .map_err(entitlement_err)?;
        if owner.as_ref() != payer.as_ref()
            || subscription.as_deref() != Some(observation.subscription_id.as_str())
            || self
                .teams
                .team_enterprise_status(&team_id)
                .await
                .map_err(entitlement_err)?
        {
            return Ok(None);
        }
        let mut seats = Vec::new();
        for member in self
            .teams
            .team_members(&team_id)
            .await
            .map_err(entitlement_err)?
        {
            // An agent teammate's included seat is not on the subscription.
            if member.plan != PlanTier::Premium
                || self
                    .teams
                    .is_seat_included(&team_id, &member.user_id)
                    .await
                    .map_err(entitlement_err)?
            {
                continue;
            }
            seats.push(member.user_id);
        }
        if seats.is_empty() || seats.len() as u64 > observation.quantity {
            return Ok(None);
        }
        Ok(Some(seats))
    }
}

impl<P, T> EntitlementSource for RolesTeamsEntitlementSource<P, T>
where
    P: UserRolesAndPermissionsService,
    T: TeamSeats,
{
    #[tracing::instrument(skip(self, user), err)]
    async fn entitlement(&self, user: &MacroUserIdStr<'_>) -> Result<Entitlement> {
        let user_owned = user.clone().into_owned();
        let own_tier = self.tier_of(user).await?;

        let teams = self.teams.user_teams(user).await.map_err(entitlement_err)?;
        let Some(team) = teams.into_iter().next() else {
            return Ok(Entitlement::personal(user_owned, own_tier));
        };

        if !self.team_bills_seats(&team).await? {
            // A free team, or one whose subscription ended: everyone pays for
            // themself.
            return Ok(Entitlement::personal(user_owned, own_tier));
        }

        let owner = MacroUserIdStr::parse_from_str(&team.owner_id)
            .map_err(entitlement_err)?
            .into_owned();
        let is_owner = owner.as_ref() == user.as_ref();

        // Every membership row (the owner has one too) carries the plan its
        // seat is billed at. A team member row that somehow lacks one, or an
        // owner without a row, counts as a Premium seat: that is the plan
        // every seat starts on.
        let members = self
            .teams
            .team_members(&team.id)
            .await
            .map_err(entitlement_err)?;
        let mut seats: Vec<(MacroUserIdStr<'static>, PlanTier)> =
            Vec::with_capacity(members.len() + 1);
        for member in members {
            let member_id = member.user_id;
            if seats
                .iter()
                .any(|(id, _)| id.as_ref() == member_id.as_ref())
            {
                continue;
            }
            seats.push((member_id, member.plan));
        }
        if !seats.iter().any(|(id, _)| id.as_ref() == owner.as_ref()) {
            seats.insert(0, (owner.clone(), PlanTier::Premium));
        }
        let tier = seats
            .iter()
            .find(|(id, _)| id.as_ref() == user.as_ref())
            .map(|(_, tier)| *tier)
            .unwrap_or(PlanTier::Premium);
        let (billed_users, seat_tiers): (Vec<_>, Vec<_>) = seats.into_iter().unzip();

        Ok(Entitlement {
            tier,
            seat_tiers,
            unlimited: team.enterprise,
            payer: owner,
            billed_users,
            scope: if is_owner {
                PayerScope::TeamOwner { team_id: team.id }
            } else {
                PayerScope::TeamMember { team_id: team.id }
            },
        })
    }

    #[tracing::instrument(skip_all, err)]
    async fn user_plan(&self, user: &MacroUserIdStr<'_>) -> Result<UserPlan> {
        if let Some(plan) = self
            .teams
            .user_billed_plan(user)
            .await
            .map_err(entitlement_err)?
        {
            return Ok(plan);
        }
        let tier = self.tier_of(user).await?;
        Ok(UserPlan {
            tier,
            unlimited: false,
        })
    }

    #[tracing::instrument(skip(self), err)]
    async fn team_payer(&self, team_id: Uuid) -> Result<Option<MacroUserIdStr<'static>>> {
        self.teams
            .team_owner(&team_id)
            .await
            .map_err(entitlement_err)
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn stripe_customer_id(&self, user: &MacroUserIdStr<'_>) -> Result<Option<String>> {
        self.teams
            .stripe_customer_id(user)
            .await
            .map_err(entitlement_err)
    }
}
