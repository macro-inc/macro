//! What a teammate's time costs: agent hours × the agent rate + computer
//! hours × its size's rate, per hour, prorated by the minute. Budgets and
//! forecasts over calendar months (UTC).

#[cfg(test)]
mod test;

use chrono::{Datelike, Months, NaiveDate};
use hosted_runtimes::domain::size::ComputerSize;
use serde::Serialize;
use strum::IntoEnumIterator;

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

/// Computer time's rate for each size a team can buy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerPrices {
    /// A Standard computer.
    pub standard: Price,
    /// A Large computer.
    pub large: Price,
    /// An XL computer.
    pub xl: Price,
}

impl ComputerPrices {
    /// The rate for a computer of `size`.
    pub fn of(&self, size: ComputerSize) -> &Price {
        match size {
            ComputerSize::Standard => &self.standard,
            ComputerSize::Large => &self.large,
            ComputerSize::Xl => &self.xl,
        }
    }
}

/// The rates in effect for a team.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Prices {
    /// Agent time.
    pub agent: Price,
    /// Awake time of a Macro-hosted computer, by its size.
    pub computer: ComputerPrices,
}

impl Prices {
    /// The one currency every rate is in; prices in two are refused, since a
    /// bill adds them up.
    pub fn currency(&self) -> Result<&str, BillingError> {
        let currency = self.agent.currency.as_str();
        match ComputerSize::iter()
            .map(|size| self.computer.of(size))
            .find(|price| price.currency != currency)
        {
            Some(other) => Err(BillingError::InvalidInput(format!(
                "agent time is priced in {currency} and computer time in {}",
                other.currency
            ))),
            None => Ok(currency),
        }
    }

    /// What one working hour costs on a computer of each size: the agent's
    /// rate plus the computer's, as the Create screen and Costs tab show it.
    pub fn hourly(&self) -> Result<HourlyRates, BillingError> {
        let currency = self.currency()?.to_string();
        Ok(HourlyRates {
            currency,
            sizes: ComputerSize::iter()
                .map(|size| {
                    let agent_minor = self.agent.rate_minor_per_hour;
                    let computer_minor = self.computer.of(size).rate_minor_per_hour;
                    HourlyRate {
                        size,
                        agent_minor,
                        computer_minor,
                        total_minor: agent_minor + computer_minor,
                    }
                })
                .collect(),
        })
    }
}

/// One working hour on a computer of one size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HourlyRate {
    /// The computer's size.
    pub size: ComputerSize,
    /// The agent's part, in minor units: most of it.
    pub agent_minor: i64,
    /// The computer's part, in minor units.
    pub computer_minor: i64,
    /// Their sum: the price of a working hour.
    pub total_minor: i64,
}

/// A team's price of a working hour, for each computer size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HourlyRates {
    /// ISO 4217 code.
    pub currency: String,
    /// One per size, smallest first.
    pub sizes: Vec<HourlyRate>,
}

/// Minutes of time, priced at `price`, rounded to the nearest minor unit.
pub fn cost_minor(minutes: i64, price: &Price) -> i64 {
    (minutes.saturating_mul(price.rate_minor_per_hour) + 30) / 60
}

/// Awake minutes of the teammate's computers of one size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerLine {
    /// The computers' size.
    pub size: ComputerSize,
    /// Their awake minutes.
    pub minutes: i64,
    /// The size's rate, in minor units per hour.
    pub rate_minor_per_hour: i64,
    /// What those minutes cost.
    pub cost_minor: i64,
}

/// What a teammate's time came to over a period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bill {
    /// ISO 4217 code.
    pub currency: String,
    /// Billed agent minutes (runtime time entries).
    pub agent_minutes: i64,
    /// Awake minutes of the teammate's Macro-hosted computers, all sizes.
    pub computer_minutes: i64,
    /// Agent time's cost.
    pub agent_cost_minor: i64,
    /// Computer time's cost, all sizes.
    pub computer_cost_minor: i64,
    /// Computer time by size, each priced at its own rate.
    pub computers: Vec<ComputerLine>,
    /// Their sum.
    pub total_minor: i64,
}

impl Bill {
    /// Price agent minutes and each size's computer minutes. Every rate must
    /// be in one currency. A size may appear more than once; its minutes
    /// add up before they are priced.
    pub fn priced(
        agent_minutes: i64,
        computer_minutes: &[(ComputerSize, i64)],
        prices: &Prices,
    ) -> Result<Self, BillingError> {
        let currency = prices.currency()?.to_string();
        let computers: Vec<ComputerLine> = ComputerSize::iter()
            .filter_map(|size| {
                let minutes: i64 = computer_minutes
                    .iter()
                    .filter(|(of, _)| *of == size)
                    .map(|(_, minutes)| minutes)
                    .sum();
                let price = prices.computer.of(size);
                (minutes > 0).then(|| ComputerLine {
                    size,
                    minutes,
                    rate_minor_per_hour: price.rate_minor_per_hour,
                    cost_minor: cost_minor(minutes, price),
                })
            })
            .collect();
        let agent_cost_minor = cost_minor(agent_minutes, &prices.agent);
        let computer_cost_minor = computers.iter().map(|line| line.cost_minor).sum();
        Ok(Self {
            currency,
            agent_minutes,
            computer_minutes: computers.iter().map(|line| line.minutes).sum(),
            agent_cost_minor,
            computer_cost_minor,
            total_minor: agent_cost_minor + computer_cost_minor,
            computers,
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
