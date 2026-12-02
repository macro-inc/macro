//! What teammates spend in a month against their limits: each teammate's own
//! and its team's on all its teammates. Spend is the teammate's model usage
//! at API prices as `ai_billing` counts it, so the cap, the team's page and
//! every Costs read agree.

#[cfg(test)]
mod test;

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use agent_wake::WakeId;
use chrono::{DateTime, Datelike, Days, Months, NaiveDate, NaiveTime, TimeDelta, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use serde::Serialize;
use tracing::{Level, field::Empty};
use uuid::Uuid;

use super::{
    models::{BillingError, TeamStanding},
    ports::{Clock, SpendingStore, Teams, UsageCost, WakeLedger},
};

/// The currency spend is counted in: `ai_usage` prices in US dollars, the
/// only one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
pub enum Currency {
    /// US dollars; amounts are in cents.
    #[serde(rename = "USD")]
    Usd,
}

/// How long a limit check is reused for one teammate, and a team's count for
/// its team limit.
pub const BUDGET_CHECK_TTL: Duration = Duration::from_secs(60);

/// The share of a limit at which the teammate tells its owner.
pub const HEADS_UP_PERCENT: i64 = 80;

/// How long work in hand may go on past a reached limit: the only spend past
/// it.
pub const FINISH_WITHIN: TimeDelta = TimeDelta::minutes(30);

/// A calendar month (UTC), from its first day up to the next month's first.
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
        let start = day - Days::new(u64::from(day.day0()));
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

    /// Its first instant.
    pub fn starts_at(&self) -> DateTime<Utc> {
        self.start.and_time(NaiveTime::MIN).and_utc()
    }

    /// The first instant after it.
    pub fn ends_at(&self) -> DateTime<Utc> {
        self.end.and_time(NaiveTime::MIN).and_utc()
    }
}

/// A monthly spending limit, in [`Currency::Usd`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    /// The most a month may cost, in cents.
    pub monthly_limit_minor: i64,
}

impl Budget {
    /// A limit, when it is positive.
    pub fn new(monthly_limit_minor: i64) -> Result<Self, BillingError> {
        if monthly_limit_minor <= 0 {
            return Err(BillingError::InvalidInput(
                "a limit is more than zero".to_string(),
            ));
        }
        Ok(Self {
            monthly_limit_minor,
        })
    }
}

/// One teammate's line on its team's month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeammateMonth {
    /// The teammate.
    pub agent_user_id: MacroUserIdStr<'static>,
    /// What its month has cost, in cents.
    pub spent_minor: i64,
    /// Its own limit, if set.
    pub budget: Option<Budget>,
}

/// A team's month of teammates: a line each and their total.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamMonth {
    /// The month.
    pub month: Month,
    /// What the amounts are in.
    pub currency: Currency,
    /// One line per teammate that was on the team this month, most
    /// expensive first.
    pub teammates: Vec<TeammateMonth>,
    /// The lines' sum.
    pub total_minor: i64,
    /// The team's limit on all its teammates, if set.
    pub budget: Option<Budget>,
}

/// Which limit a teammate's month is measured against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetScope {
    /// The teammate's own monthly limit.
    Teammate,
    /// Its team's monthly limit on all its teammates.
    Team,
}

/// Where a teammate's month stands against its limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetState {
    /// Under [`HEADS_UP_PERCENT`] of every limit, or no limit set.
    Open,
    /// At [`HEADS_UP_PERCENT`] of a limit or more: the owner hears it once.
    HeadsUp,
    /// A limit is reached: work already running finishes, new work waits for
    /// the next month or a raised limit.
    Reached,
}

/// A teammate's month against its limits, as its runtime reads it to tell its
/// owner and to hold new work at the limit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetStatus {
    /// Where it stands.
    pub state: BudgetState,
    /// The limit it is nearest, as a share; none when no limit is set.
    pub scope: Option<BudgetScope>,
    /// What that limit's month has cost so far: the teammate's own month, or
    /// all the team's teammates'.
    pub spent_minor: i64,
    /// That limit.
    pub limit_minor: Option<i64>,
    /// What the amounts are in.
    pub currency: Currency,
    /// The first day of the next month, when the limits start over.
    pub resets_on: NaiveDate,
}

