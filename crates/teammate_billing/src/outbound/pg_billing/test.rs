use std::sync::{Arc, Mutex};

use chrono::TimeZone;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;
use crate::domain::{
    bills::{BudgetGate, TeammateBills},
    models::BillingError,
    ports::Clock,
    pricing::Month,
};

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

const AGENT: &str = "macro|agent@example.com";
const OWNER: &str = "macro|owner@example.com";
const MEMBER: &str = "macro|member@example.com";
const STRANGER: &str = "macro|stranger@example.com";

#[derive(Clone)]
struct At(Arc<Mutex<DateTime<Utc>>>);

impl Clock for At {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}

fn bills(pool: &PgPool) -> TeammateBills<PgBillingStore, At> {
    bills_on(pool, 2026, 11, 21)
}

/// Bills with the clock at noon UTC on a day.
fn bills_on(pool: &PgPool, year: i32, month: u32, day: u32) -> TeammateBills<PgBillingStore, At> {
    let now = Utc
        .with_ymd_and_hms(year, month, day, 12, 0, 0)
        .single()
        .unwrap();
    TeammateBills::new(
        PgBillingStore::new(pool.clone()),
        At(Arc::new(Mutex::new(now))),
    )
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("billing"))
)]
async fn a_month_prices_runtime_minutes_at_the_list_price(pool: PgPool) {
    let bills = bills(&pool);
    let november = Month::parse("2026-11").unwrap();
    let month = bills
        .monthly(&user(MEMBER), &user(AGENT), november)
        .await
        .unwrap();
    assert_eq!(
        month.bill.agent_minutes, 120,
        "the typed entry is not billed"
    );
    assert_eq!(month.bill.total_minor, 3000, "two hours at $15");
    assert_eq!(month.days.len(), 2);
    // $30 over the last seven days is about $4.29 a day, for the 9 days left.
    assert_eq!(month.forecast_minor, Some(3000 + (3000 * 9 + 3) / 7));
    assert!(matches!(
        bills.monthly(&user(STRANGER), &user(AGENT), november).await,
        Err(BillingError::NotFound(_))
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("billing"))
)]
async fn a_team_price_overrides_the_list_price(pool: PgPool) {
    sqlx::query!(
        r#"INSERT INTO teammate_price (id, team_id, kind, rate_minor_per_hour, currency, effective_from)
           VALUES ($1, '00000000-0000-0000-0000-0000000007ea', 'agent', 1000, 'USD', '2026-11-01T00:00:00Z')"#,
        Uuid::now_v7(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let month = bills(&pool)
        .monthly(&user(OWNER), &user(AGENT), Month::parse("2026-11").unwrap())
        .await
        .unwrap();
    assert_eq!(month.bill.total_minor, 2000);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("billing"))
)]
async fn a_budget_caps_the_brain_and_tells_once_a_month(pool: PgPool) {
    let bills = bills(&pool);
    assert_eq!(bills.gate(&user(AGENT)).await.unwrap(), BudgetGate::Open);
    assert!(matches!(
        bills
            .set_budget(
                &user(MEMBER),
                &user(AGENT),
                Some(Budget::new(2000, "USD").unwrap())
            )
            .await,
        Err(BillingError::Forbidden(_))
    ));
    assert!(matches!(
        bills
            .set_budget(
                &user(OWNER),
                &user(AGENT),
                Some(Budget::new(2000, "EUR").unwrap())
            )
            .await,
        Err(BillingError::InvalidInput(_))
    ));
    bills
        .set_budget(
            &user(OWNER),
            &user(AGENT),
            Some(Budget::new(2000, "USD").unwrap()),
        )
        .await
        .unwrap();
    assert_eq!(
        bills.gate(&user(AGENT)).await.unwrap(),
        BudgetGate::Reached {
            spent_minor: 3000,
            limit_minor: 2000,
            first: true
        }
    );
    // The next check is cached and never tells again.
    assert_eq!(
        bills.gate(&user(AGENT)).await.unwrap(),
        BudgetGate::Reached {
            spent_minor: 3000,
            limit_minor: 2000,
            first: false
        }
    );
    bills
        .set_budget(&user(OWNER), &user(AGENT), None)
        .await
        .unwrap();
    assert_eq!(bills.gate(&user(AGENT)).await.unwrap(), BudgetGate::Open);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("billing"))
)]
async fn reconciliation_compares_segments_entries_and_usage(pool: PgPool) {
    let wake = Uuid::from_u128(0xf2);
    let started = Utc
        .with_ymd_and_hms(2026, 11, 21, 9, 0, 0)
        .single()
        .unwrap();
    sqlx::query!(
        r#"INSERT INTO teammate_wake (id, agent_user_id, team_id, first_seen_at, last_seen_at, settled_at)
           VALUES ($1, $2, '00000000-0000-0000-0000-0000000007ea', $3::timestamptz, $3::timestamptz + interval '30 minutes', now())"#,
        wake,
        AGENT,
        started,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO teammate_wake_segment (wake_id, started_at, ended_at, agent_user_id, entry_date, entry_id, logged_at)
           VALUES ($1, $2::timestamptz, $2::timestamptz + interval '30 minutes', $3, '2026-11-21', '00000000-0000-0000-0000-0000000000e2', now())"#,
        wake,
        started,
        AGENT,
    )
    .execute(&pool)
    .await
    .unwrap();
    for entity in [Some(wake), None] {
        sqlx::query!(
            r#"INSERT INTO ai_usage (id, feature, user_id, entity, model, input_tokens, output_tokens, total, created_at)
               VALUES ($1, 'agent_session', $2, $3, 'claude', 10, 10, 0.5, $4)"#,
            Uuid::now_v7(),
            AGENT,
            entity,
            started + chrono::TimeDelta::minutes(5),
        )
        .execute(&pool)
        .await
        .unwrap();
    }

    let day = NaiveDate::from_ymd_opt(2026, 11, 21).unwrap();
    let days = bills(&pool).reconcile(day).await.unwrap();
    assert_eq!(days.len(), 1);
    let reconciled = &days[0];
    assert_eq!(reconciled.segment_seconds, 1800);
    assert_eq!(reconciled.drift_minutes(), 0);
    assert_eq!(
        (reconciled.usage_rows, reconciled.unmatched_usage_rows),
        (2, 1)
    );
    assert!((reconciled.model_cost - 1.0).abs() < 1e-6);
    let kept: i64 = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM teammate_billing_day"#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, 1);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("billing"))
)]
async fn computer_time_is_priced_by_its_size_from_december(pool: PgPool) {
    let host = Uuid::now_v7();
    let computer = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO hosted_runtime_host (id, name, awake_capacity_units, sold_capacity_units) VALUES ($1, 'host-1', 8, 8)",
        host,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO hosted_runtime (
            id, team_id, name, size, vcpus, memory_gib, disk_gib, catalog_entry,
            purchase_key, host_id, state, created_by, agent_user_id
        )
        VALUES ($1, '00000000-0000-0000-0000-0000000007ea', 'Computer', 'large', 8, 16, 160,
                'large@2026-11', 'buy-1', $2, '{}', $3, $4)
        "#,
        computer,
        host,
        OWNER,
        AGENT,
    )
    .execute(&pool)
    .await
    .unwrap();
    // Awake all of two hours on Nov 30 (included then) and two on Dec 2.
    sqlx::query!(
        r#"
        INSERT INTO hosted_runtime_awake_hour (computer_id, hour, minutes)
        SELECT $1, hour, ~B'0'::bit(60)
        FROM unnest(ARRAY[
            '2026-11-30T10:00:00Z', '2026-11-30T11:00:00Z',
            '2026-12-02T10:00:00Z', '2026-12-02T11:00:00Z'
        ]::timestamptz[]) AS hour
        "#,
        computer,
    )
    .execute(&pool)
    .await
    .unwrap();
    let bills = bills(&pool);
    let november = bills
        .monthly(
            &user(MEMBER),
            &user(AGENT),
            Month::parse("2026-11").unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            november.bill.computer_minutes,
            november.bill.computer_cost_minor
        ),
        (120, 0)
    );
    // December is priced at the rates in effect in December.
    let december = bills_on(&pool, 2026, 12, 3)
        .monthly(
            &user(MEMBER),
            &user(AGENT),
            Month::parse("2026-12").unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(december.bill.computers.len(), 1);
    assert_eq!(
        (
            december.bill.computers[0].size,
            december.bill.computers[0].minutes,
            december.bill.computers[0].cost_minor
        ),
        (ComputerSize::Large, 120, 84),
        "two hours at $0.42"
    );
    assert_eq!(december.prices.computer.standard.rate_minor_per_hour, 21);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("billing"))
)]
async fn a_working_hours_rates_are_for_people_on_the_team(pool: PgPool) {
    let team = Uuid::parse_str("00000000-0000-0000-0000-0000000007ea").unwrap();
    let bills = bills(&pool);
    // The clock is in November: computer time is still included.
    let rates = bills.rates(&user(MEMBER), team).await.unwrap();
    assert_eq!(rates.currency, "USD");
    assert_eq!(
        rates
            .sizes
            .iter()
            .map(|rate| rate.total_minor)
            .collect::<Vec<_>>(),
        vec![1500, 1500, 1500]
    );
    sqlx::query!(
        r#"INSERT INTO teammate_price (id, team_id, kind, computer_size, rate_minor_per_hour, currency, effective_from)
           VALUES ($1, $2, 'computer', NULL, 10, 'USD', '2026-11-01T00:00:00Z')"#,
        Uuid::now_v7(),
        team,
    )
    .execute(&pool)
    .await
    .unwrap();
    let december = bills_on(&pool, 2026, 12, 2);
    // The team's own computer price, for every size, wins over the list's.
    assert_eq!(
        december
            .rates(&user(MEMBER), team)
            .await
            .unwrap()
            .sizes
            .iter()
            .map(|rate| (rate.size, rate.agent_minor, rate.computer_minor))
            .collect::<Vec<_>>(),
        vec![
            (ComputerSize::Standard, 1500, 10),
            (ComputerSize::Large, 1500, 10),
            (ComputerSize::Xl, 1500, 10),
        ]
    );
    assert!(matches!(
        bills.rates(&user(STRANGER), team).await,
        Err(BillingError::NotFound(_))
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("billing"))
)]
async fn running_work_counts_the_same_on_costs_the_team_page_and_the_cap(pool: PgPool) {
    // A wake running since 11:00 (the clock is at 12:00 on Nov 21), not
    // settled yet: an hour on top of the two settled.
    sqlx::query!(
        r#"INSERT INTO teammate_wake (id, agent_user_id, team_id, first_seen_at, last_seen_at)
           VALUES ($1, $2, '00000000-0000-0000-0000-0000000007ea', '2026-11-21T11:00:00Z', '2026-11-21T12:00:00Z')"#,
        Uuid::now_v7(),
        AGENT,
    )
    .execute(&pool)
    .await
    .unwrap();
    let team = Uuid::parse_str("00000000-0000-0000-0000-0000000007ea").unwrap();
    let bills = bills(&pool);
    let november = Month::parse("2026-11").unwrap();
    let month = bills
        .monthly(&user(MEMBER), &user(AGENT), november)
        .await
        .unwrap();
    assert_eq!(month.running_agent_minutes, 60);
    assert_eq!(month.bill.agent_minutes, 180);
    assert_eq!(month.bill.total_minor, 4500, "three hours at $15");
    let today = month.days.last().unwrap();
    assert_eq!(
        (today.date.to_string().as_str(), today.agent_minutes),
        ("2026-11-21", 90)
    );

    let page = bills
        .team_monthly(&user(MEMBER), team, november)
        .await
        .unwrap();
    assert_eq!(page.teammates.len(), 1);
    assert_eq!(page.teammates[0].bill, month.bill);
    assert_eq!(page.total_minor, 4500);

    bills
        .set_budget(
            &user(OWNER),
            &user(AGENT),
            Some(Budget::new(4500, "USD").unwrap()),
        )
        .await
        .unwrap();
    assert_eq!(
        bills.gate(&user(AGENT)).await.unwrap(),
        BudgetGate::Reached {
            spent_minor: 4500,
            limit_minor: 4500,
            first: true
        }
    );
    // An October stretch still waiting to be written is October's, never
    // November's.
    let october_wake = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO teammate_wake (id, agent_user_id, team_id, first_seen_at, last_seen_at, settled_at)
           VALUES ($1, $2, '00000000-0000-0000-0000-0000000007ea', '2026-10-30T10:00:00Z', '2026-10-30T12:00:00Z', '2026-10-30T12:30:00Z')"#,
        october_wake,
        AGENT,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO teammate_wake_segment (wake_id, started_at, ended_at, agent_user_id, entry_date, entry_id)
           VALUES ($1, '2026-10-30T10:00:00Z', '2026-10-30T12:00:00Z', $2, '2026-10-30', $3)"#,
        october_wake,
        AGENT,
        Uuid::now_v7(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let clipped = bills_on(&pool, 2026, 11, 21)
        .monthly(&user(MEMBER), &user(AGENT), november)
        .await
        .unwrap();
    assert_eq!(clipped.running_agent_minutes, 60);

    // A past month has nothing running.
    let october = bills
        .monthly(
            &user(MEMBER),
            &user(AGENT),
            Month::parse("2026-10").unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        (october.running_agent_minutes, october.bill.total_minor),
        (0, 0)
    );
    assert!(matches!(
        bills.team_monthly(&user(STRANGER), team, november).await,
        Err(BillingError::NotFound(_))
    ));

    // A teammate that left the team mid-month still counts on its month.
    sqlx::query!("DELETE FROM team_agents WHERE user_id = $1", AGENT)
        .execute(&pool)
        .await
        .unwrap();
    let left = bills
        .team_monthly(&user(MEMBER), team, november)
        .await
        .unwrap();
    assert_eq!(left.total_minor, 4500);
}
