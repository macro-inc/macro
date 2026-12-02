use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use agent_wake::WakeId;
use chrono::TimeZone;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;
use crate::{
    domain::{
        models::{BillingError, TeamStanding, WakeStamp},
        ports::{Clock, Teams, UsageCost, WakeLedger},
        spending::{
            BudgetGate, BudgetScope, BudgetState, Currency, FINISH_WITHIN, Month, TeammateSpending,
        },
    },
    outbound::pg_wake_ledger::PgWakeLedger,
};

const AGENT: &str = "macro|agent@example.com";
const OTHER: &str = "macro|other@example.com";
const OWNER: &str = "macro|owner@example.com";
const MEMBER: &str = "macro|member@example.com";
const STRANGER: &str = "macro|stranger@example.com";
const TEAM: Uuid = Uuid::from_u128(0x7ea);

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn at(day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, day, hour, minute, 0)
        .single()
        .unwrap()
}

#[derive(Clone)]
struct At(Arc<Mutex<DateTime<Utc>>>);

impl At {
    fn set(&self, now: DateTime<Utc>) {
        *self.0.lock().unwrap() = now;
    }
}

impl Clock for At {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}

/// [`TEAM`]: its owner, a member, and two teammates; the stranger is on no
/// team.
#[derive(Clone)]
struct Team;

impl Teams for Team {
    async fn team_of(&self, agent: &MacroUserIdStr<'_>) -> Result<Option<Uuid>, rootcause::Report> {
        Ok(matches!(agent.as_ref(), AGENT | OTHER).then_some(TEAM))
    }

    async fn standing(
        &self,
        person: &MacroUserIdStr<'_>,
        team_id: Uuid,
    ) -> Result<Option<TeamStanding>, rootcause::Report> {
        Ok(match (person.as_ref(), team_id == TEAM) {
            (OWNER, true) => Some(TeamStanding::Admin),
            (MEMBER | AGENT | OTHER, true) => Some(TeamStanding::Member),
            _ => None,
        })
    }

    async fn teammates_of(
        &self,
        team_id: Uuid,
    ) -> Result<Vec<MacroUserIdStr<'static>>, rootcause::Report> {
        Ok(if team_id == TEAM {
            vec![user(AGENT), user(OTHER)]
        } else {
            Vec::new()
        })
    }
}

/// A period asked for: from, to.
type Period = (DateTime<Utc>, DateTime<Utc>);

/// Usage as `ai_billing` would count it: cents per teammate, and every
/// period asked for.
#[derive(Clone, Default)]
struct Usage {
    cents: Arc<Mutex<HashMap<String, i64>>>,
    asked: Arc<Mutex<Vec<Period>>>,
}

impl Usage {
    fn spend(&self, agent: &str, cents: i64) {
        *self
            .cents
            .lock()
            .unwrap()
            .entry(agent.to_string())
            .or_default() += cents;
    }
}

