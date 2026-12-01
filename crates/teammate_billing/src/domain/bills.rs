//! A teammate's bill: what its time cost over a month, its budget and
//! forecast, the budget's cap on its brain, and each day's reconciliation of
//! billed time with model usage.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use chrono::{NaiveDate, TimeDelta};
use macro_user_id::user_id::MacroUserIdStr;
use serde::Serialize;
use tracing::{Level, field::Empty};

use super::{
    models::BillingError,
    ports::{BillingStore, Clock},
    pricing::{Bill, Budget, FORECAST_WINDOW_DAYS, HourlyRates, Month, Prices, forecast_minor},
};
use hosted_runtimes::domain::size::ComputerSize;

/// How long a budget check is reused for one teammate.
pub const BUDGET_CHECK_TTL: Duration = Duration::from_secs(60);

fn internal<E: std::error::Error + Send + Sync + 'static>(error: E) -> BillingError {
    BillingError::Internal(rootcause::Report::new(error).into_dynamic())
}

/// One day of a teammate's bill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BillDay {
    /// The day.
    pub date: NaiveDate,
    /// Billed agent minutes.
    pub agent_minutes: i64,
    /// Awake computer minutes.
    pub computer_minutes: i64,
}

/// A teammate's month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthlyBill {
    /// The month.
    pub month: Month,
    /// The rates it was priced at.
    pub prices: Prices,
    /// What it came to, work still running included: the number the cap
    /// counts.
    pub bill: Bill,
    /// Agent minutes of work still running (not settled into time entries
    /// yet), counted in `bill` and on today.
    pub running_agent_minutes: i64,
    /// Each day with time.
    pub days: Vec<BillDay>,
    /// The budget, if set.
    pub budget: Option<Budget>,
    /// The month's likely total, for the current month.
    pub forecast_minor: Option<i64>,
}

/// A teammate's time and cost over a month, counted one way for the Costs
/// read, the team's page and the cap, so they always agree.
struct MonthToDate {
    prices: Prices,
    bill: Bill,
    running_agent_minutes: i64,
    days: Vec<BillDay>,
    computer_days: Vec<(NaiveDate, ComputerSize, i64)>,
}

/// One teammate's line on its team's month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeammateMonth {
    /// The teammate.
    pub agent_user_id: String,
    /// What its month came to, work still running included.
    pub bill: Bill,
    /// Agent minutes of work still running.
    pub running_agent_minutes: i64,
    /// Its budget, if set.
    pub budget: Option<Budget>,
}

/// A team's month of teammates: a line each and their total.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamMonth {
    /// The month.
    pub month: Month,
    /// ISO 4217 code.
    pub currency: String,
    /// One line per teammate on the team, most expensive first.
    pub teammates: Vec<TeammateMonth>,
    /// The lines' sum.
    pub total_minor: i64,
}

/// What the budget says about the teammate's next model call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BudgetGate {
    /// Under budget, or none set.
    Open,
    /// The month has reached its budget; `first` is the first time this month.
    Reached {
        /// The month's cost so far, open wakes included.
        spent_minor: i64,
        /// The budget.
        limit_minor: i64,
        /// Whether this is the first refusal of the month, so its owner is told.
        first: bool,
    },
}

/// A day's reconciliation of billed time with model usage.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayReconciliation {
    /// The day (UTC).
    pub day: NaiveDate,
    /// Settled segment time whose entries are written.
    pub segment_seconds: i64,
    /// The minutes those entries should hold: each segment rounded to the
    /// nearest minute, at least one.
    pub expected_entry_minutes: i64,
    /// The minutes the entries hold.
    pub entry_minutes: i64,
    /// Awake computer minutes.
    pub computer_minutes: i64,
    /// Brain model calls.
    pub usage_rows: i64,
    /// Brain model calls naming no wake the ledger knows.
    pub unmatched_usage_rows: i64,
    /// What those calls cost Macro.
    pub model_cost: f64,
}

impl DayReconciliation {
    /// Minutes the entries hold beyond (or short of) their segments: zero
    /// when every settled stretch became exactly its time.
    pub fn drift_minutes(&self) -> i64 {
        self.entry_minutes - self.expected_entry_minutes
    }
}

/// Each size's awake minutes on or after `since`.
fn sized(
    computer_days: &[(NaiveDate, ComputerSize, i64)],
    since: NaiveDate,
) -> Vec<(ComputerSize, i64)> {
    computer_days
        .iter()
        .filter(|(date, _, _)| *date >= since)
        .map(|(_, size, minutes)| (*size, *minutes))
        .collect()
}

