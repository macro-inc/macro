use std::sync::Arc;

use chrono::{NaiveDate, TimeDelta, TimeZone};
use entity_access::domain::models::{AccessLevel, Entity, EntityAccessReceipt, EntityPermission};

use super::*;
use crate::{
    domain::{
        events::TimeEntryTopicEvent,
        models::{
            EntrySpan, EntryValues, NewEntryRow, StartTimer, StopTimer, TIME_TRACKING_OFF,
            TimeEntrySource, TimerEnding,
        },
        planned::ReplacedSession,
        service::TimeTrackingService,
    },
    test_support::{
        AUTHOR, EDITOR, FakeAccess, FakeRepo, FixedRollout, OTHER_TASK, OUTSIDER,
        RecordingPublisher, RecordingUpdates, TASK, TestClock, VIEWER, noon, user,
    },
};

type Service =
    TimeTrackingServiceImpl<FakeRepo, FakeAccess, RecordingPublisher, RecordingUpdates, TestClock>;

struct Harness {
    service: Service,
    repo: FakeRepo,
    events: RecordingPublisher,
    updates: RecordingUpdates,
    clock: TestClock,
}

fn harness_with(rollout: bool) -> Harness {
    let repo = FakeRepo::with_live_tasks(&[TASK, OTHER_TASK]);
    let events = RecordingPublisher::default();
    let updates = RecordingUpdates::default();
    let clock = TestClock::at(noon());
    let service = TimeTrackingServiceImpl::new(
        repo.clone(),
        Arc::new(FakeAccess::team()),
        Arc::new(FixedRollout(rollout)),
        events.clone(),
        updates.clone(),
    )
    .with_clock(clock.clone());
    Harness {
        service,
        repo,
        events,
        updates,
        clock,
    }
}

fn harness() -> Harness {
    harness_with(true)
}

fn receipt<T: RequiredPermission>(
    user_id: &str,
    task_id: &str,
    access_level: AccessLevel,
) -> EntityAccessReceipt<T> {
    EntityAccessReceipt::try_new_authenticated_user(
        user(user_id),
        Entity {
            entity_id: task_id.to_string(),
            entity_type: EntityType::Document,
        },
        EntityPermission::AccessLevel { access_level },
    )
    .unwrap()
}

fn edit_receipt(user_id: &str, task_id: &str) -> TaskEditReceipt {
    receipt(user_id, task_id, AccessLevel::Edit)
}

fn view_receipt(user_id: &str, task_id: &str) -> TaskViewReceipt {
    receipt(user_id, task_id, AccessLevel::View)
}

/// Today at `hour`:`minute` UTC; the harness clock reads noon.
fn today(hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 20, hour, minute, 0)
        .single()
        .unwrap()
}

fn plan(id: u128, starts_at: DateTime<Utc>, ends_at: DateTime<Utc>) -> NewPlannedSession {
    NewPlannedSession {
        id: Some(Uuid::from_u128(id)),
        starts_at,
        ends_at,
    }
}

/// Store a session as if `user_id` had planned it, whatever their access now.
async fn planned_by(
    repo: &FakeRepo,
    id: u128,
    user_id: &str,
    task_id: &str,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
) -> PlannedSession {
    let row = NewSessionRow {
        id: Uuid::from_u128(id),
        task_id: task_id.to_string(),
        user_id: user(user_id),
        span: SessionSpan::new(starts_at, ends_at, noon()).unwrap(),
    };
    match repo.insert_session(&row).await.unwrap() {
        InsertSessionOutcome::Inserted(session) => session,
        other => panic!("expected an insert, got {other:?}"),
    }
}

fn sessions_of(task_id: &str) -> TimeTrackingChange {
    TimeTrackingChange {
        timer: false,
        task_id: Some(task_id.to_string()),
        planned_sessions: true,
    }
}

fn ids(sessions: &[PlannedSession]) -> Vec<u128> {
    sessions
        .iter()
        .map(|session| session.id.as_u128())
        .collect()
}

