use std::sync::{Arc, Mutex};

use chrono::TimeZone;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use time_tracking::domain::{
    models::{LoggedTime, RuntimeEntry, TimeEntry, TimeEntrySource, TimeTrackingError},
    service::RuntimeTimeLog,
};

use super::*;
use crate::domain::{
    ports::{Clock, HeldTime, TaskAccess},
    service::TeammateBilling,
};

const AGENT: &str = "macro|agent@example.com";
const TEAM: Uuid = Uuid::from_u128(0x7ea);
const TASK: &str = "task-a";
const GONE_TASK: &str = "task-gone";
const STANDING: &str = "task-standing";

fn agent() -> MacroUserIdStr<'static> {
    agent_id(AGENT).unwrap()
}

fn at(hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 20, hour, minute, 0)
        .single()
        .unwrap()
}

fn stamp(id: u128, task: Option<&str>) -> WakeStamp {
    WakeStamp {
        wake: WakeId(Uuid::from_u128(id)),
        agent: agent(),
        team_id: TEAM,
        task_id: task.map(str::to_string),
        time_zone: None,
    }
}

#[derive(Clone)]
struct FixedClock(Arc<Mutex<DateTime<Utc>>>);

impl FixedClock {
    fn set(&self, now: DateTime<Utc>) {
        *self.0.lock().unwrap() = now;
    }
}

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}

struct NoHolds;

impl HeldTime for NoHolds {
    async fn held(
        &self,
        _agent: &MacroUserIdStr<'_>,
        _range: Stretch,
    ) -> Result<Vec<Stretch>, rootcause::Report> {
        Ok(Vec::new())
    }
}

