//! What a user's counted AI usage in a billing period went to: categories,
//! each with its largest sources, as shares of the period's usage and of its
//! limit. Shares, never money: the breakdown explains the usage bar, which
//! shows a percent too.

#[cfg(test)]
mod test;

use super::models::BillingPeriod;
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// The billing period a breakdown covers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BreakdownPeriod {
    /// The period the usage bar shows.
    #[default]
    Current,
    /// The period before it.
    Previous,
}

/// What AI usage went to. A call belongs to the first that applies, in this
/// order.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, ToSchema, strum::Display, strum::EnumString,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum UsageCategory {
    /// Calls an agent teammate made, billed to the person who created it.
    AgentTeammates,
    /// Routine runs, and the agents they started.
    Routines,
    /// Chats and agent sessions the user started.
    ChatsAndAgents,
    /// AI editing in documents, canvases and spreadsheets.
    Documents,
    /// Completions requested through the SDK and API.
    SdkAndApi,
    /// Everything else.
    Other,
}

/// What within a category used AI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UsageSource {
    /// A routine.
    Routine {
        /// The routine.
        id: Uuid,
    },
    /// An agent teammate.
    AgentTeammate {
        /// The agent teammate's user.
        #[schema(value_type = String)]
        id: MacroUserIdStr<'static>,
    },
    /// An agent session.
    AgentSession {
        /// The session.
        id: Uuid,
    },
}

/// A category's provider cost in a period, as read from usage.
#[derive(Debug, Clone, PartialEq)]
pub struct CategoryCost {
    /// The category.
    pub category: UsageCategory,
    /// Its whole cost, USD.
    pub usd: f64,
    /// Its largest sources. Calls with no source to name (a routine draft,
    /// a deleted session) count in `usd` only.
    pub top: Vec<SourceCost>,
}

/// A source's provider cost in a period.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceCost {
    /// The source.
    pub source: UsageSource,
    /// Its cost, USD.
    pub usd: f64,
}

/// A user's counted AI usage in one billing period, by category.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageBreakdown {
    /// The period asked for.
    pub period: BreakdownPeriod,
    /// Period start.
    pub period_start: DateTime<Utc>,
    /// Period end (exclusive).
    pub period_end: DateTime<Utc>,
    /// Percent of the period's limit used, as the usage bar computes it,
    /// before capping at 100. `null` when the plan has no limit.
    pub percent_of_limit_used: Option<f64>,
    /// Categories with usage, largest first.
    pub categories: Vec<CategoryShare>,
}

/// One category's part of a period's usage.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CategoryShare {
    /// The category.
    pub category: UsageCategory,
    /// Percent of the period's usage, 0 to 100.
    pub percent_of_usage: f64,
    /// Percent of the period's limit. `null` when the plan has no limit.
    pub percent_of_limit: Option<f64>,
    /// Its largest sources, largest first.
    pub top: Vec<SourceShare>,
}

/// One source's part of a period's usage.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceShare {
    /// The routine, agent teammate or agent session.
    pub source: UsageSource,
    /// Percent of the period's usage, 0 to 100.
    pub percent_of_usage: f64,
    /// Percent of the period's limit. `null` when the plan has no limit.
    pub percent_of_limit: Option<f64>,
}

/// Turn a period's costs into shares.
///
/// The usage bar's percent comes from metered usage (`used_cents`), which
/// can be less than the period's recorded cost after an upgrade resets it.
/// A category's percent of the limit is its share of the recorded cost
/// times the bar's percent, so the categories add up to the bar.
pub fn usage_breakdown(
    period: BreakdownPeriod,
    window: BillingPeriod,
    costs: Vec<CategoryCost>,
    used_cents: i64,
    included_cents: Option<i64>,
) -> UsageBreakdown {
    let percent_of_limit_used = included_cents
        .filter(|included| *included > 0)
        .map(|included| used_cents as f64 / included as f64 * 100.0);
    let total: f64 = costs.iter().map(|cost| cost.usd).sum();
    let share = |usd: f64| {
        let percent_of_usage = usd / total * 100.0;
        let percent_of_limit = percent_of_limit_used.map(|used| percent_of_usage * used / 100.0);
        (percent_of_usage, percent_of_limit)
    };

    let mut categories = Vec::new();
    if total > 0.0 {
        for cost in costs.into_iter().filter(|cost| cost.usd > 0.0) {
            let (percent_of_usage, percent_of_limit) = share(cost.usd);
            let mut top = cost.top;
            top.sort_by(|a, b| b.usd.total_cmp(&a.usd));
            categories.push(CategoryShare {
                category: cost.category,
                percent_of_usage,
                percent_of_limit,
                top: top
                    .into_iter()
                    .map(|source| {
                        let (percent_of_usage, percent_of_limit) = share(source.usd);
                        SourceShare {
                            source: source.source,
                            percent_of_usage,
                            percent_of_limit,
                        }
                    })
                    .collect(),
            });
        }
    }
    categories.sort_by(|a, b| b.percent_of_usage.total_cmp(&a.percent_of_usage));

    UsageBreakdown {
        period,
        period_start: window.start,
        period_end: window.end,
        percent_of_limit_used,
        categories,
    }
}