#[tokio::test]
async fn planning_stores_the_persons_session_and_tells_their_open_sessions() {
    let h = harness();

    let session = h
        .service
        .plan_session(
            &edit_receipt(AUTHOR, TASK),
            plan(1, today(14, 0), today(15, 30)),
        )
        .await
        .unwrap();

    assert_eq!(session.id, Uuid::from_u128(1));
    assert_eq!(session.task_id, TASK);
    assert_eq!(session.user_id, user(AUTHOR));
    assert_eq!(session.minutes, 90);
    assert_eq!(h.repo.stored_session(session.id), Some(session));
    assert_eq!(
        h.updates.sent(),
        vec![(AUTHOR.to_string(), sessions_of(TASK))]
    );
}

#[tokio::test]
async fn a_plan_is_never_logged_time() {
    let h = harness();

    h.service
        .plan_session(
            &edit_receipt(AUTHOR, TASK),
            plan(1, today(9, 0), today(11, 0)),
        )
        .await
        .unwrap();

    assert_eq!(h.repo.entry_count(), 0);
    assert_eq!(h.repo.total(TASK), 0);
    assert!(h.events.published().is_empty());
}

#[tokio::test]
async fn a_replayed_plan_returns_the_stored_session_and_tells_no_one_again() {
    let h = harness();
    let first = h
        .service
        .plan_session(
            &edit_receipt(AUTHOR, TASK),
            plan(1, today(14, 0), today(15, 0)),
        )
        .await
        .unwrap();

    let again = h
        .service
        .plan_session(
            &edit_receipt(AUTHOR, TASK),
            plan(1, today(16, 0), today(17, 0)),
        )
        .await
        .unwrap();

    assert_eq!(again, first);
    assert_eq!(h.updates.sent().len(), 1);
}

#[tokio::test]
async fn another_persons_session_id_is_refused() {
    let h = harness();
    planned_by(&h.repo, 1, AUTHOR, TASK, today(14, 0), today(15, 0)).await;

    let refused = h
        .service
        .plan_session(
            &edit_receipt(EDITOR, TASK),
            plan(1, today(14, 0), today(15, 0)),
        )
        .await;

    assert!(matches!(refused, Err(TimeTrackingError::Conflict(_))));
}

#[tokio::test]
async fn a_trashed_task_takes_no_plans() {
    let h = harness();
    h.repo.trash(TASK);

    let refused = h
        .service
        .plan_session(
            &edit_receipt(AUTHOR, TASK),
            plan(1, today(14, 0), today(15, 0)),
        )
        .await;

    assert!(matches!(refused, Err(TimeTrackingError::NotFound("task"))));
}

#[tokio::test]
async fn a_plan_breaking_the_length_rule_is_refused() {
    let h = harness();

    let refused = h
        .service
        .plan_session(
            &edit_receipt(AUTHOR, TASK),
            plan(1, today(14, 0), today(14, 0) + TimeDelta::hours(25)),
        )
        .await;

    assert!(matches!(refused, Err(TimeTrackingError::InvalidInput(_))));
    assert!(h.repo.stored_session(Uuid::from_u128(1)).is_none());
}

#[tokio::test]
async fn with_the_rollout_off_sessions_are_listed_but_not_written() {
    let h = harness_with(false);
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(9, 0), today(10, 0)).await;
    let author = user(AUTHOR);

    let planned = h
        .service
        .plan_session(
            &edit_receipt(AUTHOR, TASK),
            plan(2, today(14, 0), today(15, 0)),
        )
        .await;
    let moved = h
        .service
        .move_session(&author, session.id, today(10, 0), today(11, 0))
        .await;
    let removed = h.service.remove_session(&author, session.id).await;
    let logged = h
        .service
        .log_session(&author, session.id, LogPlannedSession::default())
        .await;

    for refused in [
        planned.map(|_| ()),
        moved.map(|_| ()),
        removed,
        logged.map(|_| ()),
    ] {
        assert!(matches!(
            refused,
            Err(TimeTrackingError::NotFound(TIME_TRACKING_OFF))
        ));
    }
    let page = h
        .service
        .task_sessions(
            &view_receipt(AUTHOR, TASK),
            PlannedSessionPageRequest::default(),
        )
        .await
        .unwrap();
    assert_eq!(page.sessions, vec![session]);
}

