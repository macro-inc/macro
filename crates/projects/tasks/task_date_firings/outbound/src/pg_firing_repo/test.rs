use std::collections::HashMap;

use chrono::{DateTime, Duration, SubsecRound as _, Utc};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike as _;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use sqlx::PgPool;
use uuid::Uuid;

use super::PgFiringRepo;
use task_date_firings_core::models::{CurrentTask, ScheduledDate, TaskDate, TaskDateKind};
use task_date_firings_core::ports::FiringRepo;
use task_date_firings_core::sweep::FiringSweep;
use task_date_firings_core::test_support::{MemoryTasks, OwnersZone, RecordingHandler};

const MIGRATION: &str = include_str!(
    "../../../../../../macro_db/macro_db_client/migrations/20261201034809_task_date_firings.sql"
);

const TASK: Uuid = Uuid::from_u128(0x7a5c);

fn at(text: &str) -> DateTime<Utc> {
    text.parse().expect("test instant")
}

fn due(task_id: Uuid, date: TaskDate, set_at: DateTime<Utc>) -> ScheduledDate {
    ScheduledDate {
        task_id,
        kind: TaskDateKind::Due,
        date,
        set_at,
    }
}

async fn row(pool: &PgPool, task_id: Uuid) -> Option<(DateTime<Utc>, DateTime<Utc>, bool)> {
    sqlx::query!(
        r#"
        SELECT date_at, wake_at, claim_token IS NOT NULL AS "claimed!"
        FROM task_date_firings
        WHERE task_id = $1
        "#,
        task_id,
    )
    .fetch_optional(pool)
    .await
    .unwrap()
    .map(|row| (row.date_at, row.wake_at, row.claimed))
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_older_write_never_replaces_a_newer_date(pool: PgPool) {
    let repo = PgFiringRepo::new(pool.clone());
    let newer = TaskDate::new(at("2026-12-06T15:00:00Z"), true);
    let older = TaskDate::new(at("2026-12-05T15:00:00Z"), true);

    assert!(
        repo.upsert(&due(TASK, newer, at("2026-12-01T10:05:00Z")))
            .await
            .unwrap()
    );
    assert!(
        !repo
            .upsert(&due(TASK, older, at("2026-12-01T10:00:00Z")))
            .await
            .unwrap()
    );
    repo.remove(TASK, TaskDateKind::Due, at("2026-12-01T10:00:00Z"))
        .await
        .unwrap();

    assert_eq!(row(&pool, TASK).await.unwrap().0, newer.at());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_date_moved_while_claimed_stays_scheduled_at_its_new_moment(pool: PgPool) {
    let repo = PgFiringRepo::new(pool.clone());
    let first = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    let moved = TaskDate::new(at("2026-12-07T15:00:00Z"), true);
    repo.upsert(&due(TASK, first, at("2026-12-01T10:00:00Z")))
        .await
        .unwrap();
    let now = at("2026-12-05T15:00:00Z");
    let claimed = repo
        .claim_due(now, 10, now - Duration::minutes(5))
        .await
        .unwrap();
    assert_eq!(claimed.len(), 1);

    repo.upsert(&due(TASK, moved, now)).await.unwrap();
    repo.finish(&claimed[0]).await.unwrap();

    assert_eq!(
        row(&pool, TASK).await,
        Some((moved.at(), moved.at(), false))
    );
    assert_eq!(repo.next_wake().await.unwrap(), Some(moved.at()));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_claim_is_taken_over_only_once_its_lease_ran_out(pool: PgPool) {
    let repo = PgFiringRepo::new(pool.clone());
    let date = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    repo.upsert(&due(TASK, date, at("2026-12-01T10:00:00Z")))
        .await
        .unwrap();
    let now = at("2026-12-05T15:00:00Z");
    let lease = Duration::minutes(5);

    let first = repo.claim_due(now, 10, now - lease).await.unwrap();
    let held = repo
        .claim_due(
            now + Duration::minutes(1),
            10,
            now + Duration::minutes(1) - lease,
        )
        .await
        .unwrap();
    assert_eq!(repo.next_wake().await.unwrap(), None);
    let later = now + Duration::minutes(6);
    let taken = repo.claim_due(later, 10, later - lease).await.unwrap();

    assert_eq!(first.len(), 1);
    assert!(held.is_empty());
    assert_eq!(taken.len(), 1);
    assert_eq!((first[0].retry, taken[0].retry), (false, true));
    // The first sweep's writes are fenced out by the newer claim.
    assert!(!repo.pin(&first[0], later).await.unwrap());
    repo.finish(&first[0]).await.unwrap();
    assert!(row(&pool, TASK).await.is_some());
    repo.finish(&taken[0]).await.unwrap();
    assert_eq!(row(&pool, TASK).await, None);
}

async fn wake(pool: &PgPool, task_id: Uuid, kind: TaskDateKind) -> DateTime<Utc> {
    sqlx::query_scalar!(
        "SELECT wake_at FROM task_date_firings WHERE task_id = $1 AND date_kind = $2",
        task_id,
        kind.as_ref(),
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_recheck_brings_only_later_wakes_forward(pool: PgPool) {
    let repo = PgFiringRepo::new(pool.clone());
    let ahead = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    let overdue = Uuid::from_u128(0x7a5d);
    repo.upsert(&due(TASK, ahead, at("2026-12-01T10:00:00Z")))
        .await
        .unwrap();
    repo.upsert(&ScheduledDate {
        kind: TaskDateKind::Start,
        ..due(TASK, ahead, at("2026-12-01T10:00:00Z"))
    })
    .await
    .unwrap();
    repo.upsert(&due(overdue, ahead, at("2026-12-01T10:00:00Z")))
        .await
        .unwrap();
    let now = at("2026-12-02T10:00:00Z");

    repo.recheck(TASK, Some(TaskDateKind::Start), now)
        .await
        .unwrap();
    assert_eq!(wake(&pool, TASK, TaskDateKind::Start).await, now);
    assert_eq!(wake(&pool, TASK, TaskDateKind::Due).await, ahead.at());

    let later = at("2026-12-06T10:00:00Z");
    repo.recheck(overdue, None, later).await.unwrap();
    assert_eq!(row(&pool, overdue).await.unwrap().1, ahead.at());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_held_claim_keeps_its_wake_and_is_taken_again_when_its_lease_lapses(pool: PgPool) {
    let repo = PgFiringRepo::new(pool.clone());
    let date = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    repo.upsert(&due(TASK, date, at("2026-12-01T10:00:00Z")))
        .await
        .unwrap();
    let now = at("2026-12-05T15:00:01Z");
    let lease = Duration::minutes(5);
    let claimed = repo.claim_due(now, 10, now - lease).await.unwrap();
    assert_eq!(claimed[0].wake_at, date.at());

    let retry = now + Duration::seconds(30);
    repo.hold(&claimed[0], retry - lease).await.unwrap();

    let early = repo.claim_due(retry, 10, retry - lease).await.unwrap();
    assert!(early.is_empty());
    let after = retry + Duration::seconds(1);
    let again = repo.claim_due(after, 10, after - lease).await.unwrap();
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].wake_at, date.at());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_retry_is_claimed_with_the_moment_it_pinned(pool: PgPool) {
    let repo = PgFiringRepo::new(pool.clone());
    let date = TaskDate::new(at("2026-12-05T00:00:00Z"), false);
    repo.upsert(&due(TASK, date, at("2026-12-01T10:00:00Z")))
        .await
        .unwrap();
    let lease = Duration::minutes(5);
    let now = at("2026-12-05T17:01:00Z");
    let claimed = repo.claim_due(now, 10, now - lease).await.unwrap();
    assert!(!claimed[0].retry);

    let moment = at("2026-12-05T17:00:00Z");
    assert!(repo.pin(&claimed[0], moment).await.unwrap());
    assert_eq!(row(&pool, TASK).await, Some((date.at(), moment, true)));
    let retry = now + Duration::seconds(30);
    repo.hold(&claimed[0], retry - lease).await.unwrap();
    let after = retry + Duration::seconds(1);
    let again = repo.claim_due(after, 10, after - lease).await.unwrap();
    assert_eq!((again[0].wake_at, again[0].retry), (moment, true));

    let next = moment + Duration::days(1);
    repo.reschedule(&again[0], date, again[0].set_at, next)
        .await
        .unwrap();
    let released = repo.claim_due(next, 10, next - lease).await.unwrap();
    assert!(!released[0].retry);

    // A newer date releases the claim too.
    let later = next + Duration::minutes(1);
    repo.hold(&released[0], later - lease + Duration::seconds(30))
        .await
        .unwrap();
    let moved = TaskDate::new(at("2026-12-06T00:00:00Z"), false);
    repo.upsert(&due(TASK, moved, at("2026-12-02T10:00:00Z")))
        .await
        .unwrap();
    let rewritten = repo.claim_due(later, 10, later - lease).await.unwrap();
    assert_eq!((rewritten[0].date, rewritten[0].retry), (moved, false));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn two_sweeps_fire_each_due_date_exactly_once(pool: PgPool) {
    let repo = PgFiringRepo::new(pool.clone());
    let tasks = MemoryTasks::default();
    let moment = at("2026-12-05T15:00:00Z");
    let owner = Owner::User(
        MacroUserIdStr::parse_from_str("macro|owner@example.com")
            .unwrap()
            .into_owned(),
    );
    let ids: Vec<Uuid> = (0..150_u128).map(|n| Uuid::from_u128(0x1000 + n)).collect();
    for (index, task_id) in ids.iter().enumerate() {
        let date = TaskDate::new(moment + Duration::seconds(index as i64 % 7), true);
        repo.upsert(&due(*task_id, date, at("2026-12-01T10:00:00Z")))
            .await
            .unwrap();
        tasks.set(
            *task_id,
            CurrentTask {
                owner: owner.clone(),
                trashed: false,
                status_category: None,
                date: Some(date),
            },
        );
    }
    let handler = RecordingHandler::default();
    let sweeps = [
        FiringSweep::new(
            repo.clone(),
            tasks.clone(),
            OwnersZone::default(),
            handler.clone(),
        ),
        FiringSweep::new(
            repo.clone(),
            tasks.clone(),
            OwnersZone::default(),
            handler.clone(),
        ),
    ];
    let now = moment + Duration::minutes(1);

    tokio::join!(drain(&sweeps[0], now), drain(&sweeps[1], now));

    let mut fired: HashMap<Uuid, usize> = HashMap::new();
    for firing in handler.fired() {
        *fired.entry(firing.task_id).or_default() += 1;
    }
    assert_eq!(fired.len(), ids.len());
    assert!(fired.values().all(|count| *count == 1));
    assert_eq!(repo.next_wake().await.unwrap(), None);
}

type PgSweep = FiringSweep<PgFiringRepo, MemoryTasks, OwnersZone, RecordingHandler>;

/// Run rounds until one claims nothing.
async fn drain(sweep: &PgSweep, now: DateTime<Utc>) {
    while sweep.round(now).await.unwrap().claimed > 0 {}
}

/// The migration's backfill, run again as a later migration would.
fn backfill() -> &'static str {
    let start = MIGRATION
        .find("INSERT INTO task_date_firings")
        .expect("the migration backfills");
    &MIGRATION[start..]
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_backfill_schedules_dates_still_ahead_and_keeps_newer_rows(pool: PgPool) {
    let timed = Uuid::now_v7();
    let whole_day = Uuid::now_v7();
    let passed = Uuid::now_v7();
    let malformed = Uuid::now_v7();
    let newer = Uuid::now_v7();
    let ahead = Utc::now().trunc_subsecs(0) + Duration::days(3);
    let seed = format!(
        r#"
        INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values, updated_at) VALUES
            ('{0}', '{timed}', 'TASK', '00000001-0000-0000-0000-000000000004',
             jsonb_build_object('type', 'Date', 'value', '{ahead_text}', 'has_time', true), now() - interval '1 day'),
            ('{1}', '{whole_day}', 'TASK', '00000001-0000-0000-0000-000000000015',
             jsonb_build_object('type', 'Date', 'value', '{ahead_text}'), now() - interval '1 day'),
            ('{2}', '{passed}', 'TASK', '00000001-0000-0000-0000-000000000004',
             '{{"type": "Date", "value": "2020-01-01T00:00:00Z", "has_time": true}}', now() - interval '1 day'),
            ('{3}', '{malformed}', 'TASK', '00000001-0000-0000-0000-000000000004',
             '{{"type": "Date", "value": "next week"}}', now() - interval '1 day'),
            ('{4}', 'not-a-task-id', 'TASK', '00000001-0000-0000-0000-000000000004',
             jsonb_build_object('type', 'Date', 'value', '{ahead_text}'), now() - interval '1 day'),
            ('{5}', '{timed}', 'INITIATIVE', '00000001-0000-0000-0000-000000000004',
             jsonb_build_object('type', 'Date', 'value', '{ahead_text}'), now() - interval '1 day'),
            ('{6}', '{newer}', 'TASK', '00000001-0000-0000-0000-000000000004',
             jsonb_build_object('type', 'Date', 'value', '{ahead_text}', 'has_time', true), now() - interval '1 day');
        "#,
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        ahead_text = ahead.to_rfc3339(),
    );
    sqlx::raw_sql(&seed).execute(&pool).await.unwrap();
    // The consumer already scheduled a later value for one task.
    let repo = PgFiringRepo::new(pool.clone());
    let moved = TaskDate::new(ahead + Duration::days(1), true);
    repo.upsert(&due(newer, moved, Utc::now())).await.unwrap();

    sqlx::raw_sql(backfill()).execute(&pool).await.unwrap();
    sqlx::raw_sql(backfill()).execute(&pool).await.unwrap();

    let scheduled = TaskDate::new(ahead, true).at();
    assert_eq!(row(&pool, timed).await, Some((scheduled, scheduled, false)));
    assert_eq!(
        row(&pool, whole_day).await,
        Some((scheduled, scheduled - Duration::hours(15), false))
    );
    assert_eq!(row(&pool, newer).await.unwrap().0, moved.at());
    assert_eq!(row(&pool, passed).await, None);
    assert_eq!(row(&pool, malformed).await, None);
    let count = sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM task_date_firings"#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 3);
}
