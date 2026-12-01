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
    let now = Utc
        .with_ymd_and_hms(2026, 11, 21, 12, 0, 0)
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
