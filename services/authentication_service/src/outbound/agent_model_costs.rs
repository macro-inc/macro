//! Agent teammates' model cost per day, from AI billing's usage reader, so
//! an agent's costs are priced exactly as billing prices usage.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use {ai_billing_core::BillingPeriod, ai_billing_core::DailyUsageCostReader};
use {
    team_agents_core::models::TeamAgentError, team_agents_core::oversight::AgentModelCosts,
    team_agents_core::oversight::DailyModelCost,
};

/// [`AgentModelCosts`] over AI billing's [`DailyUsageCostReader`].
pub struct BillingAgentModelCosts<Reader>(pub Reader);

impl<Reader: DailyUsageCostReader> AgentModelCosts for BillingAgentModelCosts<Reader> {
    async fn daily_model_cost(
        &self,
        agent: &MacroUserIdStr<'_>,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    ) -> Result<Vec<DailyModelCost>, TeamAgentError> {
        let days = self
            .0
            .daily_usage_cost_cents(agent, BillingPeriod { start, end })
            .await
            .map_err(TeamAgentError::internal)?;
        Ok(days
            .into_iter()
            .map(|day| DailyModelCost {
                day: day.day,
                cost_cents: day.cost_cents,
                counted_cost_cents: day.counted_cost_cents,
            })
            .collect())
    }
}