#[tokio::test]
async fn another_persons_session_does_not_exist_for_the_caller() {
    let h = harness();
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(9, 0), today(10, 0)).await;
    let editor = user(EDITOR);

    let read = h.service.session(&editor, session.id).await;
    let moved = h
        .service
        .move_session(&editor, session.id, today(10, 0), today(11, 0))
        .await;
    let removed = h.service.remove_session(&editor, session.id).await;
    let logged = h
        .service
        .log_session(&editor, session.id, LogPlannedSession::default())
        .await;

    for refused in [
        read.map(|_| ()),
        moved.map(|_| ()),
        removed,
        logged.map(|_| ()),
    ] {
        assert!(matches!(
            refused,
            Err(TimeTrackingError::NotFound(MISSING_SESSION))
        ));
    }
    assert_eq!(h.repo.stored_session(session.id), Some(session));
}

#[tokio::test]
async fn a_session_on_a_task_the_planner_no_longer_sees_is_not_found() {
    let h = harness();
    let session = planned_by(&h.repo, 1, OUTSIDER, TASK, today(9, 0), today(10, 0)).await;

    let read = h.service.session(&user(OUTSIDER), session.id).await;

    assert!(matches!(
        read,
        Err(TimeTrackingError::NotFound(MISSING_SESSION))
    ));
}

#[tokio::test]
async fn moving_gives_the_session_its_new_span() {
    let h = harness();
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(9, 0), today(10, 0)).await;

    let moved = h
        .service
        .move_session(&user(AUTHOR), session.id, today(13, 0), today(15, 0))
        .await
        .unwrap();

    assert_eq!(moved.starts_at, today(13, 0));
    assert_eq!(moved.ends_at, today(15, 0));
    assert_eq!(moved.minutes, 120);
    assert_eq!(h.repo.stored_session(session.id), Some(moved));
    assert_eq!(
        h.updates.sent(),
        vec![(AUTHOR.to_string(), sessions_of(TASK))]
    );
}

#[tokio::test]
async fn a_viewer_moves_and_removes_their_own_session() {
    let h = harness();
    let session = planned_by(&h.repo, 1, VIEWER, TASK, today(9, 0), today(10, 0)).await;
    let viewer = user(VIEWER);

    h.service
        .move_session(&viewer, session.id, today(10, 0), today(11, 0))
        .await
        .unwrap();
    h.service.remove_session(&viewer, session.id).await.unwrap();

    assert!(h.repo.stored_session(session.id).is_none());
}

#[tokio::test]
async fn a_session_on_a_trashed_task_does_not_move() {
    let h = harness();
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(9, 0), today(10, 0)).await;
    h.repo.trash(TASK);

    let refused = h
        .service
        .move_session(&user(AUTHOR), session.id, today(10, 0), today(11, 0))
        .await;

    assert!(matches!(refused, Err(TimeTrackingError::NotFound("task"))));
    assert_eq!(h.repo.stored_session(session.id), Some(session));
}

#[tokio::test]
async fn removing_takes_the_session_away_once() {
    let h = harness();
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(9, 0), today(10, 0)).await;
    let author = user(AUTHOR);

    h.service.remove_session(&author, session.id).await.unwrap();
    let again = h.service.remove_session(&author, session.id).await;

    assert!(h.repo.stored_session(session.id).is_none());
    assert!(matches!(
        again,
        Err(TimeTrackingError::NotFound(MISSING_SESSION))
    ));
    assert_eq!(
        h.updates.sent(),
        vec![(AUTHOR.to_string(), sessions_of(TASK))]
    );
}

