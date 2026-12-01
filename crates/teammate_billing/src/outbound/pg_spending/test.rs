use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use chrono::TimeZone;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;
use crate::{
    domain::{
        models::{BillingError, WakeId, WakeStamp},
        ports::{Clock, UsageCost, WakeLedger},
        spending::{BudgetGate, BudgetScope, BudgetState, FINISH_WITHIN, Month, TeammateSpending},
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
    ) -> Result<Vec<(String, i64)>, rootcause::Report> {
        self.asked.lock().unwrap().push((from, to));
        let cents = self.cents.lock().unwrap();
        Ok(agents
            .iter()
            .filter_map(|agent| {
                cents
                    .get(agent.as_ref())
                    .map(|spent| (agent.as_ref().to_string(), *spent))
            })
            .collect())
    }
}

type Spending = TeammateSpending<PgSpendingStore, Usage, PgWakeLedger, At>;

fn spending(pool: &PgPool, now: DateTime<Utc>) -> (Spending, Usage, At) {
    let usage = Usage::default();
    let clock = At(Arc::new(Mutex::new(now)));
    (
        TeammateSpending::new(
            PgSpendingStore::new(pool.clone()),
            usage.clone(),
            PgWakeLedger::new(pool.clone()),
            clock.clone(),
        ),
        usage,
        clock,
    )
}

fn usd(cents: i64) -> Option<Budget> {
    Some(Budget::new(cents, "USD").unwrap())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("spending"))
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
    assert_eq!(month.currency, "USD");
    assert_eq!(month.total_minor, 1_400);
    assert_eq!(
        month
            .teammates
            .iter()
            .map(|line| (line.agent_user_id.as_str(), line.spent_minor))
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
    fixtures(path = "../../../fixtures", scripts("spending"))
)]
async fn only_owners_and_admins_set_limits_in_dollars(pool: PgPool) {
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
    assert!(Budget::new(5_000, "EUR").is_err());
    assert!(Budget::new(0, "USD").is_err());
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
    fixtures(path = "../../../fixtures", scripts("spending"))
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
    fixtures(path = "../../../fixtures", scripts("spending"))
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
