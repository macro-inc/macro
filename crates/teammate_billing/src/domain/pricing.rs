//! What a teammate's time costs: agent hours × the agent rate + computer
//! hours × the computer rate, per hour, prorated by the minute. Budgets and
//! forecasts over calendar months (UTC).

#[cfg(test)]
mod test;

use chrono::{Datelike, Months, NaiveDate};
use serde::Serialize;

use super::models::BillingError;

/// A rate, in the currency's minor unit per hour.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Price {
    /// Minor units per hour.
    pub rate_minor_per_hour: i64,
    /// ISO 4217 code.
    pub currency: String,
}

/// The rates in effect for a team.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Prices {
    /// Agent time.
    pub agent: Price,
    /// Computer time, on a Macro-hosted computer.
    pub computer: Price,
}

/// Minutes of time, priced at `price`, rounded to the nearest minor unit.
pub fn cost_minor(minutes: i64, price: &Price) -> i64 {
    (minutes.saturating_mul(price.rate_minor_per_hour) + 30) / 60
}

/// What a teammate's time came to over a period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bill {
    /// ISO 4217 code.
    pub currency: String,
    /// Billed agent minutes (runtime time entries).
    pub agent_minutes: i64,
    /// Awake minutes of the teammate's Macro-hosted computers.
    pub computer_minutes: i64,
    /// Agent time's cost.
    pub agent_cost_minor: i64,
    /// Computer time's cost.
    pub computer_cost_minor: i64,
    /// Their sum.
    pub total_minor: i64,
}

impl Bill {
    /// Price the minutes. Both rates must be in one currency.
    pub fn priced(
        agent_minutes: i64,
        computer_minutes: i64,
        prices: &Prices,
    ) -> Result<Self, BillingError> {
        if prices.agent.currency != prices.computer.currency {
            return Err(BillingError::InvalidInput(format!(
                "agent time is priced in {} and computer time in {}",
                prices.agent.currency, prices.computer.currency
            )));
        }
        let agent_cost_minor = cost_minor(agent_minutes, &prices.agent);
        let computer_cost_minor = cost_minor(computer_minutes, &prices.computer);
        Ok(Self {
            currency: prices.agent.currency.clone(),
            agent_minutes,
            computer_minutes,
            agent_cost_minor,
            computer_cost_minor,
            total_minor: agent_cost_minor + computer_cost_minor,
        })
    }
}

/// A calendar month, from its first day up to the next month's first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Month {
    /// Its first day.
    pub start: NaiveDate,
    /// The next month's first day.
    pub end: NaiveDate,
}

impl Month {
    /// The month `day` is in.
    pub fn of(day: NaiveDate) -> Self {
        let start = day.with_day(1).unwrap_or(day);
        Self {
            start,
            end: start + Months::new(1),
        }
    }

    /// The month a `YYYY-MM` string names.
    pub fn parse(text: &str) -> Result<Self, BillingError> {
        NaiveDate::parse_from_str(&format!("{text}-01"), "%Y-%m-%d")
            .map(Self::of)
            .map_err(|_| BillingError::InvalidInput("a month is YYYY-MM".to_string()))
    }

    /// Days in the month.
    pub fn days(&self) -> i64 {
        (self.end - self.start).num_days()
    }
}

/// How many recent days the forecast's daily rate is taken over.
pub const FORECAST_WINDOW_DAYS: i64 = 7;

/// The month's likely total: what it has cost so far, plus the recent daily
/// average for each day left. `recent_minor` is the cost of the last
/// `recent_days` days (at most [`FORECAST_WINDOW_DAYS`], fewer early in the
/// month), up to and including today.
pub fn forecast_minor(
    month_to_date_minor: i64,
    recent_minor: i64,
    recent_days: i64,
    days_left: i64,
) -> i64 {
    if recent_days <= 0 || days_left <= 0 {
        return month_to_date_minor;
    }
    month_to_date_minor + (recent_minor * days_left + recent_days / 2) / recent_days
}

/// A teammate's monthly budget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    /// The most a month may cost, in minor units.
    pub monthly_limit_minor: i64,
    /// ISO 4217 code.
    pub currency: String,
}

impl Budget {
    /// A budget, when it is positive and its currency a code.
    pub fn new(monthly_limit_minor: i64, currency: &str) -> Result<Self, BillingError> {
        if monthly_limit_minor <= 0 {
            return Err(BillingError::InvalidInput(
                "a budget is more than zero".to_string(),
            ));
        }
        if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_uppercase()) {
            return Err(BillingError::InvalidInput(
                "a currency is a three-letter ISO 4217 code".to_string(),
            ));
        }
        Ok(Self {
            monthly_limit_minor,
            currency: currency.to_string(),
        })
    }
}