#[tokio::test]
async fn a_tasks_panel_lists_only_the_callers_sessions_earliest_first_in_pages() {
    let h = harness();
    planned_by(&h.repo, 3, AUTHOR, TASK, today(15, 0), today(16, 0)).await;
    planned_by(&h.repo, 1, AUTHOR, TASK, today(9, 0), today(10, 0)).await;
    planned_by(&h.repo, 2, AUTHOR, TASK, today(9, 0), today(11, 0)).await;
    planned_by(&h.repo, 4, EDITOR, TASK, today(8, 0), today(9, 0)).await;
    planned_by(&h.repo, 5, AUTHOR, OTHER_TASK, today(8, 0), today(9, 0)).await;
    let receipt = view_receipt(AUTHOR, TASK);

    let first = h
        .service
        .task_sessions(
            &receipt,
            PlannedSessionPageRequest {
                limit: Some(2),
                after: None,
                from: None,
            },
        )
        .await
        .unwrap();
    let second = h
        .service
        .task_sessions(
            &receipt,
            PlannedSessionPageRequest {
                limit: Some(2),
                after: first.next_cursor,
                from: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(ids(&first.sessions), vec![1, 2]);
    assert_eq!(ids(&second.sessions), vec![3]);
    assert_eq!(second.next_cursor, None);
}

#[tokio::test]
async fn a_task_with_a_page_of_past_sessions_still_lists_the_next_one_from_an_instant() {
    let h = harness();
    for minute in 0..50 {
        planned_by(
            &h.repo,
            u128::from(minute) + 1,
            AUTHOR,
            TASK,
            today(8, minute),
            today(8, minute + 1),
        )
        .await;
    }
    planned_by(&h.repo, 100, AUTHOR, TASK, today(11, 30), today(12, 30)).await;
    planned_by(&h.repo, 101, AUTHOR, TASK, today(15, 0), today(16, 0)).await;
    let receipt = view_receipt(AUTHOR, TASK);

    let first_page = h
        .service
        .task_sessions(&receipt, PlannedSessionPageRequest::default())
        .await
        .unwrap();
    let from_noon = h
        .service
        .task_sessions(
            &receipt,
            PlannedSessionPageRequest {
                from: Some(today(12, 0)),
                ..PlannedSessionPageRequest::default()
            },
        )
        .await
        .unwrap();

    assert!(!ids(&first_page.sessions).contains(&100));
    assert_eq!(ids(&from_noon.sessions), vec![100, 101]);
    assert_eq!(from_noon.next_cursor, None);
}

#[tokio::test]
async fn a_page_of_more_than_200_sessions_is_refused() {
    let h = harness();

    let refused = h
        .service
        .task_sessions(
            &view_receipt(AUTHOR, TASK),
            PlannedSessionPageRequest {
                limit: Some(201),
                after: None,
                from: None,
            },
        )
        .await;

    assert!(matches!(refused, Err(TimeTrackingError::InvalidInput(_))));
}

#[tokio::test]
async fn a_span_lists_the_callers_overlapping_sessions_on_visible_live_tasks() {
    let h = harness();
    planned_by(&h.repo, 1, AUTHOR, TASK, today(8, 0), today(9, 0)).await;
    planned_by(&h.repo, 2, AUTHOR, TASK, today(8, 30), today(10, 0)).await;
    planned_by(&h.repo, 3, AUTHOR, OTHER_TASK, today(11, 0), today(12, 0)).await;
    planned_by(&h.repo, 4, AUTHOR, TASK, today(12, 0), today(13, 0)).await;
    planned_by(&h.repo, 5, EDITOR, TASK, today(10, 0), today(11, 0)).await;
    let range = SessionRange::new(today(9, 0), today(12, 0)).unwrap();

    let listed = h
        .service
        .sessions_between(&user(AUTHOR), range)
        .await
        .unwrap();
    assert_eq!(ids(&listed.sessions), vec![2, 3]);
    assert!(listed.complete);

    h.repo.trash(OTHER_TASK);
    let listed = h
        .service
        .sessions_between(&user(AUTHOR), range)
        .await
        .unwrap();
    assert_eq!(ids(&listed.sessions), vec![2]);
}

#[tokio::test]
async fn a_span_leaves_out_sessions_on_tasks_the_caller_no_longer_sees() {
    let h = harness();
    planned_by(&h.repo, 1, OUTSIDER, TASK, today(9, 0), today(10, 0)).await;

    let listed = h
        .service
        .sessions_between(
            &user(OUTSIDER),
            SessionRange::new(today(0, 0), today(23, 0)).unwrap(),
        )
        .await
        .unwrap();

    assert!(listed.sessions.is_empty());
    assert!(listed.complete);
}

#[tokio::test]
async fn a_span_with_more_than_500_sessions_says_it_is_incomplete() {
    let h = harness();
    for id in 0..=u128::from(MAX_RANGE_SESSIONS) {
        let starts_at = today(0, 0) + TimeDelta::minutes(i64::try_from(id).unwrap());
        planned_by(
            &h.repo,
            id + 1,
            AUTHOR,
            TASK,
            starts_at,
            starts_at + TimeDelta::minutes(1),
        )
        .await;
    }

    let listed = h
        .service
        .sessions_between(
            &user(AUTHOR),
            SessionRange::new(today(0, 0), today(23, 0)).unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(listed.sessions.len(), usize::from(MAX_RANGE_SESSIONS));
    assert!(!listed.complete);
}

fn entry(id: u128, user_id: &str, task_id: &str, date: u32) -> NewEntryRow {
    NewEntryRow {
        id: Uuid::from_u128(id),
        task_id: task_id.to_string(),
        user_id: user(user_id),
        values: EntryValues {
            date: NaiveDate::from_ymd_opt(2026, 11, date).unwrap(),
            minutes: 30,
            note: None,
            span: None,
        },
        source: TimeEntrySource::Manual,
    }
}

#[tokio::test]
async fn logged_time_lists_the_callers_entries_on_the_days_on_visible_live_tasks() {
    let h = harness();
    h.repo.put_entry(&entry(1, AUTHOR, TASK, 17));
    h.repo.put_entry(&entry(2, AUTHOR, OTHER_TASK, 18));
    h.repo.put_entry(&entry(3, AUTHOR, TASK, 19));
    h.repo.put_entry(&entry(4, EDITOR, TASK, 18));
    h.repo.put_entry(&entry(5, AUTHOR, TASK, 20));
    let days = DayRange::new(
        NaiveDate::from_ymd_opt(2026, 11, 18).unwrap(),
        NaiveDate::from_ymd_opt(2026, 11, 19).unwrap(),
    )
    .unwrap();

    let listed = h.service.logged_between(&user(AUTHOR), days).await.unwrap();
    let listed_ids: Vec<u128> = listed
        .entries
        .iter()
        .map(|entry| entry.id.as_u128())
        .collect();
    assert_eq!(listed_ids, vec![2, 3]);
    assert!(listed.complete);

    h.repo.trash(OTHER_TASK);
    let listed = h.service.logged_between(&user(AUTHOR), days).await.unwrap();
    assert_eq!(listed.entries.len(), 1);
}

#[tokio::test]
async fn logging_a_started_session_turns_it_into_an_entry_of_the_same_span() {
    let h = harness();
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(9, 0), today(10, 30)).await;

    let logged = h
        .service
        .log_session(
            &user(AUTHOR),
            session.id,
            LogPlannedSession {
                time_zone: Some(chrono_tz::Asia::Tokyo),
                note: Some("outline".to_string()),
            },
        )
        .await
        .unwrap();

    assert_eq!(logged.entry.id, session.id);
    assert_eq!(logged.entry.minutes, 90);
    assert_eq!(logged.entry.started_at, Some(session.starts_at));
    assert_eq!(logged.entry.ended_at, Some(session.ends_at));
    assert_eq!(
        logged.entry.date,
        NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()
    );
    assert_eq!(logged.entry.note.as_deref(), Some("outline"));
    assert_eq!(logged.entry.source, TimeEntrySource::Manual);
    assert_eq!(logged.total_minutes, 90);
    assert!(h.repo.stored_session(session.id).is_none());
    assert_eq!(h.repo.total(TASK), 90);
    let published = h.events.published();
    assert_eq!(published.len(), 1);
    assert!(matches!(published[0].1, TimeEntryTopicEvent::Logged(_)));
    assert_eq!(
        h.updates.sent(),
        vec![(AUTHOR.to_string(), sessions_of(TASK))]
    );
}

#[tokio::test]
async fn a_session_that_has_not_started_is_not_logged() {
    let h = harness();
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(13, 0), today(14, 0)).await;

    let refused = h
        .service
        .log_session(&user(AUTHOR), session.id, LogPlannedSession::default())
        .await;

    assert!(matches!(refused, Err(TimeTrackingError::InvalidInput(_))));
    assert_eq!(h.repo.stored_session(session.id), Some(session.clone()));

    h.clock.advance(TimeDelta::hours(1));
    h.service
        .log_session(&user(AUTHOR), session.id, LogPlannedSession::default())
        .await
        .unwrap();
}

#[tokio::test]
async fn logging_a_session_twice_logs_once() {
    let h = harness();
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(9, 0), today(10, 0)).await;
    let author = user(AUTHOR);

    let first = h
        .service
        .log_session(&author, session.id, LogPlannedSession::default())
        .await
        .unwrap();
    let again = h
        .service
        .log_session(&author, session.id, LogPlannedSession::default())
        .await
        .unwrap();

    assert_eq!(again, first);
    assert_eq!(h.repo.entry_count(), 1);
    assert_eq!(h.events.published().len(), 1);
    assert_eq!(h.updates.sent().len(), 1);
}