/// Bills, budgets and reconciliation over a store and a clock.
pub struct TeammateBills<S, C> {
    store: S,
    clock: C,
    checks: Mutex<HashMap<String, (Instant, BudgetGate)>>,
}

impl<S: BillingStore, C: Clock> TeammateBills<S, C> {
    /// Compose the service.
    pub fn new(store: S, clock: C) -> Self {
        Self {
            store,
            clock,
            checks: Mutex::new(HashMap::new()),
        }
    }

    async fn team(&self, agent: &MacroUserIdStr<'_>) -> Result<uuid::Uuid, BillingError> {
        self.store
            .team_of(agent)
            .await
            .map_err(internal)?
            .ok_or(BillingError::NotFound("teammate"))
    }

    async fn prices(&self, team: uuid::Uuid) -> Result<Prices, BillingError> {
        self.store
            .prices(team, self.clock.now())
            .await
            .map_err(internal)?
            .ok_or_else(|| {
                BillingError::Internal(
                    rootcause::report!("no teammate price is set").into_dynamic(),
                )
            })
    }

    /// The teammate's month, for a person on its team.
    #[tracing::instrument(
        name = "teammate.billing.read",
        skip_all,
        fields(month = %month.start, agent_minutes = Empty, total_minor = Empty),
        err(level = Level::INFO)
    )]
    pub async fn monthly(
        &self,
        reader: &MacroUserIdStr<'_>,
        agent: &MacroUserIdStr<'_>,
        month: Month,
    ) -> Result<MonthlyBill, BillingError> {
        let team = self.team(agent).await?;
        if self
            .store
            .role_on(reader, team)
            .await
            .map_err(internal)?
            .is_none()
        {
            return Err(BillingError::NotFound("teammate"));
        }
        let MonthToDate {
            prices,
            bill,
            running_agent_minutes,
            days,
            computer_days,
        } = self.month_to_date(agent, team, month).await?;
        let today = self.clock.now().date_naive();
        let forecast = if month.start <= today && today < month.end {
            let window_start = (today - TimeDelta::days(FORECAST_WINDOW_DAYS - 1)).max(month.start);
            let recent = Bill::priced(
                days.iter()
                    .filter(|day| day.date >= window_start)
                    .map(|day| day.agent_minutes)
                    .sum(),
                &sized(&computer_days, window_start),
                &prices,
            )?;
            Some(forecast_minor(
                bill.total_minor,
                recent.total_minor,
                (today - window_start).num_days() + 1,
                (month.end - today).num_days() - 1,
            ))
        } else {
            None
        };
        let budget = self.store.budget(agent).await.map_err(internal)?;
        let span = tracing::Span::current();
        span.record("agent_minutes", bill.agent_minutes);
        span.record("total_minor", bill.total_minor);
        Ok(MonthlyBill {
            month,
            prices,
            bill,
            running_agent_minutes,
            days,
            budget,
            forecast_minor: forecast,
        })
    }

    /// The teammate's month: settled time entries and awake computer
    /// minutes, plus, for the current month, work still running, priced at
    /// the rates in effect at the month's end (or now, for the current
    /// month), so reading a past month never reprices it. The one count the
    /// Costs read, the team's page and the cap share.
    async fn month_to_date(
        &self,
        agent: &MacroUserIdStr<'_>,
        team: uuid::Uuid,
        month: Month,
    ) -> Result<MonthToDate, BillingError> {
        let now = self.clock.now();
        let as_of = now.min(
            month.end.and_hms_opt(0, 0, 0).unwrap_or_default().and_utc() - TimeDelta::seconds(1),
        );
        let prices = self
            .store
            .prices(team, as_of)
            .await
            .map_err(internal)?
            .ok_or_else(|| {
                BillingError::Internal(
                    rootcause::report!("no teammate price is set").into_dynamic(),
                )
            })?;
        let agent_days = self
            .store
            .agent_minutes(agent, month.start, month.end)
            .await
            .map_err(internal)?;
        let computer_days = self
            .store
            .computer_minutes(agent, month.start, month.end)
            .await
            .map_err(internal)?;
        let today = now.date_naive();
        let running_agent_minutes = if month.start <= today && today < month.end {
            self.store
                .open_wake_seconds(
                    agent,
                    month
                        .start
                        .and_hms_opt(0, 0, 0)
                        .unwrap_or_default()
                        .and_utc(),
                    now,
                )
                .await
                .map_err(internal)?
                / 60
        } else {
            0
        };
        let mut days: HashMap<NaiveDate, BillDay> = HashMap::new();
        let blank = |date| BillDay {
            date,
            agent_minutes: 0,
            computer_minutes: 0,
        };
        for (date, minutes) in &agent_days {
            days.entry(*date)
                .or_insert_with(|| blank(*date))
                .agent_minutes += minutes;
        }
        if running_agent_minutes > 0 {
            days.entry(today)
                .or_insert_with(|| blank(today))
                .agent_minutes += running_agent_minutes;
        }
        for (date, _, minutes) in &computer_days {
            days.entry(*date)
                .or_insert_with(|| blank(*date))
                .computer_minutes += minutes;
        }
        let mut days: Vec<BillDay> = days.into_values().collect();
        days.sort_by_key(|day| day.date);
        let bill = Bill::priced(
            days.iter().map(|day| day.agent_minutes).sum(),
            &sized(&computer_days, month.start),
            &prices,
        )?;
        Ok(MonthToDate {
            prices,
            bill,
            running_agent_minutes,
            days,
            computer_days,
        })
    }

    /// The team's month of teammates, for people on the team: each
    /// teammate's line, counted as its Costs tab counts it, and the total.
    #[tracing::instrument(
        name = "teammate.billing.team_read",
        skip_all,
        fields(month = %month.start, teammates = Empty, total_minor = Empty),
        err(level = Level::INFO)
    )]
    pub async fn team_monthly(
        &self,
        reader: &MacroUserIdStr<'_>,
        team: uuid::Uuid,
        month: Month,
    ) -> Result<TeamMonth, BillingError> {
        if self
            .store
            .role_on(reader, team)
            .await
            .map_err(internal)?
            .is_none()
        {
            return Err(BillingError::NotFound("team"));
        }
        let currency = self.prices(team).await?.currency()?.to_string();
        let mut teammates = Vec::new();
        for agent in self
            .store
            .team_agents(team, month.start, month.end)
            .await
            .map_err(internal)?
        {
            let counted = self.month_to_date(&agent, team, month).await?;
            teammates.push(TeammateMonth {
                agent_user_id: agent.as_ref().to_string(),
                budget: self.store.budget(&agent).await.map_err(internal)?,
                bill: counted.bill,
                running_agent_minutes: counted.running_agent_minutes,
            });
        }
        teammates.sort_by(|a, b| {
            b.bill
                .total_minor
                .cmp(&a.bill.total_minor)
                .then_with(|| a.agent_user_id.cmp(&b.agent_user_id))
        });
        let total_minor = teammates.iter().map(|line| line.bill.total_minor).sum();
        let span = tracing::Span::current();
        span.record("teammates", teammates.len());
        span.record("total_minor", total_minor);
        Ok(TeamMonth {
            month,
            currency,
            teammates,
            total_minor,
        })
    }

    /// What a working hour costs the team now, agent plus computer, for each
    /// computer size: the Create screen's and the Costs tab's rates. For
    /// people on the team.
    #[tracing::instrument(name = "teammate.billing.rates", skip_all, err(level = Level::INFO))]
    pub async fn rates(
        &self,
        reader: &MacroUserIdStr<'_>,
        team: uuid::Uuid,
    ) -> Result<HourlyRates, BillingError> {
        if self
            .store
            .role_on(reader, team)
            .await
            .map_err(internal)?
            .is_none()
        {
            return Err(BillingError::NotFound("team"));
        }
        self.prices(team).await?.hourly()
    }

    /// Set or clear the teammate's budget, for its team's owner or admins.
    #[tracing::instrument(name = "teammate.budget.set", skip_all, err(level = Level::INFO))]
    pub async fn set_budget(
        &self,
        admin: &MacroUserIdStr<'_>,
        agent: &MacroUserIdStr<'_>,
        budget: Option<Budget>,
    ) -> Result<(), BillingError> {
        let team = self.team(agent).await?;
        match self
            .store
            .role_on(admin, team)
            .await
            .map_err(internal)?
            .as_deref()
        {
            Some("owner" | "admin") => {}
            Some(_) => {
                return Err(BillingError::Forbidden(
                    "only the team's owner or admins set a teammate's budget",
                ));
            }
            None => return Err(BillingError::NotFound("teammate")),
        }
        if let Some(budget) = &budget {
            let prices = self.prices(team).await?;
            let currency = prices.currency()?;
            if budget.currency != currency {
                return Err(BillingError::InvalidInput(format!(
                    "this team is billed in {currency}"
                )));
            }
        }
        self.store
            .set_budget(agent, budget.as_ref())
            .await
            .map_err(internal)?;
        self.checks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(agent.as_ref());
        Ok(())
    }

    /// Whether the teammate may make another model call this month: a cap,
    /// never an approval. Reused for [`BUDGET_CHECK_TTL`] per teammate.
    #[tracing::instrument(
        name = "teammate.budget.check",
        skip_all,
        fields(cached = Empty, reached = Empty),
        err
    )]
    pub async fn gate(&self, agent: &MacroUserIdStr<'_>) -> Result<BudgetGate, BillingError> {
        let span = tracing::Span::current();
        if let Some((at, gate)) = self
            .checks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(agent.as_ref())
            .cloned()
            && at.elapsed() < BUDGET_CHECK_TTL
        {
            span.record("cached", true);
            span.record("reached", !matches!(gate, BudgetGate::Open));
            // A cached refusal never tells the owner again.
            return Ok(match gate {
                BudgetGate::Reached {
                    spent_minor,
                    limit_minor,
                    ..
                } => BudgetGate::Reached {
                    spent_minor,
                    limit_minor,
                    first: false,
                },
                BudgetGate::Open => BudgetGate::Open,
            });
        }
        span.record("cached", false);
        let gate = self.check(agent).await?;
        span.record("reached", !matches!(gate, BudgetGate::Open));
        self.checks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(agent.as_ref().to_string(), (Instant::now(), gate.clone()));
        Ok(gate)
    }

    async fn check(&self, agent: &MacroUserIdStr<'_>) -> Result<BudgetGate, BillingError> {
        let Some(budget) = self.store.budget(agent).await.map_err(internal)? else {
            return Ok(BudgetGate::Open);
        };
        let team = self.team(agent).await?;
        let month = Month::of(self.clock.now().date_naive());
        let spent = self
            .month_to_date(agent, team, month)
            .await?
            .bill
            .total_minor;
        if spent < budget.monthly_limit_minor {
            return Ok(BudgetGate::Open);
        }
        let first = self
            .store
            .mark_told(agent, month.start)
            .await
            .map_err(internal)?;
        Ok(BudgetGate::Reached {
            spent_minor: spent,
            limit_minor: budget.monthly_limit_minor,
            first,
        })
    }

    /// Reconcile every teammate active on `day` (UTC): billed time against
    /// model usage. Each day is kept, and its drift and unmatched usage are
    /// span fields for monitors.
    #[tracing::instrument(
        name = "teammate.billing.reconcile",
        skip_all,
        fields(day = %day, agents = Empty, drift_minutes = Empty, unmatched_usage_rows = Empty, failed = Empty),
        err
    )]
    pub async fn reconcile(&self, day: NaiveDate) -> Result<Vec<DayReconciliation>, BillingError> {
        let agents = self.store.agents_active_on(day).await.map_err(internal)?;
        let mut days = Vec::with_capacity(agents.len());
        let mut failed = 0usize;
        for agent in &agents {
            match self.store.reconcile_day(agent, day).await {
                Ok(reconciled) => {
                    if reconciled.drift_minutes() != 0 || reconciled.unmatched_usage_rows != 0 {
                        tracing::warn!(
                            agent.user.id = %agent_credentials::telemetry_id(agent.as_ref()),
                            drift_minutes = reconciled.drift_minutes(),
                            unmatched_usage_rows = reconciled.unmatched_usage_rows,
                            "teammate.billing.reconcile.mismatch"
                        );
                    }
                    days.push(reconciled);
                }
                Err(error) => {
                    tracing::warn!(error = ?error, "could not reconcile a teammate's day");
                    failed += 1;
                }
            }
        }
        let span = tracing::Span::current();
        span.record("agents", agents.len());
        span.record(
            "drift_minutes",
            days.iter()
                .map(DayReconciliation::drift_minutes)
                .map(i64::abs)
                .sum::<i64>(),
        );
        span.record(
            "unmatched_usage_rows",
            days.iter().map(|day| day.unmatched_usage_rows).sum::<i64>(),
        );
        span.record("failed", failed);
        Ok(days)
    }
}