impl UsageCost for Usage {
    async fn cost_cents(
        &self,
        agents: &[MacroUserIdStr<'static>],
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<(MacroUserIdStr<'static>, i64)>, rootcause::Report> {
        self.asked.lock().unwrap().push((from, to));
        let cents = self.cents.lock().unwrap();
        Ok(agents
            .iter()
            .filter_map(|agent| {
                cents
                    .get(agent.as_ref())
                    .map(|spent| (agent.clone(), *spent))
            })
            .collect())
    }
}

type Spending = TeammateSpending<PgSpendingStore, Team, Usage, PgWakeLedger, At>;

fn spending(pool: &PgPool, now: DateTime<Utc>) -> (Spending, Usage, At) {
    let usage = Usage::default();
    let clock = At(Arc::new(Mutex::new(now)));
    (
        TeammateSpending::new(
            PgSpendingStore::new(pool.clone()),
            Team,
            usage.clone(),
            PgWakeLedger::new(pool.clone()),
            clock.clone(),
        ),
        usage,
        clock,
    )
}

fn usd(cents: i64) -> Option<Budget> {
    Some(Budget::new(cents).unwrap())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("team", "spending"))
)]
async fn the_team_month_counts_its_teammates_from_the_month_start(pool: PgPool) {
    let (spending, usage, _) = spending(&pool, at(21, 12, 0));
    usage.spend(AGENT, 1_234);
    usage.spend(OTHER, 66);
    // A teammate removed this month still counts: its wakes were on the team.
    let gone = "macro|gone@example.com";
    PgWakeLedger::new(pool.clone())
        .stamp(
            &WakeStamp {
                wake: WakeId(Uuid::from_u128(9)),
                agent: user(gone),
                team_id: TEAM,
            },
            at(2, 9, 0),
        )
        .await
        .unwrap();
    usage.spend(gone, 100);

    let month = spending
        .team_month(&user(MEMBER), TEAM, Month::of(at(21, 0, 0).date_naive()))
        .await
        .unwrap();
    assert_eq!(month.currency, Currency::Usd);
    assert_eq!(month.total_minor, 1_400);
    assert_eq!(
        month
            .teammates
            .iter()
            .map(|line| (line.agent_user_id.as_ref(), line.spent_minor))
            .collect::<Vec<_>>(),
        vec![(AGENT, 1_234), (gone, 100), (OTHER, 66)]
    );
    // Counted from the month's first instant up to now.
    assert_eq!(
        usage.asked.lock().unwrap().last().copied(),
        Some((at(1, 0, 0), at(21, 12, 0)))
    );

    assert!(matches!(
        spending
            .team_month(&user(STRANGER), TEAM, Month::of(at(21, 0, 0).date_naive()))
            .await,
        Err(BillingError::NotFound("team"))
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("team", "spending"))
)]
async fn only_owners_and_admins_set_limits(pool: PgPool) {
    let (spending, _, _) = spending(&pool, at(21, 12, 0));
    assert!(matches!(
        spending
            .set_budget(&user(MEMBER), &user(AGENT), usd(5_000))
            .await,
        Err(BillingError::Forbidden(_))
    ));
    assert!(matches!(
        spending
            .set_team_budget(&user(STRANGER), TEAM, usd(5_000))
            .await,
        Err(BillingError::NotFound("team"))
    ));
    assert!(Budget::new(0).is_err());
    spending
        .set_budget(&user(OWNER), &user(AGENT), usd(5_000))
        .await
        .unwrap();
    assert_eq!(
        PgSpendingStore::new(pool.clone())
            .budget(&user(AGENT))
            .await
            .unwrap(),
        usd(5_000)
    );
    spending
        .set_budget(&user(OWNER), &user(AGENT), None)
        .await
        .unwrap();
    assert_eq!(
        PgSpendingStore::new(pool.clone())
            .budget(&user(AGENT))
            .await
            .unwrap(),
        None
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("team", "spending"))
)]
async fn the_nearest_limit_warns_at_80_percent_and_caps_at_100(pool: PgPool) {
    let (spending, usage, _) = spending(&pool, at(21, 12, 0));
    let agent = user(AGENT);
    assert_eq!(
        spending.status(&agent).await.unwrap().state,
        BudgetState::Open
    );
    spending
        .set_budget(&user(OWNER), &agent, usd(10_000))
        .await
        .unwrap();
    spending
        .set_team_budget(&user(OWNER), TEAM, usd(20_000))
        .await
        .unwrap();
    usage.spend(AGENT, 7_000);
    usage.spend(OTHER, 9_000);
    // Own: 70%; team: 16,000 of 20,000 = 80%, the nearer.
    let status = spending.status(&agent).await.unwrap();
    assert_eq!(status.state, BudgetState::HeadsUp);
    assert_eq!(status.scope, Some(BudgetScope::Team));
    assert_eq!(
        (status.spent_minor, status.limit_minor),
        (16_000, Some(20_000))
    );
    assert_eq!(
        status.resets_on,
        at(1, 0, 0).date_naive() + chrono::Months::new(1)
    );
    usage.spend(AGENT, 3_000);
    let status = spending.status(&agent).await.unwrap();
    assert_eq!(status.state, BudgetState::Reached);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("team", "spending"))
)]
async fn at_the_limit_only_the_work_in_hand_finishes_for_half_an_hour(pool: PgPool) {
    let (spending, usage, clock) = spending(&pool, at(21, 11, 50));
    let agent = user(AGENT);
    let ledger = PgWakeLedger::new(pool.clone());
    let wake = |id: u128| WakeStamp {
        wake: WakeId(Uuid::from_u128(id)),
        agent: agent.clone(),
        team_id: TEAM,
    };
    ledger.stamp(&wake(1), at(21, 11, 50)).await.unwrap();
    ledger.stamp(&wake(3), at(21, 11, 55)).await.unwrap();
    ledger
        .finish(&agent, WakeId(Uuid::from_u128(3)), at(21, 11, 56))
        .await
        .unwrap();
    spending
        .set_budget(&user(OWNER), &agent, usd(1_000))
        .await
        .unwrap();
    assert_eq!(
        spending
            .gate(&agent, Some(WakeId(Uuid::from_u128(1))))
            .await
            .unwrap(),
        BudgetGate::Open
    );

    usage.spend(AGENT, 1_000);
    clock.set(at(21, 12, 0));
    // Forget the cached open check, as a minute passing would.
    spending
        .set_budget(&user(OWNER), &agent, usd(1_000))
        .await
        .unwrap();
    ledger.stamp(&wake(1), at(21, 11, 59)).await.unwrap();
    // The check that finds the limit reached is the first, and only it.
    assert_eq!(
        spending
            .gate(&agent, Some(WakeId(Uuid::from_u128(1))))
            .await
            .unwrap(),
        BudgetGate::Reached {
            month: Month::of(at(21, 0, 0).date_naive()),
            spent_minor: 1_000,
            limit_minor: 1_000,
            first: true,
            finishing: true
        }
    );
    // A wake that starts after the limit, a finished one and no wake at all
    // wait for the next month.
    ledger.stamp(&wake(2), at(21, 12, 1)).await.unwrap();
    for other in [Some(2), Some(3), None] {
        assert_eq!(
            spending
                .gate(&agent, other.map(|id| WakeId(Uuid::from_u128(id))))
                .await
                .unwrap(),
            BudgetGate::Reached {
                month: Month::of(at(21, 0, 0).date_naive()),
                spent_minor: 1_000,
                limit_minor: 1_000,
                first: false,
                finishing: false
            }
        );
    }
    // The work in hand goes on up to half an hour past the limit, no longer.
    ledger.stamp(&wake(1), at(21, 12, 25)).await.unwrap();
    clock.set(at(21, 12, 0) + FINISH_WITHIN - chrono::TimeDelta::minutes(1));
    assert!(matches!(
        spending
            .gate(&agent, Some(WakeId(Uuid::from_u128(1))))
            .await
            .unwrap(),
        BudgetGate::Reached {
            finishing: true,
            ..
        }
    ));
    clock.set(at(21, 12, 0) + FINISH_WITHIN + chrono::TimeDelta::minutes(1));
    assert!(matches!(
        spending
            .gate(&agent, Some(WakeId(Uuid::from_u128(1))))
            .await
            .unwrap(),
        BudgetGate::Reached {
            finishing: false,
            ..
        }
    ));

    // A raised limit opens it again, and the next reach is news again.
    spending
        .set_budget(&user(OWNER), &agent, usd(5_000))
        .await
        .unwrap();
    assert_eq!(spending.gate(&agent, None).await.unwrap(), BudgetGate::Open);
    usage.spend(AGENT, 4_000);
    spending
        .set_budget(&user(OWNER), &agent, usd(5_000))
        .await
        .unwrap();
    assert!(matches!(
        spending.gate(&agent, None).await.unwrap(),
        BudgetGate::Reached { first: true, .. }
    ));
}