#[tokio::test]
async fn a_replayed_log_on_a_task_the_planner_no_longer_sees_is_not_found() {
    let h = harness();
    h.repo.put_entry(&entry(1, OUTSIDER, TASK, 20));

    let replayed = h
        .service
        .log_session(
            &user(OUTSIDER),
            Uuid::from_u128(1),
            LogPlannedSession::default(),
        )
        .await;

    assert!(matches!(
        replayed,
        Err(TimeTrackingError::NotFound(MISSING_SESSION))
    ));
}

#[tokio::test]
async fn planning_again_under_a_logged_sessions_id_plans_nothing() {
    let h = harness();
    let receipt = edit_receipt(AUTHOR, TASK);
    h.service
        .plan_session(&receipt, plan(1, today(9, 0), today(10, 0)))
        .await
        .unwrap();
    h.service
        .log_session(
            &user(AUTHOR),
            Uuid::from_u128(1),
            LogPlannedSession::default(),
        )
        .await
        .unwrap();

    let replanned = h
        .service
        .plan_session(&receipt, plan(1, today(9, 0), today(10, 0)))
        .await;

    assert!(matches!(replanned, Err(TimeTrackingError::Conflict(_))));
    assert_eq!(h.repo.stored_session(Uuid::from_u128(1)), None);
    assert_eq!(h.repo.entry_count(), 1);
}

