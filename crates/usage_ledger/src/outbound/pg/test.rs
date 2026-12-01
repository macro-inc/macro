use chrono::{DateTime, TimeZone, Utc};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};

use super::*;
use crate::domain::models::{EntityRef, EntityType, IdempotencyKey, Sku};

const AGENT: &str = "macro|agent@example.com";
const OWNER: &str = "macro|owner@example.com";
const TEAM: Uuid = Uuid::from_u128(0x7ea);

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn at(day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, day, hour, minute, 0)
        .single()
        .unwrap()
}

fn usage(key: &str, sku: Sku, quantity: u64, when: DateTime<Utc>) -> NewUsage {
    NewUsage {
        key: IdempotencyKey::new(key).unwrap(),
        sku,
        quantity,
        occurred_at: when,
        team_id: None,
        user_id: user(OWNER),
        agent_user_id: Some(user(AGENT)),
        entity: EntityRef {
            entity_type: EntityType::Mailbox,
            entity_id: "m-1".to_string(),
        },
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("ledger"))
)]
async fn a_use_is_priced_once_and_a_repeated_key_records_nothing(pool: PgPool) {
    let ledger = PgUsageLedger::new(pool.clone());
    // 3 units at 0.5 cost (1.5, rounded half away from zero) and 2 charged.
    let first = ledger
        .record(usage("k1", Sku::MailMessageSent, 3, at(2, 10, 5)))
        .await
        .unwrap();
    assert_eq!(
        (
            first.cost_micros,
            first.price_micros,
            first.billable,
            first.pool,
            first.replayed
        ),
        (2, 6, true, Pool::TeammateBill, false)
    );
    let again = ledger
        .record(usage("k1", Sku::MailMessageSent, 3, at(2, 10, 5)))
        .await
        .unwrap();
    assert_eq!(
        again,
        RecordedUsage {
            replayed: true,
            ..first.clone()
        }
    );
    // A retry stamped a little later is the same use.
    let retried = ledger
        .record(usage("k1", Sku::MailMessageSent, 3, at(2, 10, 6)))
        .await
        .unwrap();
    assert_eq!(
        retried,
        RecordedUsage {
            replayed: true,
            ..first.clone()
        }
    );
    assert!(matches!(
        ledger
            .record(usage("k1", Sku::MailMessageSent, 4, at(2, 10, 5)))
            .await,
        Err(RecordError::Conflict)
    ));

    // The price in effect when it happened, not when it is recorded.
    let later = ledger
        .record(usage("k2", Sku::MailMessageSent, 3, at(2, 12, 0)))
        .await
        .unwrap();
    assert_eq!((later.cost_micros, later.price_micros), (3, 9));
    // A team's own price beats the list price.
    let team = ledger
        .record(NewUsage {
            team_id: Some(TEAM),
            ..usage("k3", Sku::MailMessageSent, 3, at(2, 12, 0))
        })
        .await
        .unwrap();
    assert_eq!((team.cost_micros, team.price_micros), (2, 3));

    let rows = sqlx::query!(
        r#"SELECT events, quantity::text AS "quantity!", cost_micros, price_micros, billable_price_micros
           FROM usage_rollup_hour WHERE team_id IS NULL ORDER BY hour"#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (
            rows[0].events,
            rows[0].quantity.as_str(),
            rows[0].cost_micros,
            rows[0].price_micros
        ),
        (1, "3", 2, 6)
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("ledger"))
)]
async fn only_a_priced_resellable_use_is_billable(pool: PgPool) {
    let ledger = PgUsageLedger::new(pool.clone());
    let unsold = ledger
        .record(usage("u1", Sku::MailInboxCreated, 1, at(2, 10, 0)))
        .await
        .unwrap();
    assert_eq!(
        (
            unsold.cost_micros,
            unsold.price_micros,
            unsold.billable,
            unsold.pool
        ),
        (10, 20, false, Pool::Absorbed)
    );
    let free = ledger
        .record(usage("u2", Sku::MailMessageRead, 2, at(2, 10, 0)))
        .await
        .unwrap();
    assert_eq!(
        (free.cost_micros, free.price_micros, free.billable),
        (14, 0, false)
    );
    assert!(matches!(
        ledger
            .record(usage(
                "u4",
                Sku::MailMessageSent,
                1,
                at(1, 0, 0) - chrono::TimeDelta::seconds(1)
            ))
            .await,
        Err(RecordError::Unpriced { .. })
    ));
    let billable: i64 = sqlx::query_scalar!(
        r#"SELECT COALESCE(SUM(billable_price_micros), 0)::bigint AS "sum!" FROM usage_rollup_hour"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(billable, 0);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("ledger"))
)]
async fn events_are_append_only(pool: PgPool) {
    let ledger = PgUsageLedger::new(pool.clone());
    let recorded = ledger
        .record(usage("a1", Sku::MailMessageSent, 1, at(2, 10, 0)))
        .await
        .unwrap();
    let changed = sqlx::query!(
        "UPDATE usage_event SET cost_micros = 0 WHERE id = $1",
        recorded.id
    )
    .execute(&pool)
    .await;
    assert!(changed.is_err(), "an update is refused");
    let deleted = sqlx::query!("DELETE FROM usage_event WHERE id = $1", recorded.id)
        .execute(&pool)
        .await;
    assert!(deleted.is_err(), "a delete is refused");
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("ledger"))
)]
async fn each_hour_sums_its_events_per_team_user_agent_and_sku(pool: PgPool) {
    let ledger = PgUsageLedger::new(pool.clone());
    for (key, when, team) in [
        ("t1", at(2, 9, 59), Some(TEAM)),
        ("t2", at(2, 9, 30), Some(TEAM)),
        ("t3", at(2, 9, 0), None),
        ("t4", at(2, 10, 0), Some(TEAM)),
    ] {
        ledger
            .record(NewUsage {
                team_id: team,
                ..usage(key, Sku::MailMessageSent, 2, when)
            })
            .await
            .unwrap();
    }
    let rows = sqlx::query!(
        r#"SELECT team_id, hour, events, quantity::text AS "quantity!", cost_micros, price_micros, billable_price_micros
           FROM usage_rollup_hour ORDER BY hour, team_id NULLS FIRST"#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    // t1 and t2 share the team's 9:00 hour, at the team's price (cost 1,
    // price 2 each); t3 has no team, at the list price (cost 1, price 4).
    assert_eq!(
        rows.iter()
            .map(|row| (
                row.team_id,
                row.hour,
                row.events,
                row.quantity.as_str(),
                row.cost_micros,
                row.price_micros,
                row.billable_price_micros
            ))
            .collect::<Vec<_>>(),
        vec![
            (None, at(2, 9, 0), 1, "2", 1, 4, 4),
            (Some(TEAM), at(2, 9, 0), 2, "4", 2, 4, 4),
            (Some(TEAM), at(2, 10, 0), 1, "2", 1, 2, 2),
        ]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("ledger"))
)]
async fn a_sku_with_no_row_is_unknown(pool: PgPool) {
    let ledger = PgUsageLedger::new(pool.clone());
    // A SKU whose row is gone (its migration has not run).
    sqlx::query!("DELETE FROM usage_price WHERE sku = 'mail.message.read'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!("DELETE FROM usage_sku WHERE sku = 'mail.message.read'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        ledger
            .record(usage("u5", Sku::MailMessageRead, 1, at(2, 10, 0)))
            .await,
        Err(RecordError::UnknownSku(Sku::MailMessageRead))
    ));
}