/// Every reach the cap told.
#[derive(Clone, Default)]
struct Told(Arc<Mutex<Vec<(String, i64, i64)>>>);

impl crate::domain::ports::ReachedLog for Told {
    async fn reached(
        &self,
        agent: &MacroUserIdStr<'static>,
        team_id: Uuid,
        month: NaiveDate,
        spent_minor: i64,
        limit_minor: i64,
    ) -> Result<(), rootcause::Report> {
        assert_eq!(team_id, TEAM);
        assert_eq!(month, at(1, 0, 0).date_naive());
        self.0
            .lock()
            .unwrap()
            .push((agent.as_ref().to_string(), spent_minor, limit_minor));
        Ok(())
    }
}

type Cap = crate::domain::cap::TeammateCap<PgSpendingStore, Team, Usage, PgWakeLedger, At, Told>;

/// The cap over a spending of `pool` at `now`, with what it tells.
fn cap(pool: &PgPool, now: DateTime<Utc>) -> (Cap, Arc<Spending>, Usage, At, Told) {
    let (spending, usage, clock) = spending(pool, now);
    let spending = Arc::new(spending);
    let told = Told::default();
    let cap = crate::domain::cap::TeammateCap::new(
        Arc::clone(&spending),
        Arc::new(crate::domain::service::TeammateWakes::new(
            PgWakeLedger::new(pool.clone()),
            clock.clone(),
        )),
        told.clone(),
    );
    (cap, spending, usage, clock, told)
}