#[tokio::test]
async fn a_planner_who_can_only_view_the_task_cannot_log_the_session() {
    let h = harness();
    let session = planned_by(&h.repo, 1, VIEWER, TASK, today(9, 0), today(10, 0)).await;

    let refused = h
        .service
        .log_session(&user(VIEWER), session.id, LogPlannedSession::default())
        .await;

    assert!(matches!(refused, Err(TimeTrackingError::Forbidden)));
    assert_eq!(h.repo.stored_session(session.id), Some(session));
    assert_eq!(h.repo.entry_count(), 0);
}

#[tokio::test]
async fn a_session_moved_while_logging_logs_where_it_moved_to() {
    let h = harness();
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(9, 0), today(10, 0)).await;
    h.repo.move_elsewhere_before_next_logs(1);

    let logged = h
        .service
        .log_session(&user(AUTHOR), session.id, LogPlannedSession::default())
        .await
        .unwrap();

    assert_eq!(logged.entry.started_at, Some(today(9, 1)));
    assert_eq!(logged.entry.ended_at, Some(today(10, 1)));
}

#[tokio::test]
async fn a_session_that_keeps_moving_while_logging_is_left_alone() {
    let h = harness();
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(9, 0), today(10, 0)).await;
    h.repo.move_elsewhere_before_next_logs(u8::MAX);

    let refused = h
        .service
        .log_session(&user(AUTHOR), session.id, LogPlannedSession::default())
        .await;

    assert!(matches!(refused, Err(TimeTrackingError::Conflict(_))));
    assert!(h.repo.stored_session(session.id).is_some());
    assert_eq!(h.repo.entry_count(), 0);
}

#[tokio::test]
async fn a_session_whose_id_another_entry_has_is_not_logged() {
    let h = harness();
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(9, 0), today(10, 0)).await;
    h.repo.put_entry(&NewEntryRow {
        values: EntryValues {
            span: Some(EntrySpan {
                started_at: today(7, 0),
                ended_at: today(8, 0),
            }),
            ..entry(1, EDITOR, TASK, 20).values
        },
        ..entry(1, EDITOR, TASK, 20)
    });

    let refused = h
        .service
        .log_session(&user(AUTHOR), session.id, LogPlannedSession::default())
        .await;

    assert!(matches!(refused, Err(TimeTrackingError::Conflict(_))));
    assert_eq!(h.repo.stored_session(session.id), Some(session));
    assert_eq!(
        h.repo
            .stored_entry(Uuid::from_u128(1))
            .map(|entry| entry.user_id),
        Some(user(EDITOR))
    );
}

