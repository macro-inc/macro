//! What an agent teammate costs, read by the agent itself with its own key:
//! its model spend today, over the last 7 and the last 30 UTC days, from the
//! same AI billing read its team admins' costs come from
//! ([`AgentModelCosts`]).

use std::future::Future;

use chrono::{Days, NaiveDate, NaiveTime, Utc};
use entity_access::domain::models::{EntityAccessReceipt, MemberTeamRole};
use feature_flags::FeatureFlags;
use serde::{Deserialize, Serialize};

use super::models::TeamAgentError;
use super::oversight::{AgentModelCosts, CostCurrency, DailyModelCost, TeamAgentCostDay};
use super::ports::TeamAgentRepository;
use super::service::{acting_user, team_id};

#[cfg(test)]
mod test;

/// How many UTC days the read covers, today included.
pub const OWN_COST_DAYS: u64 = 30;

/// Model spend over a run of UTC days ending today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct TeamAgentSpend {
    /// The first UTC day counted; the last is today.
    pub since: NaiveDate,
    /// Every model call the agent made, in cents at provider cost.
    pub model_cost_cents: i64,
    /// The part of `model_cost_cents` counted against the AI allowance, as
    /// billing counts it (`count_usage`).
    pub counted_cost_cents: i64,
}

/// What the agent cost lately, as it reads it of itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct TeamAgentOwnCosts {
    /// Always `usd`.
    pub currency: CostCurrency,
    /// Today, UTC.
    pub today: TeamAgentSpend,
    /// The last 7 UTC days, today included.
    pub last7_days: TeamAgentSpend,
    /// The last 30 UTC days, today included.
    pub last30_days: TeamAgentSpend,
    /// Each of the last 30 UTC days, oldest first; a day without usage is
    /// zero.
    pub days: Vec<TeamAgentCostDay>,
}

impl TeamAgentOwnCosts {
    /// The spend of the [`OWN_COST_DAYS`] ending on `today`, from its days
    /// with model usage; days outside them are ignored.
    pub fn ending(today: NaiveDate, model: &[DailyModelCost]) -> Self {
        let first = first_day(today, OWN_COST_DAYS);
        let spend = |days: u64| {
            let since = first_day(today, days);
            let counted = model
                .iter()
                .filter(|cost| since <= cost.day && cost.day <= today);
            TeamAgentSpend {
                since,
                model_cost_cents: counted.clone().map(|cost| cost.cost_cents).sum(),
                counted_cost_cents: counted.map(|cost| cost.counted_cost_cents).sum(),
            }
        };
        Self {
            currency: CostCurrency::Usd,
            today: spend(1),
            last7_days: spend(7),
            last30_days: spend(OWN_COST_DAYS),
            days: first
                .iter_days()
                .take_while(|day| *day <= today)
                .map(|date| TeamAgentCostDay {
                    date,
                    model_cost_cents: model
                        .iter()
                        .filter(|cost| cost.day == date)
                        .map(|cost| cost.cost_cents)
                        .sum(),
                })
                .collect(),
        }
    }
}

/// The first of `days` UTC days ending on `today`.
fn first_day(today: NaiveDate, days: u64) -> NaiveDate {
    today - Days::new(days.saturating_sub(1))
}

/// An agent teammate's read of its own costs.
pub trait TeamAgentOwnCostReads: Send + Sync + 'static {
    /// What the calling agent cost lately. Only its own: `NotFound` for an
    /// account that isn't an agent of the receipt's team.
    fn own_costs(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<TeamAgentOwnCosts, TeamAgentError>> + Send;
}

/// [`TeamAgentOwnCostReads`] over its ports.
pub struct AgentOwnCosts<Repository, Creators, Flags, Costs> {
    repository: Repository,
    creators: Creators,
    flags: Option<Flags>,
    costs: Costs,
}

impl<Repository, Creators, Flags, Costs> AgentOwnCosts<Repository, Creators, Flags, Costs> {
    /// Without `flags`, every read is refused, like the rest of agent
    /// teammates.
    pub fn new(
        repository: Repository,
        creators: Creators,
        flags: Option<Flags>,
        costs: Costs,
    ) -> Self {
        Self {
            repository,
            creators,
            flags,
            costs,
        }
    }
}

impl<Repository, Creators, Flags, Costs> TeamAgentOwnCostReads
    for AgentOwnCosts<Repository, Creators, Flags, Costs>
where
    Repository: TeamAgentRepository,
    Creators: agent_credentials::AgentCreators + 'static,
    Flags: FeatureFlags + 'static,
    Costs: AgentModelCosts,
{
    /// Authorized as the agent's own profile edit: the acting user must be
    /// an agent of the receipt's team, and the rollout is its creator's.
    #[tracing::instrument(
        name = "team_agents.own_costs",
        skip_all,
        fields(
            team_id = %receipt.entity().entity_id,
            agent_user_id = tracing::field::Empty,
            days_with_usage = tracing::field::Empty,
        ),
        err
    )]
    async fn own_costs(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<TeamAgentOwnCosts, TeamAgentError> {
        let agent = acting_user(&receipt)?;
        let team_id = team_id(&receipt)?;
        let span = tracing::Span::current();
        span.record(
            "agent_user_id",
            tracing::field::display(agent_credentials::telemetry_id(agent.as_ref())),
        );
        let record = self
            .repository
            .get(&agent)
            .await
            .map_err(TeamAgentError::internal)?
            .filter(|record| record.team_id == team_id)
            .ok_or(TeamAgentError::NotFound)?;
        if !agent_credentials::agent_teammates_enabled(&self.creators, self.flags.as_ref(), &agent)
            .await
        {
            return Err(TeamAgentError::NotEnabled);
        }
        let today = Utc::now().date_naive();
        let start = first_day(today, OWN_COST_DAYS)
            .and_time(NaiveTime::MIN)
            .and_utc();
        let end = (today + Days::new(1)).and_time(NaiveTime::MIN).and_utc();
        let model = self
            .costs
            .daily_model_cost(&record.user_id, start, end)
            .await?;
        span.record("days_with_usage", model.len());
        Ok(TeamAgentOwnCosts::ending(today, &model))
    }
}
