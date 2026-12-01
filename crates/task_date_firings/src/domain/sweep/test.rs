use chrono::{DateTime, Duration, Utc};
use macro_user_id::cowlike::CowLike as _;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use system_properties::StatusOption;
use uuid::Uuid;

use super::{FiringSweep, RETRY_AFTER};
use crate::domain::models::{CurrentTask, TaskDate, TaskDateKind};
use crate::domain::test_support::{FixedZones, MemoryRepo, MemoryTasks, RecordingHandler, Row};

const TASK: Uuid = Uuid::from_u128(0x7a5c);

fn at(text: &str) -> DateTime<Utc> {
    text.parse().expect("test instant")
}

fn owner() -> Owner {
    Owner::User(
        MacroUserIdStr::parse_from_str("macro|owner@example.com")
            .unwrap()
            .into_owned(),
    )
}

struct Fixture {
    sweep: FiringSweep<MemoryRepo, MemoryTasks, FixedZones, RecordingHandler>,
    repo: MemoryRepo,
    tasks: MemoryTasks,
    handler: RecordingHandler,
}

fn fixture(zone: Option<&str>) -> Fixture {
    let repo = MemoryRepo::default();
    let tasks = MemoryTasks::default();
    let handler = RecordingHandler::default();
    let zones = FixedZones(zone.map(|name| name.parse().expect("test zone")));
    Fixture {
        sweep: FiringSweep::new(repo.clone(), tasks.clone(), zones, handler.clone()),
        repo,
        tasks,
        handler,
    }
}

impl Fixture {
    /// A task whose due date is `date`, scheduled when it was set at `set_at`.
    fn task_due(&self, date: TaskDate, set_at: DateTime<Utc>) {
        self.repo.insert(
            TASK,
            TaskDateKind::Due,
            Row {
                date,
                set_at,
                wake_at: date.wake_at(),
                claim: None,
            },
        );
        self.tasks.set(
            TASK,
            CurrentTask {
                owner: owner(),
                trashed: false,
                status: Some(StatusOption::IN_PROGRESS_UUID),
                date: Some(date),
            },
        );
    }

    fn update_task(&self, change: impl FnOnce(&mut CurrentTask)) {
        let mut tasks = self.tasks.tasks.lock().unwrap();
        change(tasks.get_mut(&TASK).expect("task"));
    }
}

#[tokio::test]
async fn a_due_time_that_arrives_fires_once() {
    let fixture = fixture(None);
    let due = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    fixture.task_due(due, at("2026-12-01T10:00:00Z"));

    let before = fixture
        .sweep
        .round(at("2026-12-05T14:59:59Z"))
        .await
        .unwrap();
    assert_eq!(before.claimed, 0);
    assert_eq!(before.next_wake, Some(due.at()));

    let round = fixture
        .sweep
        .round(at("2026-12-05T15:00:01Z"))
        .await
        .unwrap();
    assert_eq!(round.fired, 1);
    let fired = fixture.handler.fired();
    assert_eq!(fired.len(), 1);
    assert_eq!(
        (fired[0].task_id, fired[0].kind, fired[0].fire_at),
        (TASK, TaskDateKind::Due, due.at())
    );
    assert_eq!(fixture.repo.row(TASK, TaskDateKind::Due), None);

    fixture
        .sweep
        .round(at("2026-12-05T15:00:02Z"))
        .await
        .unwrap();
    assert_eq!(fixture.handler.fired().len(), 1);
}

#[tokio::test]
async fn a_whole_day_date_waits_for_nine_in_its_owners_zone() {
    let fixture = fixture(Some("America/New_York"));
    // 5 December in New York, held at its end of day.
    let due = TaskDate::new(at("2026-12-06T04:59:59.999Z"), false);
    fixture.task_due(due, at("2026-12-01T10:00:00Z"));

    // Woken at the earliest any zone's 9:00 could be, it moves to New York's.
    let early = fixture.sweep.round(due.wake_at()).await.unwrap();
    assert_eq!((early.claimed, early.fired), (1, 0));
    assert_eq!(early.next_wake, Some(at("2026-12-05T14:00:00Z")));

    fixture
        .sweep
        .round(at("2026-12-05T14:00:00Z"))
        .await
        .unwrap();
    let fired = fixture.handler.fired();
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].fire_at, at("2026-12-05T14:00:00Z"));
}

#[tokio::test]
async fn a_completed_canceled_or_trashed_task_does_not_fire() {
    for close in [
        (|task: &mut CurrentTask| task.status = Some(StatusOption::COMPLETED_UUID))
            as fn(&mut CurrentTask),
        |task| task.status = Some(StatusOption::CANCELED_UUID),
        |task| task.trashed = true,
    ] {
        let fixture = fixture(None);
        let due = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
        fixture.task_due(due, at("2026-12-01T10:00:00Z"));
        fixture.update_task(close);

        fixture
            .sweep
            .round(at("2026-12-05T15:00:01Z"))
            .await
            .unwrap();

        assert!(fixture.handler.fired().is_empty());
        assert_eq!(fixture.repo.row(TASK, TaskDateKind::Due), None);
    }
}