fn start_from(session: &PlannedSession) -> StartTimer {
    StartTimer {
        id: Some(Uuid::from_u128(0x71)),
        planned_session_id: Some(session.id),
        ..StartTimer::default()
    }
}

fn stop_now() -> StopTimer {
    StopTimer {
        timer_id: Uuid::from_u128(0x71),
        time_zone: None,
        ending: TimerEnding::Now,
    }
}

fn timer_only() -> TimeTrackingChange {
    TimeTrackingChange {
        timer: true,
        task_id: None,
        planned_sessions: false,
    }
}

#[tokio::test]
async fn a_timer_started_from_a_session_takes_its_place_when_stopped() {
    let h = harness();
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(12, 0), today(13, 0)).await;

    let started = h
        .service
        .start_timer(&edit_receipt(AUTHOR, TASK), start_from(&session))
        .await
        .unwrap();
    h.clock.advance(TimeDelta::minutes(40));
    let stopped = h
        .service
        .stop_timer(&user(AUTHOR), stop_now())
        .await
        .unwrap();

    assert_eq!(started.timer.planned_session_id, Some(session.id));
    let logged = stopped.logged.expect("the saved entry");
    assert_eq!(logged.entry.minutes, 40);
    assert_eq!(logged.entry.started_at, Some(today(12, 0)));
    assert_eq!(logged.entry.ended_at, Some(today(12, 40)));
    assert_eq!(stopped.replaced_session_id, Some(session.id));
    assert_eq!(h.repo.stored_session(session.id), None);
    assert_eq!(
        h.updates.sent(),
        vec![
            (AUTHOR.to_string(), timer_only()),
            (
                AUTHOR.to_string(),
                TimeTrackingChange {
                    timer: true,
                    task_id: Some(TASK.to_string()),
                    planned_sessions: true,
                },
            ),
        ]
    );
}

#[tokio::test]
async fn a_timer_stopped_within_half_a_minute_leaves_its_session_as_it_was() {
    let h = harness();
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(12, 0), today(13, 0)).await;
    h.service
        .start_timer(&edit_receipt(AUTHOR, TASK), start_from(&session))
        .await
        .unwrap();
    h.clock.advance(TimeDelta::seconds(20));

    let stopped = h
        .service
        .stop_timer(&user(AUTHOR), stop_now())
        .await
        .unwrap();

    assert_eq!(stopped.logged, None);
    assert_eq!(stopped.replaced_session_id, None);
    assert_eq!(h.repo.stored_session(session.id), Some(session));
    assert_eq!(h.repo.entry_count(), 0);
}

#[tokio::test]
async fn starting_from_another_persons_session_or_another_tasks_is_not_found() {
    let h = harness();
    let editors = planned_by(&h.repo, 1, EDITOR, TASK, today(12, 0), today(13, 0)).await;
    let other_task = planned_by(&h.repo, 2, AUTHOR, OTHER_TASK, today(12, 0), today(13, 0)).await;

    for session in [&editors, &other_task] {
        let refused = h
            .service
            .start_timer(&edit_receipt(AUTHOR, TASK), start_from(session))
            .await;
        assert!(matches!(
            refused,
            Err(TimeTrackingError::NotFound(MISSING_SESSION))
        ));
    }
    assert_eq!(h.repo.stored_timer(AUTHOR), None);
    assert_eq!(h.updates.sent(), vec![]);
}

fn restore(session: ReplacedSession) -> StartTimer {
    StartTimer {
        id: Some(Uuid::from_u128(0x73)),
        started_at: Some(today(12, 0)),
        restore_session: Some(session),
        ..StartTimer::default()
    }
}

