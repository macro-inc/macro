use chrono::{DateTime, TimeDelta, TimeZone, Utc};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};

use super::*;
use usage_ledger_core::models::{EntityRef, EntityType, IdempotencyKey, Sku};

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
    fixtures(path = "../../fixtures", scripts("ledger"))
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
    fixtures(path = "../../fixtures", scripts("ledger"))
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
                at(1, 0, 0) - TimeDelta::seconds(1)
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
    fixtures(path = "../../fixtures", scripts("ledger"))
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
    fixtures(path = "../../fixtures", scripts("ledger"))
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
    fixtures(path = "../../fixtures", scripts("ledger"))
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

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("ledger"))
)]
async fn a_retry_stamped_to_the_nanosecond_is_the_same_use(pool: PgPool) {
    let ledger = PgUsageLedger::new(pool.clone());
    let when = at(2, 10, 0) + TimeDelta::nanoseconds(123_456_789);
    let first = ledger
        .record(usage("n1", Sku::MailMessageSent, 1, when))
        .await
        .unwrap();
    let again = ledger
        .record(usage("n1", Sku::MailMessageSent, 1, when))
        .await
        .unwrap();
    assert_eq!(
        again,
        RecordedUsage {
            replayed: true,
            ..first
        }
    );
    let stored = sqlx::query_scalar!("SELECT occurred_at FROM usage_event")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, at(2, 10, 0) + TimeDelta::microseconds(123_456));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("ledger"))
)]
async fn a_key_billed_to_someone_else_is_a_conflict(pool: PgPool) {
    let ledger = PgUsageLedger::new(pool.clone());
    ledger
        .record(usage("c1", Sku::MailMessageSent, 1, at(2, 10, 0)))
        .await
        .unwrap();
    for other in [
        NewUsage {
            team_id: Some(TEAM),
            ..usage("c1", Sku::MailMessageSent, 1, at(2, 10, 0))
        },
        NewUsage {
            agent_user_id: None,
            ..usage("c1", Sku::MailMessageSent, 1, at(2, 10, 0))
        },
        NewUsage {
            user_id: user(AGENT),
            ..usage("c1", Sku::MailMessageSent, 1, at(2, 10, 0))
        },
        NewUsage {
            entity: EntityRef {
                entity_type: EntityType::Mailbox,
                entity_id: "m-2".to_string(),
            },
            ..usage("c1", Sku::MailMessageSent, 1, at(2, 10, 0))
        },
    ] {
        assert!(
            matches!(ledger.record(other).await, Err(RecordError::Conflict)),
            "a different payer or entity under one key is refused"
        );
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("ledger"))
)]
async fn absorbed_use_is_never_billed_whatever_its_price(pool: PgPool) {
    let ledger = PgUsageLedger::new(pool.clone());
    // mail.message.read is absorbed and resellable; give the team a price.
    sqlx::query!(
        "INSERT INTO usage_price (id, sku, team_id, effective_from, cost_micros_per_unit, price_micros_per_unit)
         VALUES ('00000000-0000-0000-0000-0000000000b1', 'mail.message.read', $1, '2026-12-01T00:00:00Z', 7, 5)",
        TEAM
    )
    .execute(&pool)
    .await
    .unwrap();
    let recorded = ledger
        .record(NewUsage {
            team_id: Some(TEAM),
            ..usage("b1", Sku::MailMessageRead, 2, at(2, 10, 0))
        })
        .await
        .unwrap();
    assert_eq!(
        (
            recorded.cost_micros,
            recorded.price_micros,
            recorded.billable,
            recorded.pool
        ),
        (14, 10, false, Pool::Absorbed)
    );
    let billed = sqlx::query!(
        "INSERT INTO usage_event (id, occurred_at, sku, quantity, cost_micros, price_micros, billable, pool,
                                  price_row, user_id, entity_type, entity_id)
         VALUES (gen_random_uuid(), now(), 'mail.message.read', 1, 7, 5, true, 'absorbed',
                 '00000000-0000-0000-0000-0000000000b1', $1, 'mailbox', 'm-1')",
        OWNER
    )
    .execute(&pool)
    .await;
    assert!(billed.is_err(), "the table refuses a billed absorbed event");
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("ledger"))
)]
async fn an_event_keeps_the_pool_it_was_recorded_in(pool: PgPool) {
    let ledger = PgUsageLedger::new(pool.clone());
    let first = ledger
        .record(usage("p1", Sku::MailMessageSent, 1, at(2, 10, 0)))
        .await
        .unwrap();
    assert_eq!(first.pool, Pool::TeammateBill);
    sqlx::query!("UPDATE usage_sku SET pool = 'absorbed' WHERE sku = 'mail.message.sent'")
        .execute(&pool)
        .await
        .unwrap();
    let again = ledger
        .record(usage("p1", Sku::MailMessageSent, 1, at(2, 10, 0)))
        .await
        .unwrap();
    assert_eq!((again.pool, again.billable), (Pool::TeammateBill, true));
    let moved = ledger
        .record(usage("p2", Sku::MailMessageSent, 1, at(2, 10, 30)))
        .await
        .unwrap();
    assert_eq!((moved.pool, moved.billable), (Pool::Absorbed, false));
    let rows: Vec<String> =
        sqlx::query_scalar!(r#"SELECT pool::text AS "pool!" FROM usage_rollup_hour ORDER BY pool"#)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(rows, ["teammate_bill", "absorbed"]);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("ledger"))
)]
async fn a_team_priced_event_outlives_its_team(pool: PgPool) {
    let ledger = PgUsageLedger::new(pool.clone());
    ledger
        .record(NewUsage {
            team_id: Some(TEAM),
            ..usage("d1", Sku::MailMessageSent, 1, at(2, 10, 0))
        })
        .await
        .unwrap();
    sqlx::query!("DELETE FROM team WHERE id = $1", TEAM)
        .execute(&pool)
        .await
        .unwrap();
    let prices: i64 = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM usage_price WHERE team_id = $1"#,
        TEAM
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(prices, 1);
}
