use chrono::{DateTime, Duration, Utc};
use macro_user_id::cowlike::CowLike as _;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use models_properties::shared::status::StatusCategory;
use uuid::Uuid;

use super::{FiringSweep, RETRY_AFTER};
use crate::domain::models::{CurrentTask, DateChange, TaskDate, TaskDateKind};
use crate::domain::schedule::DateSchedule;
use crate::domain::test_support::{MemoryRepo, MemoryTasks, OwnersZone, RecordingHandler, Row};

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
    sweep: FiringSweep<MemoryRepo, MemoryTasks, OwnersZone, RecordingHandler>,
    repo: MemoryRepo,
    tasks: MemoryTasks,
    zones: OwnersZone,
    handler: RecordingHandler,
}

fn fixture(zone: Option<&str>) -> Fixture {
    let repo = MemoryRepo::default();
    let tasks = MemoryTasks::default();
    let handler = RecordingHandler::default();
    let zones = OwnersZone::new(zone.map(|name| name.parse().expect("test zone")));
    Fixture {
        sweep: FiringSweep::new(repo.clone(), tasks.clone(), zones.clone(), handler.clone()),
        repo,
        tasks,
        zones,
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
                status_category: Some(StatusCategory::Started),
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
        (|task: &mut CurrentTask| task.status_category = Some(StatusCategory::Completed))
            as fn(&mut CurrentTask),
        |task| task.status_category = Some(StatusCategory::Canceled),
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
    fixture.update_task(|task| task.status_category = Some(StatusCategory::Completed));
    fixture.update_task(|task| task.status_category = Some(StatusCategory::Unstarted));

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
    let held = fixture.sweep.round(now + RETRY_AFTER).await.unwrap();
    assert_eq!(held.claimed, 0);
    assert_eq!(
        fixture.repo.row(TASK, TaskDateKind::Due).unwrap().wake_at,
        due.at()
    );

    fixture.handler.fail(false);
    let second = now + RETRY_AFTER + Duration::seconds(1);
    fixture.sweep.round(second).await.unwrap();
    assert_eq!(fixture.handler.fired().len(), 1);
    assert_eq!(fixture.handler.fired()[0].fire_at, due.at());
}

#[tokio::test]
async fn a_handler_that_keeps_failing_is_dropped_at_the_bound() {
    let fixture = fixture(None);
    let due = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    fixture.task_due(due, at("2026-12-01T10:00:00Z"));
    fixture.handler.fail(true);

    let mut now = at("2026-12-05T15:00:01Z");
    while now < at("2026-12-05T15:31:00Z") {
        fixture.sweep.round(now).await.unwrap();
        now += RETRY_AFTER + Duration::seconds(1);
    }
    fixture.handler.fail(false);
    fixture.sweep.round(now).await.unwrap();

    assert!(fixture.handler.fired().is_empty());
    assert_eq!(fixture.repo.row(TASK, TaskDateKind::Due), None);
}

#[tokio::test]
async fn an_owner_who_moves_to_an_earlier_zone_still_gets_their_whole_day_date() {
    let fixture = fixture(Some("Asia/Tokyo"));
    // 6 December, picked in Tokyo: its start of day there.
    let due = TaskDate::new(at("2026-12-05T15:00:00Z"), false);
    fixture.task_due(due, at("2026-12-01T10:00:00Z"));
    let planned = fixture.sweep.round(due.wake_at()).await.unwrap();
    assert_eq!(planned.next_wake, Some(at("2026-12-06T00:00:00Z")));

    // Sydney's 9:00 on 6 December comes two hours before Tokyo's.
    fixture.zones.set(Some("Australia/Sydney".parse().unwrap()));
    fixture
        .sweep
        .round(at("2026-12-06T00:00:00Z"))
        .await
        .unwrap();

    let fired = fixture.handler.fired();
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].fire_at, at("2026-12-05T22:00:00Z"));
}

