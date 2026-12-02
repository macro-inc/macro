use chrono::TimeZone;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use uuid::Uuid;

use super::*;

const AGENT: &str = "macro|agent@example.com";
const TEAM: Uuid = Uuid::from_u128(0x7ea);

fn agent() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned()
}

fn at(hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 20, hour, minute, 0)
        .single()
        .unwrap()
}

fn stamp(id: u128) -> WakeStamp {
    WakeStamp {
        wake: WakeId(Uuid::from_u128(id)),
        agent: agent(),
        team_id: TEAM,
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("team"))
)]
async fn stamps_open_extend_and_ignore_finished_or_foreign_wakes(pool: PgPool) {
    let ledger = PgWakeLedger::new(pool.clone());
    assert_eq!(
        ledger.stamp(&stamp(1), at(9, 0)).await.unwrap(),
        StampOutcome::Started
    );
    assert_eq!(
        ledger.stamp(&stamp(1), at(9, 30)).await.unwrap(),
        StampOutcome::Extended
    );
    // An earlier stamp arriving late never moves the end back.
    assert_eq!(
        ledger.stamp(&stamp(1), at(9, 10)).await.unwrap(),
        StampOutcome::Extended
    );

    let foreign = WakeStamp {
        agent: MacroUserIdStr::parse_from_str("macro|other@example.com")
            .unwrap()
            .into_owned(),
        ..stamp(1)
    };
    assert_eq!(
        ledger.stamp(&foreign, at(9, 40)).await.unwrap(),
        StampOutcome::Ignored
    );
    assert_eq!(
        ledger
            .wake(&foreign.agent, WakeId(Uuid::from_u128(1)))
            .await
            .unwrap(),
        None
    );

    let wake = ledger
        .wake(&agent(), WakeId(Uuid::from_u128(1)))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (wake.first_seen_at, wake.last_seen_at, wake.finished_at),
        (at(9, 0), at(9, 30), None)
    );

    assert_eq!(
        ledger
            .finish(&agent(), WakeId(Uuid::from_u128(1)), at(9, 31))
            .await
            .unwrap(),
        FinishOutcome::Finished
    );
    assert_eq!(
        ledger
            .finish(&agent(), WakeId(Uuid::from_u128(1)), at(9, 50))
            .await
            .unwrap(),
        FinishOutcome::Unknown
    );
    assert_eq!(
        ledger
            .finish(&agent(), WakeId(Uuid::from_u128(2)), at(9, 31))
            .await
            .unwrap(),
        FinishOutcome::Unknown
    );
    // A finished wake takes no more calls.
    assert_eq!(
        ledger.stamp(&stamp(1), at(9, 45)).await.unwrap(),
        StampOutcome::Ignored
    );
    let wake = ledger
        .wake(&agent(), WakeId(Uuid::from_u128(1)))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(wake.finished_at, Some(at(9, 31)));
    assert!(!wake.is_running(at(9, 32)));
}
