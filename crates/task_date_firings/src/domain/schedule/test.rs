use std::sync::Arc;
use std::time::Duration as StdDuration;

use chrono::{DateTime, Duration, Utc};
use tokio::sync::Notify;
use uuid::Uuid;

use super::{DateSchedule, Scheduled};
use crate::domain::models::{DateChange, ScheduledDate, TaskDate, TaskDateKind};
use crate::domain::test_support::MemoryRepo;

const TASK: Uuid = Uuid::from_u128(0x7a5c);

fn at(text: &str) -> DateTime<Utc> {
    text.parse().expect("test instant")
}

fn set(date: TaskDate, set_at: DateTime<Utc>) -> DateChange {
    DateChange::Set(ScheduledDate {
        task_id: TASK,
        kind: TaskDateKind::Due,
        date,
        set_at,
    })
}

fn schedule() -> (DateSchedule<MemoryRepo>, MemoryRepo, Arc<Notify>) {
    let repo = MemoryRepo::default();
    let wake = Arc::new(Notify::new());
    (
        DateSchedule::new(repo.clone(), Arc::clone(&wake)),
        repo,
        wake,
    )
}

#[tokio::test]
async fn a_date_set_moved_and_cleared_keeps_one_row_at_its_latest_value() {
    let (schedule, repo, _) = schedule();
    let now = at("2026-12-01T10:00:00Z");
    let first = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    let moved = TaskDate::new(at("2026-12-06T15:00:00Z"), true);

    let scheduled = schedule.apply(set(first, now), now).await.unwrap();
    assert_eq!(scheduled, Scheduled::Scheduled);
    assert_eq!(
        repo.row(TASK, TaskDateKind::Due).unwrap().wake_at,
        first.at()
    );

    let later = now + Duration::minutes(1);
    schedule.apply(set(moved, later), later).await.unwrap();
    let row = repo.row(TASK, TaskDateKind::Due).unwrap();
    assert_eq!((row.date, row.wake_at), (moved, moved.at()));

    let cleared = DateChange::Cleared {
        task_id: TASK,
        kind: TaskDateKind::Due,
        set_at: Some(later + Duration::minutes(1)),
    };
    assert_eq!(
        schedule.apply(cleared, later).await.unwrap(),
        Scheduled::Removed
    );
    assert_eq!(repo.row(TASK, TaskDateKind::Due), None);
}

#[tokio::test]
async fn an_older_change_never_replaces_a_newer_date() {
    let (schedule, repo, _) = schedule();
    let now = at("2026-12-01T10:00:00Z");
    let newer = TaskDate::new(at("2026-12-06T15:00:00Z"), true);
    let older = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    schedule.apply(set(newer, now), now).await.unwrap();

    let stale = schedule
        .apply(set(older, now - Duration::minutes(5)), now)
        .await
        .unwrap();

    assert_eq!(stale, Scheduled::Stale);
    assert_eq!(repo.row(TASK, TaskDateKind::Due).unwrap().date, newer);
}

#[tokio::test]
async fn a_date_moved_into_the_past_forgets_its_old_moment() {
    let (schedule, repo, _) = schedule();
    let now = at("2026-12-01T10:00:00Z");
    let ahead = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    schedule.apply(set(ahead, now), now).await.unwrap();

    let later = now + Duration::hours(1);
    let past = TaskDate::new(at("2026-11-30T15:00:00Z"), true);
    let outcome = schedule.apply(set(past, later), later).await.unwrap();

    assert_eq!(outcome, Scheduled::Passed);
    assert_eq!(repo.row(TASK, TaskDateKind::Due), None);
}

#[tokio::test]
async fn a_whole_day_date_is_scheduled_to_wake_before_any_zones_nine() {
    let (schedule, repo, _) = schedule();
    let now = at("2026-12-01T10:00:00Z");
    // Today, end of day in New York: 9:00 there is still ahead.
    let today = TaskDate::new(at("2026-12-02T04:59:59.999Z"), false);

    schedule.apply(set(today, now), now).await.unwrap();

    assert_eq!(
        repo.row(TASK, TaskDateKind::Due).unwrap().wake_at,
        at("2026-12-01T13:59:59.999Z")
    );
}

#[tokio::test]
async fn a_removal_without_a_time_has_the_sweep_read_the_task_again() {
    let (schedule, repo, wake) = schedule();
    let now = at("2026-12-01T10:00:00Z");
    let ahead = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    for kind in [TaskDateKind::Due, TaskDateKind::Start] {
        let change = DateChange::Set(ScheduledDate {
            task_id: TASK,
            kind,
            date: ahead,
            set_at: now,
        });
        schedule.apply(change, now).await.unwrap();
    }
    let later = now + Duration::minutes(1);

    let deleted = DateChange::Cleared {
        task_id: TASK,
        kind: TaskDateKind::Start,
        set_at: None,
    };
    assert_eq!(
        schedule.apply(deleted, later).await.unwrap(),
        Scheduled::Rechecked
    );
    assert_eq!(repo.row(TASK, TaskDateKind::Start).unwrap().wake_at, later);
    assert_eq!(
        repo.row(TASK, TaskDateKind::Due).unwrap().wake_at,
        ahead.at()
    );
    tokio::time::timeout(StdDuration::from_secs(1), wake.notified())
        .await
        .expect("the sweep is woken");

    let all = DateChange::AllCleared { task_id: TASK };
    let latest = later + Duration::minutes(1);
    assert_eq!(
        schedule.apply(all, latest).await.unwrap(),
        Scheduled::Rechecked
    );
    let due = repo.row(TASK, TaskDateKind::Due).unwrap();
    let start = repo.row(TASK, TaskDateKind::Start).unwrap();
    assert_eq!((due.date, due.wake_at), (ahead, latest));
    assert_eq!((start.date, start.wake_at), (ahead, later));
}

#[tokio::test]
async fn a_date_due_within_the_poll_wakes_the_sweep() {
    let (schedule, _, wake) = schedule();
    let now = at("2026-12-01T10:00:00Z");
    let soon = TaskDate::new(now + Duration::seconds(20), true);

    schedule.apply(set(soon, now), now).await.unwrap();

    tokio::time::timeout(StdDuration::from_secs(1), wake.notified())
        .await
        .expect("the sweep is woken");
}