#[tokio::test]
async fn a_date_set_again_before_an_untimed_removal_arrives_still_fires() {
    let fixture = fixture(None);
    let due = TaskDate::new(at("2026-12-05T15:00:00Z"), true);
    fixture.task_due(due, at("2026-12-01T10:00:00Z"));
    let schedule = DateSchedule::new(fixture.repo.clone(), Default::default());
    let removal = DateChange::Cleared {
        task_id: TASK,
        kind: TaskDateKind::Due,
        set_at: None,
    };
    let now = at("2026-12-01T10:01:00Z");

    schedule.apply(removal, now).await.unwrap();
    let reread = fixture.sweep.round(now).await.unwrap();
    assert_eq!((reread.claimed, reread.fired), (1, 0));
    assert_eq!(reread.next_wake, Some(due.at()));

    fixture.sweep.round(due.at()).await.unwrap();
    assert_eq!(fixture.handler.fired().len(), 1);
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
            status_category: None,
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

#[tokio::test]
async fn with_whole_day_dates_a_due_day_set_that_morning_fires_at_nine_on_that_day() {
    use crate::domain::models::ScheduledDate;
    use crate::domain::schedule::Scheduled;
    use properties::domain::ports::{WholeDayDatesOff, WholeDayDatesOn};
    use std::sync::Arc;

    // 24 November, held at 00:00 UTC, set at 7:00 that morning in Los
    // Angeles: 9:00 there is still ahead.
    let due = TaskDate::new(at("2026-11-24T00:00:00Z"), false);
    let set_at = at("2026-11-24T15:00:00Z");
    for (whole_days, fired_at) in [
        (
            Arc::new(WholeDayDatesOn) as Arc<dyn properties::domain::ports::WholeDayDates>,
            Some(at("2026-11-24T17:00:00Z")),
        ),
        // Without the rollout it is still 23 November there, already past.
        (Arc::new(WholeDayDatesOff), None),
    ] {
        let mut fixture = fixture(Some("America/Los_Angeles"));
        fixture.sweep = fixture.sweep.with_whole_day_dates(whole_days);
        fixture.tasks.set(
            TASK,
            CurrentTask {
                owner: owner(),
                trashed: false,
                status: Some(StatusOption::IN_PROGRESS_UUID),
                date: Some(due),
            },
        );
        let schedule = DateSchedule::new(fixture.repo.clone(), Default::default());
        let scheduled = schedule
            .apply(
                DateChange::Set(ScheduledDate {
                    task_id: TASK,
                    kind: TaskDateKind::Due,
                    date: due,
                    set_at,
                }),
                set_at,
            )
            .await
            .unwrap();
        assert!(matches!(scheduled, Scheduled::Scheduled));

        fixture.sweep.round(due.wake_at()).await.unwrap();
        fixture
            .sweep
            .round(at("2026-11-24T17:00:00Z"))
            .await
            .unwrap();
        let fired = fixture.handler.fired();
        assert_eq!(fired.first().map(|firing| firing.fire_at), fired_at);
        assert!(fired.len() <= 1);
    }
}

#[tokio::test]
async fn the_rollout_is_asked_only_where_it_moves_the_firing() {
    use crate::domain::models::ScheduledDate;
    use properties::domain::ports::WholeDayDates;
    use std::future::{Future, ready};
    use std::pin::Pin;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct AskedRollout(AtomicUsize);

    impl WholeDayDates for AskedRollout {
        fn enabled_for<'a>(
            &'a self,
            _: &'a MacroUserIdStr<'_>,
        ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Box::pin(ready(true))
        }
    }

    // A stored 24 November is already 24 November at or east of UTC, and
    // without a zone it fires at 9:00 UTC either way.
    let due = TaskDate::new(at("2026-11-24T00:00:00Z"), false);
    let set_at = at("2026-11-23T00:00:00Z");
    for (zone, asked) in [
        (Some("Europe/Berlin"), false),
        (Some("Pacific/Kiritimati"), false),
        (None, false),
        (Some("America/Los_Angeles"), true),
    ] {
        let rollout = Arc::new(AskedRollout::default());
        let mut fixture = fixture(zone);
        fixture.sweep = fixture.sweep.with_whole_day_dates(rollout.clone());
        fixture.tasks.set(
            TASK,
            CurrentTask {
                owner: owner(),
                trashed: false,
                status: Some(StatusOption::IN_PROGRESS_UUID),
                date: Some(due),
            },
        );
        DateSchedule::new(fixture.repo.clone(), Default::default())
            .apply(
                DateChange::Set(ScheduledDate {
                    task_id: TASK,
                    kind: TaskDateKind::Due,
                    date: due,
                    set_at,
                }),
                set_at,
            )
            .await
            .unwrap();

        fixture.sweep.round(due.wake_at()).await.unwrap();
        assert_eq!(rollout.0.load(Ordering::SeqCst) > 0, asked, "{zone:?}");
    }
}