#[tokio::test]
async fn undo_on_a_switch_plans_the_replaced_session_again_and_starts_from_it() {
    let h = harness();
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(12, 0), today(13, 0)).await;
    h.service
        .start_timer(&edit_receipt(AUTHOR, TASK), start_from(&session))
        .await
        .unwrap();
    h.clock.advance(TimeDelta::minutes(40));
    let switched = h
        .service
        .start_timer(
            &edit_receipt(AUTHOR, OTHER_TASK),
            StartTimer {
                id: Some(Uuid::from_u128(0x72)),
                ..StartTimer::default()
            },
        )
        .await
        .unwrap();
    let replaced = ReplacedSession {
        id: session.id,
        starts_at: today(12, 0),
        ends_at: today(13, 0),
    };
    assert_eq!(switched.stopped_replaced_session, Some(replaced));
    assert_eq!(h.repo.stored_session(session.id), None);

    h.service
        .discard_timer(&user(AUTHOR), Uuid::from_u128(0x72))
        .await
        .unwrap();
    let restarted = h
        .service
        .start_timer(&edit_receipt(AUTHOR, TASK), restore(replaced))
        .await
        .unwrap();

    assert_eq!(restarted.timer.started_at, today(12, 0));
    assert_eq!(restarted.timer.planned_session_id, Some(session.id));
    let back = h.repo.stored_session(session.id).expect("the session back");
    assert_eq!(
        (back.user_id, back.task_id, back.starts_at, back.ends_at),
        (user(AUTHOR), TASK.to_string(), today(12, 0), today(13, 0))
    );
    assert_eq!(
        h.updates.sent().last(),
        Some(&(
            AUTHOR.to_string(),
            TimeTrackingChange {
                timer: true,
                task_id: None,
                planned_sessions: true,
            },
        ))
    );
}

#[tokio::test]
async fn a_restore_with_a_session_to_start_from_or_outside_the_session_rules_is_refused() {
    let h = harness();
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(12, 0), today(13, 0)).await;
    let span = ReplacedSession {
        id: Uuid::from_u128(2),
        starts_at: today(12, 0),
        ends_at: today(13, 0),
    };
    let both = StartTimer {
        planned_session_id: Some(session.id),
        ..restore(span)
    };
    let backwards = restore(ReplacedSession {
        ends_at: today(11, 0),
        ..span
    });

    for start in [both, backwards] {
        let refused = h
            .service
            .start_timer(&edit_receipt(AUTHOR, TASK), start)
            .await;
        assert!(
            matches!(refused, Err(TimeTrackingError::InvalidInput(_))),
            "{refused:?}"
        );
    }
    assert_eq!(h.repo.stored_timer(AUTHOR), None);
    assert_eq!(h.repo.stored_session(span.id), None);
}

#[tokio::test]
async fn closing_a_task_releases_everyones_sessions_not_yet_started_and_tells_each_planner() {
    let h = harness();
    let started = planned_by(&h.repo, 1, AUTHOR, TASK, today(11, 0), today(13, 0)).await;
    let authors = planned_by(&h.repo, 2, AUTHOR, TASK, today(14, 0), today(15, 0)).await;
    let authors_later = planned_by(&h.repo, 3, AUTHOR, TASK, today(16, 0), today(17, 0)).await;
    let editors = planned_by(&h.repo, 4, EDITOR, TASK, today(14, 0), today(15, 0)).await;
    let elsewhere = planned_by(&h.repo, 5, AUTHOR, OTHER_TASK, today(14, 0), today(15, 0)).await;
    h.repo.put_entry(&entry(9, AUTHOR, TASK, 19));
    h.repo.close(TASK, noon());

    let people = h.service.release_task_sessions(TASK, noon()).await.unwrap();

    assert_eq!(people, 2);
    assert_eq!(h.repo.stored_session(started.id), Some(started));
    assert_eq!(h.repo.stored_session(elsewhere.id), Some(elsewhere));
    for released in [authors, authors_later, editors] {
        assert_eq!(h.repo.stored_session(released.id), None);
    }
    assert_eq!(h.repo.entry_count(), 1);
    let mut told = h.updates.sent();
    told.sort_by(|left, right| left.0.cmp(&right.0));
    assert_eq!(
        told,
        vec![
            (AUTHOR.to_string(), sessions_of(TASK)),
            (EDITOR.to_string(), sessions_of(TASK)),
        ]
    );
    assert_eq!(
        h.service.release_task_sessions(TASK, noon()).await.unwrap(),
        0
    );
}

#[tokio::test]
async fn a_task_open_again_keeps_its_sessions_and_nobody_is_told() {
    let h = harness();
    let session = planned_by(&h.repo, 1, AUTHOR, TASK, today(14, 0), today(15, 0)).await;

    assert_eq!(
        h.service.release_task_sessions(TASK, noon()).await.unwrap(),
        0
    );

    assert_eq!(h.repo.stored_session(session.id), Some(session));
    assert_eq!(h.updates.sent(), vec![]);
}