struct EditsAllBut(&'static str);

impl TaskAccess for EditsAllBut {
    async fn can_edit(
        &self,
        _agent: &MacroUserIdStr<'_>,
        task_id: &str,
    ) -> Result<bool, rootcause::Report> {
        Ok(task_id != self.0)
    }
}

#[derive(Clone, Default)]
struct RecordedTime(Arc<Mutex<Vec<RuntimeEntry>>>);

impl RecordedTime {
    fn minutes_by_task(&self) -> Vec<(String, i64)> {
        let mut totals: Vec<(String, i64)> = Vec::new();
        for entry in self.0.lock().unwrap().iter() {
            let minutes = (entry.span.ended_at - entry.span.started_at).num_minutes();
            match totals.iter_mut().find(|(task, _)| *task == entry.task_id) {
                Some((_, total)) => *total += minutes,
                None => totals.push((entry.task_id.clone(), minutes)),
            }
        }
        totals.sort();
        totals
    }
}

impl RuntimeTimeLog for RecordedTime {
    async fn record_runtime_entry(
        &self,
        entry: RuntimeEntry,
    ) -> Result<LoggedTime, TimeTrackingError> {
        if entry.task_id == GONE_TASK {
            return Err(TimeTrackingError::NotFound("task"));
        }
        self.0.lock().unwrap().push(entry.clone());
        let row = entry.into_row()?;
        Ok(LoggedTime {
            entry: TimeEntry {
                id: row.id,
                task_id: row.task_id,
                user_id: row.user_id,
                date: row.values.date,
                minutes: row.values.minutes,
                note: row.values.note,
                started_at: row.values.span.map(|span| span.started_at),
                ended_at: row.values.span.map(|span| span.ended_at),
                source: TimeEntrySource::Runtime,
                wake_id: row.wake_id,
                created_at: at(0, 0),
                updated_at: at(0, 0),
            },
            total_minutes: 0,
        })
    }
}

type Billing = TeammateBilling<PgWakeLedger, NoHolds, EditsAllBut, RecordedTime, FixedClock>;

fn billing(pool: &PgPool, now: DateTime<Utc>) -> (Billing, FixedClock, RecordedTime) {
    let clock = FixedClock(Arc::new(Mutex::new(now)));
    let time = RecordedTime::default();
    let billing = TeammateBilling::new(
        PgWakeLedger::new(pool.clone()),
        NoHolds,
        EditsAllBut(GONE_TASK),
        time.clone(),
        clock.clone(),
    );
    (billing, clock, time)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stamps_open_extend_and_ignore_settled_or_foreign_wakes(pool: PgPool) {
    let ledger = PgWakeLedger::new(pool.clone());
    assert_eq!(
        ledger.stamp(&stamp(1, Some(TASK)), at(9, 0)).await.unwrap(),
        StampOutcome::Started
    );
    assert_eq!(
        ledger.stamp(&stamp(1, None), at(9, 30)).await.unwrap(),
        StampOutcome::Extended
    );
    // An earlier stamp arriving late never moves the end back.
    assert_eq!(
        ledger.stamp(&stamp(1, None), at(9, 10)).await.unwrap(),
        StampOutcome::Extended
    );

    let foreign = WakeStamp {
        agent: agent_id("macro|other@example.com").unwrap(),
        ..stamp(1, None)
    };
    assert_eq!(
        ledger.stamp(&foreign, at(9, 40)).await.unwrap(),
        StampOutcome::Ignored
    );

    let row = sqlx::query!(
        "SELECT task_id, first_seen_at, last_seen_at FROM teammate_wake WHERE id = $1",
        Uuid::from_u128(1)
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.task_id.as_deref(), Some(TASK));
    assert_eq!((row.first_seen_at, row.last_seen_at), (at(9, 0), at(9, 30)));

    assert_eq!(
        ledger
            .finish(&agent(), WakeId(Uuid::from_u128(1)), None, at(9, 31))
            .await
            .unwrap(),
        FinishOutcome::Finished
    );
    assert_eq!(
        ledger
            .finish(&agent(), WakeId(Uuid::from_u128(2)), None, at(9, 31))
            .await
            .unwrap(),
        FinishOutcome::Unknown
    );
    ledger.settle_agent(&agent(), at(10, 0), &[]).await.unwrap();
    // Work after the wake settled goes on in its continuation.
    assert_eq!(
        ledger.stamp(&stamp(1, None), at(10, 1)).await.unwrap(),
        StampOutcome::Continued
    );
    let continued = WakeId(Uuid::from_u128(1)).continuation(at(10, 1));
    let row = sqlx::query!(
        "SELECT task_id FROM teammate_wake WHERE id = $1",
        continued.0
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.task_id, None);
    assert_eq!(
        ledger.stamp(&foreign, at(10, 2)).await.unwrap(),
        StampOutcome::Ignored
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_pass_bills_the_union_with_jobs_first_and_replies_on_the_standing_task(pool: PgPool) {
    let (billing, clock, time) = billing(&pool, at(9, 0));
    billing.stamp(&stamp(1, Some(TASK))).await.unwrap();
    clock.set(at(9, 30));
    billing.stamp(&stamp(2, None)).await.unwrap();
    clock.set(at(10, 0));
    billing.stamp(&stamp(1, Some(TASK))).await.unwrap();
    billing
        .finish(&agent(), WakeId(Uuid::from_u128(1)), None)
        .await
        .unwrap();
    clock.set(at(10, 20));
    billing.stamp(&stamp(2, None)).await.unwrap();
    billing
        .finish(&agent(), WakeId(Uuid::from_u128(2)), None)
        .await
        .unwrap();
    billing
        .set_standing_task(&agent(), TEAM, STANDING)
        .await
        .unwrap();

    clock.set(at(10, 21));
    let report = billing.run_pass().await.unwrap();
    assert_eq!(
        (report.settled_wakes, report.logged, report.failed),
        (2, 2, 0)
    );
    assert_eq!(
        time.minutes_by_task(),
        vec![(TASK.to_string(), 60), (STANDING.to_string(), 20)]
    );

    // Nothing is billed twice on the next pass.
    let again = billing.run_pass().await.unwrap();
    assert_eq!((again.settled_wakes, again.logged), (0, 0));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_reply_waits_for_a_running_job_and_adds_nothing_inside_it(pool: PgPool) {
    let (billing, clock, time) = billing(&pool, at(9, 0));
    billing
        .set_standing_task(&agent(), TEAM, STANDING)
        .await
        .unwrap();
    billing.stamp(&stamp(1, Some(TASK))).await.unwrap();
    clock.set(at(9, 10));
    billing.stamp(&stamp(2, None)).await.unwrap();
    clock.set(at(9, 20));
    billing.stamp(&stamp(2, None)).await.unwrap();
    billing
        .finish(&agent(), WakeId(Uuid::from_u128(2)), None)
        .await
        .unwrap();
    clock.set(at(9, 25));
    billing.stamp(&stamp(1, Some(TASK))).await.unwrap();

    clock.set(at(9, 26));
    let waiting = billing.run_pass().await.unwrap();
    assert_eq!(waiting.settled_wakes, 0);

    billing
        .finish(&agent(), WakeId(Uuid::from_u128(1)), None)
        .await
        .unwrap();
    let done = billing.run_pass().await.unwrap();
    assert_eq!(done.settled_wakes, 2);
    // The job ends at its finish, a minute after its last call.
    assert_eq!(time.minutes_by_task(), vec![(TASK.to_string(), 26)]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn time_on_a_gone_task_moves_to_the_standing_task_and_waits_for_one(pool: PgPool) {
    let (billing, clock, time) = billing(&pool, at(9, 0));
    billing.stamp(&stamp(1, Some(GONE_TASK))).await.unwrap();
    clock.set(at(9, 40));
    billing.stamp(&stamp(1, Some(GONE_TASK))).await.unwrap();
    billing
        .finish(&agent(), WakeId(Uuid::from_u128(1)), None)
        .await
        .unwrap();

    let moved = billing.run_pass().await.unwrap();
    assert_eq!(moved.moved_to_standing, 1);
    // With no standing task it waits, out of the way of other segments.
    let waiting = billing.run_pass().await.unwrap();
    assert_eq!((waiting.logged, waiting.failed), (0, 0));
    clock.set(at(11, 0));
    assert_eq!(billing.run_pass().await.unwrap().stuck, 1);

    assert!(matches!(
        billing.set_standing_task(&agent(), TEAM, GONE_TASK).await,
        Err(crate::domain::models::BillingError::NotFound("task"))
    ));
    billing
        .set_standing_task(&agent(), TEAM, STANDING)
        .await
        .unwrap();
    let logged = billing.run_pass().await.unwrap();
    assert_eq!(logged.logged, 1);
    assert_eq!(time.minutes_by_task(), vec![(STANDING.to_string(), 40)]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_table_refuses_overlapping_segments_of_one_teammate(pool: PgPool) {
    let ledger = PgWakeLedger::new(pool.clone());
    for id in [1, 2] {
        ledger.stamp(&stamp(id, None), at(9, 0)).await.unwrap();
    }
    let insert = |wake: u128, from: DateTime<Utc>, to: DateTime<Utc>| {
        sqlx::query!(
            r#"INSERT INTO teammate_wake_segment (wake_id, started_at, ended_at, agent_user_id, entry_date, entry_id)
               VALUES ($1, $2, $3, $4, $5, $6)"#,
            Uuid::from_u128(wake),
            from,
            to,
            AGENT,
            from.date_naive(),
            Uuid::new_v4(),
        )
        .execute(&pool)
    };
    insert(1, at(9, 0), at(10, 0)).await.unwrap();
    assert!(insert(2, at(9, 59), at(10, 30)).await.is_err());
    insert(2, at(10, 0), at(10, 30)).await.unwrap();
}