#[tokio::test]
async fn a_task_completed_and_reopened_before_its_date_still_fires() {
    let fixture = fixture(None);
    let due = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    fixture.task_due(due, at("2026-12-01T10:00:00Z"));
    fixture.update_task(|task| task.status = Some(StatusOption::COMPLETED_UUID));
    fixture.update_task(|task| task.status = Some(StatusOption::NOT_STARTED_UUID));

    fixture
        .sweep
        .round(at("2026-12-05T15:00:01Z"))
        .await
        .unwrap();

    assert_eq!(fixture.handler.fired().len(), 1);
}

#[tokio::test]
async fn a_date_changed_without_an_event_fires_only_at_its_current_moment() {
    let fixture = fixture(None);
    let scheduled = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    let moved = TaskDate::new(at("2026-12-07T15:00:00Z"), true);
    fixture.task_due(scheduled, at("2026-12-01T10:00:00Z"));
    fixture.update_task(|task| task.date = Some(moved));

    let round = fixture
        .sweep
        .round(at("2026-12-05T15:00:01Z"))
        .await
        .unwrap();

    assert_eq!(round.fired, 0);
    assert_eq!(round.next_wake, Some(moved.at()));
    fixture
        .sweep
        .round(at("2026-12-07T15:00:00Z"))
        .await
        .unwrap();
    assert_eq!(fixture.handler.fired()[0].fire_at, moved.at());
}

#[tokio::test]
async fn a_cleared_or_deleted_date_does_not_fire() {
    let cleared = fixture(None);
    let due = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    cleared.task_due(due, at("2026-12-01T10:00:00Z"));
    cleared.update_task(|task| task.date = None);
    cleared
        .sweep
        .round(at("2026-12-05T15:00:01Z"))
        .await
        .unwrap();

    let deleted = fixture(None);
    deleted.task_due(due, at("2026-12-01T10:00:00Z"));
    deleted.tasks.tasks.lock().unwrap().clear();
    deleted
        .sweep
        .round(at("2026-12-05T15:00:01Z"))
        .await
        .unwrap();

    assert!(cleared.handler.fired().is_empty());
    assert!(deleted.handler.fired().is_empty());
    assert_eq!(cleared.repo.row(TASK, TaskDateKind::Due), None);
    assert_eq!(deleted.repo.row(TASK, TaskDateKind::Due), None);
}

#[tokio::test]
async fn a_whole_day_date_set_after_its_nine_does_not_fire() {
    let fixture = fixture(Some("America/New_York"));
    // Today in New York, set at 11:00 there.
    let due = TaskDate::new(at("2026-12-06T04:59:59.999Z"), false);
    fixture.task_due(due, at("2026-12-05T16:00:00Z"));

    fixture
        .sweep
        .round(at("2026-12-05T16:00:01Z"))
        .await
        .unwrap();

    assert!(fixture.handler.fired().is_empty());
    assert_eq!(fixture.repo.row(TASK, TaskDateKind::Due), None);
}

#[tokio::test]
async fn a_late_sweep_fires_within_the_bound_and_drops_older_firings() {
    let late = fixture(None);
    let due = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    late.task_due(due, at("2026-12-01T10:00:00Z"));
    late.sweep.round(at("2026-12-05T15:29:00Z")).await.unwrap();

    let missed = fixture(None);
    missed.task_due(due, at("2026-12-01T10:00:00Z"));
    missed
        .sweep
        .round(at("2026-12-05T15:31:00Z"))
        .await
        .unwrap();

    assert_eq!(late.handler.fired().len(), 1);
    assert!(missed.handler.fired().is_empty());
    assert_eq!(missed.repo.row(TASK, TaskDateKind::Due), None);
}

#[tokio::test]
async fn a_failed_handler_is_tried_again_after_a_pause() {
    let fixture = fixture(None);
    let due = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    fixture.task_due(due, at("2026-12-01T10:00:00Z"));
    fixture.handler.fail(true);
    let now = at("2026-12-05T15:00:01Z");

    let failed = fixture.sweep.round(now).await.unwrap();
    assert_eq!(failed.failed, 1);
    assert_eq!(failed.next_wake, Some(now + RETRY_AFTER));

    fixture.handler.fail(false);
    fixture.sweep.round(now + RETRY_AFTER).await.unwrap();
    assert_eq!(fixture.handler.fired().len(), 1);
    assert_eq!(fixture.handler.fired()[0].fire_at, due.at());
}

#[tokio::test]
async fn a_start_date_fires_with_its_kind() {
    let fixture = fixture(None);
    let start = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    fixture.repo.insert(
        TASK,
        TaskDateKind::Start,
        Row {
            date: start,
            set_at: at("2026-12-01T10:00:00Z"),
            wake_at: start.wake_at(),
            claim: None,
        },
    );
    fixture.tasks.set(
        TASK,
        CurrentTask {
            owner: owner(),
            trashed: false,
            status: None,
            date: Some(start),
        },
    );

    fixture
        .sweep
        .round(at("2026-12-05T15:00:00Z") + Duration::seconds(1))
        .await
        .unwrap();

    assert_eq!(fixture.handler.fired()[0].kind, TaskDateKind::Start);
}