async fn stamped(pool: &PgPool, wake: WakeId) -> Option<crate::domain::models::Wake> {
    PgWakeLedger::new(pool.clone())
        .wake(&user(AGENT), wake)
        .await
        .unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("team", "spending"))
)]
async fn the_cap_lets_the_work_in_hand_finish_and_tells_once(pool: PgPool) {
    use crate::domain::ports::{CapCall, CapRefusal, SpendingCap};
    let (cap, spending, usage, clock, told) = cap(&pool, at(21, 12, 0));
    let agent = user(AGENT);
    let call = |wake: Option<WakeId>| CapCall {
        agent: &agent,
        team_id: TEAM,
        wake,
    };
    let running = WakeId(Uuid::from_u128(1));
    spending
        .set_budget(&user(OWNER), &agent, usd(1_000))
        .await
        .unwrap();
    // Under the limit: the call goes ahead and starts its wake, now.
    assert_eq!(cap.check(call(Some(running))).await, Ok(()));
    assert_eq!(
        stamped(&pool, running).await.unwrap().first_seen_at,
        at(21, 12, 0)
    );

    // Later, the month reaches the limit.
    clock.set(at(21, 12, 5));
    usage.spend(AGENT, 1_000);
    spending
        .set_budget(&user(OWNER), &agent, usd(1_000))
        .await
        .unwrap();
    clock.set(at(21, 12, 6));
    // The wake that was running goes on, and is stamped.
    assert_eq!(cap.check(call(Some(running))).await, Ok(()));
    assert_eq!(
        stamped(&pool, running).await.unwrap().last_seen_at,
        at(21, 12, 6)
    );
    clock.set(at(21, 12, 7));
    assert_eq!(cap.check(call(None)).await, Err(CapRefusal::Reached));
    assert_eq!(
        *told.0.lock().unwrap(),
        vec![(AGENT.to_string(), 1_000, 1_000)]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("team", "spending"))
)]
async fn a_new_wake_whose_first_call_finds_the_limit_reached_is_refused(pool: PgPool) {
    use crate::domain::ports::{CapCall, CapRefusal, SpendingCap};
    let (cap, spending, usage, clock, told) = cap(&pool, at(21, 12, 0));
    let agent = user(AGENT);
    spending
        .set_budget(&user(OWNER), &agent, usd(1_000))
        .await
        .unwrap();
    usage.spend(AGENT, 1_000);
    clock.set(at(21, 12, 1));
    // Its first call is the check that finds the limit reached: the new
    // wake is new work, not work in hand, and is never started.
    let new = WakeId(Uuid::from_u128(2));
    assert_eq!(
        cap.check(CapCall {
            agent: &agent,
            team_id: TEAM,
            wake: Some(new),
        })
        .await,
        Err(CapRefusal::Reached)
    );
    assert!(stamped(&pool, new).await.is_none());
    clock.set(at(21, 12, 2));
    assert_eq!(
        cap.check(CapCall {
            agent: &agent,
            team_id: TEAM,
            wake: Some(new),
        })
        .await,
        Err(CapRefusal::Reached)
    );
    assert_eq!(told.0.lock().unwrap().len(), 1);
}