#[tokio::test]
async fn a_retry_keeps_the_planned_moment_when_the_rollout_answer_changes() {
    use crate::domain::models::ScheduledDate;
    use properties::domain::ports::{WholeDayDatesOff, WholeDayDatesOn};
    use std::sync::Arc;

    let due = TaskDate::new(at("2026-11-24T00:00:00Z"), false);
    let set_at = at("2026-11-20T00:00:00Z");
    let planned = at("2026-11-24T17:00:00Z");
    let mut fixture = fixture(Some("America/Los_Angeles"));
    fixture.sweep = fixture
        .sweep
        .with_whole_day_dates(Arc::new(WholeDayDatesOn));
    fixture.tasks.set(
        TASK,
        CurrentTask {
            owner: owner(),
            trashed: false,
            status: Some(StatusOption::IN_PROGRESS_UUID),
            date: Some(due),
        },
    );
    DateSchedule::new(fixture.repo.clone(), Default::default())
        .apply(
            DateChange::Set(ScheduledDate {
                task_id: TASK,
                kind: TaskDateKind::Due,
                date: due,
                set_at,
            }),
            set_at,
        )
        .await
        .unwrap();
    fixture.sweep.round(due.wake_at()).await.unwrap();

    fixture.handler.fail(true);
    fixture.sweep.round(planned).await.unwrap();
    assert!(fixture.handler.fired().is_empty());

    // The retry reads the rollout as off, which alone would fire it on 23
    // November under another id.
    fixture.handler.fail(false);
    fixture.sweep = fixture
        .sweep
        .with_whole_day_dates(Arc::new(WholeDayDatesOff));
    fixture
        .sweep
        .round(planned + RETRY_AFTER + Duration::seconds(1))
        .await
        .unwrap();
    let fired = fixture.handler.fired();
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].fire_at, planned);
}

#[tokio::test]
async fn a_row_planned_before_the_rollout_is_turned_on_moves_to_its_day() {
    use properties::domain::ports::{WholeDayDatesOff, WholeDayDatesOn};
    use std::sync::Arc;

    // 24 November held at 00:00 UTC, planned in Los Angeles while the
    // rollout was off: 9:00 on 23 November there.
    let due = TaskDate::new(at("2026-11-24T00:00:00Z"), false);
    let day_before = at("2026-11-23T17:00:00Z");
    let on_the_day = at("2026-11-24T17:00:00Z");
    let mut fixture = fixture(Some("America/Los_Angeles"));
    fixture.sweep = fixture
        .sweep
        .with_whole_day_dates(Arc::new(WholeDayDatesOff));
    fixture.task_due(due, at("2026-11-20T00:00:00Z"));
    fixture.sweep.round(due.wake_at()).await.unwrap();
    assert_eq!(
        fixture.repo.row(TASK, TaskDateKind::Due).unwrap().wake_at,
        day_before
    );

    fixture.sweep = fixture
        .sweep
        .with_whole_day_dates(Arc::new(WholeDayDatesOn));
    fixture.sweep.round(day_before).await.unwrap();
    assert!(fixture.handler.fired().is_empty());
    fixture.sweep.round(on_the_day).await.unwrap();
    let fired = fixture.handler.fired();
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].fire_at, on_the_day);
}