/// What the limits say about the teammate's next model call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BudgetGate {
    /// Under its limits, or none set.
    Open,
    /// A limit is reached.
    Reached {
        /// The month it was reached in.
        month: Month,
        /// The month's cost so far against that limit.
        spent_minor: i64,
        /// The limit.
        limit_minor: i64,
        /// Whether this check is the first to find it reached this month, so
        /// its owner is told once.
        first: bool,
        /// Whether the call's wake was already running then: it goes on, so
        /// the work in hand finishes. Any other call is refused.
        finishing: bool,
    },
}

/// A cached limit check.
#[derive(Debug, Clone)]
enum Checked {
    Open,
    Reached {
        spent_minor: i64,
        limit_minor: i64,
        reached_at: DateTime<Utc>,
    },
}

/// What one teammate spent: the teammate, cents.
type Spent = (MacroUserIdStr<'static>, i64);

/// A team's teammates' month so far, when counted and for which month.
type CountedTeam = (Instant, Month, Vec<Spent>);

/// Teammates' spending against their limits.
pub struct TeammateSpending<S, T, U, L, C> {
    store: S,
    teams: T,
    usage: U,
    wakes: L,
    clock: C,
    checks: Mutex<HashMap<String, (Instant, Checked)>>,
    /// Each team's teammates' month so far, reused for [`BUDGET_CHECK_TTL`],
    /// so a team limit costs one count of the team a minute.
    team_months: Mutex<HashMap<Uuid, CountedTeam>>,
}

impl<S, T, U, L, C> TeammateSpending<S, T, U, L, C>
where
    S: SpendingStore,
    T: Teams,
    U: UsageCost,
    L: WakeLedger,
    C: Clock,
{
    /// Compose the service.
    pub fn new(store: S, teams: T, usage: U, wakes: L, clock: C) -> Self {
        Self {
            store,
            teams,
            usage,
            wakes,
            clock,
            checks: Mutex::new(HashMap::new()),
            team_months: Mutex::new(HashMap::new()),
        }
    }

    async fn team(&self, agent: &MacroUserIdStr<'_>) -> Result<Uuid, BillingError> {
        self.teams
            .team_of(agent)
            .await?
            .ok_or(BillingError::NotFound("teammate"))
    }

    async fn admin_of(
        &self,
        person: &MacroUserIdStr<'_>,
        team: Uuid,
        what: &'static str,
    ) -> Result<(), BillingError> {
        match self.teams.standing(person, team).await? {
            Some(TeamStanding::Admin) => Ok(()),
            Some(TeamStanding::Member) => Err(BillingError::Forbidden(
                "only the team's owner or admins set a limit",
            )),
            None => Err(BillingError::NotFound(what)),
        }
    }

    /// The team's teammates over `month`: those on it now, and those whose
    /// wakes were on it then (removed since), each once.
    async fn team_agents(
        &self,
        team: Uuid,
        month: Month,
    ) -> Result<Vec<MacroUserIdStr<'static>>, BillingError> {
        let mut agents = self.teams.teammates_of(team).await?;
        agents.extend(
            self.store
                .wake_agents(team, month.starts_at(), month.ends_at())
                .await
                .map_err(BillingError::internal)?,
        );
        agents.sort_by(|a, b| a.as_ref().cmp(b.as_ref()));
        agents.dedup();
        Ok(agents)
    }

    /// What each of `agents` spent in `month` up to now (or its end), in
    /// cents. Every teammate is in the answer, zero when it spent nothing.
    async fn spent(
        &self,
        agents: &[MacroUserIdStr<'static>],
        month: Month,
    ) -> Result<Vec<Spent>, BillingError> {
        let to = self.clock.now().min(month.ends_at());
        let costs: HashMap<MacroUserIdStr<'static>, i64> =
            if agents.is_empty() || to <= month.starts_at() {
                HashMap::new()
            } else {
                self.usage
                    .cost_cents(agents, month.starts_at(), to)
                    .await?
                    .into_iter()
                    .collect()
            };
        // A teammate that used nothing has no line in the usage read: zero.
        Ok(agents
            .iter()
            .map(|agent| (agent.clone(), costs.get(agent).copied().unwrap_or(0)))
            .collect())
    }

    /// The team's month: what each teammate that was on it spent, and the
    /// total, for people on the team.
    #[tracing::instrument(
        name = "teammate.spending.team_read",
        skip_all,
        fields(month = %month.start, teammates = Empty, total_minor = Empty),
        err(level = Level::INFO)
    )]
    pub async fn team_month(
        &self,
        reader: &MacroUserIdStr<'_>,
        team: Uuid,
        month: Month,
    ) -> Result<TeamMonth, BillingError> {
        if self.teams.standing(reader, team).await?.is_none() {
            return Err(BillingError::NotFound("team"));
        }
        let agents = self.team_agents(team, month).await?;
        let mut teammates = Vec::with_capacity(agents.len());
        for (agent, spent_minor) in self.spent(&agents, month).await? {
            let budget = self
                .store
                .budget(&agent)
                .await
                .map_err(BillingError::internal)?;
            teammates.push(TeammateMonth {
                agent_user_id: agent,
                spent_minor,
                budget,
            });
        }
        teammates.sort_by(|a, b| {
            b.spent_minor
                .cmp(&a.spent_minor)
                .then_with(|| a.agent_user_id.as_ref().cmp(b.agent_user_id.as_ref()))
        });
        let total_minor = teammates.iter().map(|line| line.spent_minor).sum();
        let span = tracing::Span::current();
        span.record("teammates", teammates.len());
        span.record("total_minor", total_minor);
        Ok(TeamMonth {
            month,
            currency: Currency::Usd,
            teammates,
            total_minor,
            budget: self
                .store
                .team_budget(team)
                .await
                .map_err(BillingError::internal)?,
        })
    }

    /// Set or clear the teammate's own limit, for its team's owner or admins.
    #[tracing::instrument(name = "teammate.budget.set", skip_all, err(level = Level::INFO))]
    pub async fn set_budget(
        &self,
        admin: &MacroUserIdStr<'_>,
        agent: &MacroUserIdStr<'static>,
        budget: Option<Budget>,
    ) -> Result<(), BillingError> {
        let team = self.team(agent).await?;
        self.admin_of(admin, team, "teammate").await?;
        self.store
            .set_budget(agent, budget.as_ref())
            .await
            .map_err(BillingError::internal)?;
        // A changed limit is measured afresh: if it is still reached, work
        // from now on waits; if not, the teammate works again.
        let month = Month::of(self.clock.now().date_naive());
        self.store
            .clear_reached(std::slice::from_ref(agent), month.start)
            .await
            .map_err(BillingError::internal)?;
        self.forget_checks();
        Ok(())
    }

    /// Set or clear the team's limit on all its teammates, for its owner or
    /// admins.
    #[tracing::instrument(name = "teammate.budget.set_team", skip_all, err(level = Level::INFO))]
    pub async fn set_team_budget(
        &self,
        admin: &MacroUserIdStr<'_>,
        team: Uuid,
        budget: Option<Budget>,
    ) -> Result<(), BillingError> {
        self.admin_of(admin, team, "team").await?;
        self.store
            .set_team_budget(team, budget.as_ref())
            .await
            .map_err(BillingError::internal)?;
        let month = Month::of(self.clock.now().date_naive());
        let agents = self.team_agents(team, month).await?;
        self.store
            .clear_reached(&agents, month.start)
            .await
            .map_err(BillingError::internal)?;
        self.forget_checks();
        Ok(())
    }

    fn forget_checks(&self) {
        self.checks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        self.team_months
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    /// Each of the team's teammates' month so far, counted at most
    /// [`BUDGET_CHECK_TTL`] ago.
    async fn counted_team(&self, team: Uuid, month: Month) -> Result<Vec<Spent>, BillingError> {
        if let Some((at, of, totals)) = self
            .team_months
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&team)
            && at.elapsed() < BUDGET_CHECK_TTL
            && *of == month
        {
            return Ok(totals.clone());
        }
        let agents = self.team_agents(team, month).await?;
        let totals = self.spent(&agents, month).await?;
        self.team_months
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(team, (Instant::now(), month, totals.clone()));
        Ok(totals)
    }

    /// Where the teammate's month stands against its own limit and its
    /// team's: the one it is nearest, as a share.
    #[tracing::instrument(
        name = "teammate.budget.status",
        skip_all,
        fields(state = Empty, scope = Empty),
        err(level = Level::INFO)
    )]
    pub async fn status(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<BudgetStatus, BillingError> {
        let team = self.team(agent).await?;
        let month = Month::of(self.clock.now().date_naive());
        let own = self
            .spent(std::slice::from_ref(agent), month)
            .await?
            .first()
            .map_or(0, |(_, spent)| *spent);
        let mut limits = Vec::new();
        if let Some(budget) = self
            .store
            .budget(agent)
            .await
            .map_err(BillingError::internal)?
        {
            limits.push((BudgetScope::Teammate, own, budget.monthly_limit_minor));
        }
        if let Some(budget) = self
            .store
            .team_budget(team)
            .await
            .map_err(BillingError::internal)?
        {
            // The others as counted at most a minute ago; this teammate now.
            let others: i64 = self
                .counted_team(team, month)
                .await?
                .iter()
                .filter(|(teammate, _)| teammate != agent)
                .map(|(_, spent)| spent)
                .sum();
            limits.push((BudgetScope::Team, others + own, budget.monthly_limit_minor));
        }
        // The nearest limit: the highest share spent (spent / limit, compared
        // without division).
        let nearest = limits.into_iter().reduce(|a, b| {
            if i128::from(b.1) * i128::from(a.2) > i128::from(a.1) * i128::from(b.2) {
                b
            } else {
                a
            }
        });
        let status = match nearest {
            None => BudgetStatus {
                state: BudgetState::Open,
                scope: None,
                spent_minor: own,
                limit_minor: None,
                currency: Currency::Usd,
                resets_on: month.end,
            },
            Some((scope, spent, limit)) => BudgetStatus {
                state: if spent >= limit {
                    BudgetState::Reached
                } else if i128::from(spent) * 100
                    >= i128::from(limit) * i128::from(HEADS_UP_PERCENT)
                {
                    BudgetState::HeadsUp
                } else {
                    BudgetState::Open
                },
                scope: Some(scope),
                spent_minor: spent,
                limit_minor: Some(limit),
                currency: Currency::Usd,
                resets_on: month.end,
            },
        };
        let span = tracing::Span::current();
        span.record("state", tracing::field::debug(status.state));
        span.record("scope", tracing::field::debug(status.scope));
        Ok(status)
    }

    /// Whether the teammate may make another model call this month: a cap,
    /// never an approval. At a limit, a call whose wake was already running
    /// when the limit was reached goes on for up to [`FINISH_WITHIN`], so the
    /// work in hand finishes; any other waits. Reused for
    /// [`BUDGET_CHECK_TTL`] per teammate.
    #[tracing::instrument(
        name = "teammate.budget.check",
        skip_all,
        fields(cached = Empty, reached = Empty, finishing = Empty),
        err
    )]
    pub async fn gate(
        &self,
        agent: &MacroUserIdStr<'static>,
        wake: Option<WakeId>,
    ) -> Result<BudgetGate, BillingError> {
        let span = tracing::Span::current();
        let cached = self
            .checks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(agent.as_ref())
            .filter(|(at, _)| at.elapsed() < BUDGET_CHECK_TTL)
            .map(|(_, checked)| checked.clone());
        span.record("cached", cached.is_some());
        // Only the check that first finds the month's limit reached tells.
        let (checked, first) = match cached {
            Some(checked) => (checked, false),
            None => {
                let (checked, first) = self.check(agent).await?;
                self.checks
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .insert(
                        agent.as_ref().to_string(),
                        (Instant::now(), checked.clone()),
                    );
                (checked, first)
            }
        };
        let Checked::Reached {
            spent_minor,
            limit_minor,
            reached_at,
        } = checked
        else {
            span.record("reached", false);
            return Ok(BudgetGate::Open);
        };
        span.record("reached", true);
        let now = self.clock.now();
        let finishing = match wake {
            Some(wake) if now < reached_at + FINISH_WITHIN => self
                .wakes
                .wake(agent, wake)
                .await
                .map_err(BillingError::internal)?
                .is_some_and(|wake| wake.is_running(now) && wake.first_seen_at < reached_at),
            _ => false,
        };
        span.record("finishing", finishing);
        Ok(BudgetGate::Reached {
            month: Month::of(now.date_naive()),
            spent_minor,
            limit_minor,
            first,
            finishing,
        })
    }

    async fn check(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<(Checked, bool), BillingError> {
        let status = self.status(agent).await?;
        let now = self.clock.now();
        let month = Month::of(now.date_naive()).start;
        let (BudgetState::Reached, Some(limit_minor)) = (status.state, status.limit_minor) else {
            // Under its limits again (one raised, or the team smaller): the
            // next time it reaches one is news, and its moment new.
            self.store
                .clear_reached(std::slice::from_ref(agent), month)
                .await
                .map_err(BillingError::internal)?;
            return Ok((Checked::Open, false));
        };
        let (reached_at, first) = self
            .store
            .mark_reached(agent, month, now)
            .await
            .map_err(BillingError::internal)?;
        Ok((
            Checked::Reached {
                spent_minor: status.spent_minor,
                limit_minor,
                reached_at,
            },
            first,
        ))
    }
}