#[tokio::test]
async fn a_row_planned_for_its_day_keeps_it_when_the_rollout_is_turned_off() {
    use properties::domain::ports::{WholeDayDatesOff, WholeDayDatesOn};
    use std::sync::Arc;

    let due = TaskDate::new(at("2026-11-24T00:00:00Z"), false);
    let on_the_day = at("2026-11-24T17:00:00Z");
    let mut fixture = fixture(Some("America/Los_Angeles"));
    fixture.sweep = fixture
        .sweep
        .with_whole_day_dates(Arc::new(WholeDayDatesOn));
    fixture.task_due(due, at("2026-11-20T00:00:00Z"));
    fixture.sweep.round(due.wake_at()).await.unwrap();

    // Read as off, it would be 9:00 on 23 November, a day past.
    fixture.sweep = fixture
        .sweep
        .with_whole_day_dates(Arc::new(WholeDayDatesOff));
    fixture.sweep.round(on_the_day).await.unwrap();
    let fired = fixture.handler.fired();
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].fire_at, on_the_day);
}

#[tokio::test]
async fn a_late_first_firing_keeps_its_moment_for_the_retry() {
    use properties::domain::ports::{WholeDayDatesOff, WholeDayDatesOn};
    use std::sync::Arc;

    let due = TaskDate::new(at("2026-11-24T00:00:00Z"), false);
    let on_the_day = at("2026-11-24T17:00:00Z");
    let mut fixture = fixture(Some("America/Los_Angeles"));
    fixture.sweep = fixture
        .sweep
        .with_whole_day_dates(Arc::new(WholeDayDatesOn));
    fixture.task_due(due, at("2026-11-20T00:00:00Z"));

    // The sweep first reaches the row a minute after its moment.
    let late = on_the_day + Duration::minutes(1);
    fixture.handler.fail(true);
    fixture.sweep.round(late).await.unwrap();
    assert!(fixture.handler.fired().is_empty());
    assert_eq!(
        fixture.repo.row(TASK, TaskDateKind::Due).unwrap().wake_at,
        on_the_day
    );

    // Read as off, the retry would be for 23 November, too late to fire.
    fixture.handler.fail(false);
    fixture.sweep = fixture
        .sweep
        .with_whole_day_dates(Arc::new(WholeDayDatesOff));
    fixture
        .sweep
        .round(late + RETRY_AFTER + Duration::seconds(1))
        .await
        .unwrap();
    let fired = fixture.handler.fired();
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].fire_at, on_the_day);
}

#[tokio::test]
async fn a_retry_keeps_the_day_before_when_the_rollout_is_turned_on() {
    use properties::domain::ports::{WholeDayDatesOff, WholeDayDatesOn};
    use std::sync::Arc;

    let due = TaskDate::new(at("2026-11-24T00:00:00Z"), false);
    let day_before = at("2026-11-23T17:00:00Z");
    let mut fixture = fixture(Some("America/Los_Angeles"));
    fixture.sweep = fixture
        .sweep
        .with_whole_day_dates(Arc::new(WholeDayDatesOff));
    fixture.task_due(due, at("2026-11-20T00:00:00Z"));
    fixture.sweep.round(due.wake_at()).await.unwrap();
    fixture.handler.fail(true);
    fixture.sweep.round(day_before).await.unwrap();

    // The attempt may have reached the owner; moving it to 24 November now
    // would fire it again under another id.
    fixture.handler.fail(false);
    fixture.sweep = fixture
        .sweep
        .with_whole_day_dates(Arc::new(WholeDayDatesOn));
    fixture
        .sweep
        .round(day_before + RETRY_AFTER + Duration::seconds(1))
        .await
        .unwrap();
    let fired = fixture.handler.fired();
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].fire_at, day_before);
}
