use chrono::{NaiveDate, TimeZone};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

use super::*;
use system_properties_core::model::StatusOption;
use time_tracking_core::{
    models::{EntrySpan, EntryValues, RunningTimer},
    planned::ReplacedSession,
    ports::{PreviousTimer, StartTimerOutcome, StopTimerOutcome, TimeTrackingRepository},
};

const AUTHOR: &str = "macro|author@example.com";
const EDITOR: &str = "macro|editor@example.com";
const TASK: &str = "00000000-0000-0000-0000-0000000000a1";
const OTHER_TASK: &str = "00000000-0000-0000-0000-0000000000a2";
const NOTE_DOCUMENT: &str = "00000000-0000-0000-0000-0000000000b1";
const TRASHED_TASK: &str = "00000000-0000-0000-0000-0000000000c1";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn at(day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, day, hour, minute, 0)
        .single()
        .unwrap()
}

fn span(starts_at: DateTime<Utc>, ends_at: DateTime<Utc>) -> SessionSpan {
    SessionSpan::new(starts_at, ends_at, at(20, 12, 0)).unwrap()
}

fn row(
    id: u128,
    user_id: &str,
    task_id: &str,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
) -> NewSessionRow {
    NewSessionRow {
        id: Uuid::from_u128(id),
        task_id: task_id.to_string(),
        user_id: user(user_id),
        span: span(starts_at, ends_at),
    }
}

async fn planned(
    repo: &PgTimeTrackingRepository,
    id: u128,
    user_id: &str,
    task_id: &str,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
) -> PlannedSession {
    match repo
        .insert_session(&row(id, user_id, task_id, starts_at, ends_at))
        .await
        .unwrap()
    {
        InsertSessionOutcome::Inserted(session) => session,
        other => panic!("expected an insert, got {other:?}"),
    }
}

async fn trash(pool: &PgPool, task_id: &str) {
    sqlx::query!(
        r#"UPDATE "Document" SET "deletedAt" = now() WHERE id = $1"#,
        task_id
    )
    .execute(pool)
    .await
    .unwrap();
}

fn ids(sessions: &[PlannedSession]) -> Vec<u128> {
    sessions
        .iter()
        .map(|session| session.id.as_u128())
        .collect()
}

fn entry_row(session: &PlannedSession) -> NewEntryRow {
    NewEntryRow {
        id: session.id,
        task_id: session.task_id.clone(),
        user_id: session.user_id.clone(),
        values: EntryValues {
            date: session.starts_at.date_naive(),
            minutes: session.minutes,
            note: None,
            span: Some(time_tracking_core::models::EntrySpan {
                started_at: session.starts_at,
                ended_at: session.ends_at,
            }),
        },
        source: time_tracking_core::models::TimeEntrySource::Manual,
    }
}

async fn stored_total(pool: &PgPool, task_id: &str) -> u32 {
    system_properties_outbound::time_logged::read_task_time_logged(pool, task_id)
        .await
        .unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn a_session_is_stored_once_and_only_on_a_live_task(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool);
    let first = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 30)).await;

    assert_eq!(first.minutes, 90);
    assert_eq!(repo.session(first.id).await?, Some(first.clone()));
    assert_eq!(
        repo.insert_session(&row(1, AUTHOR, TASK, at(21, 9, 0), at(21, 10, 0)))
            .await?,
        InsertSessionOutcome::Existing(first)
    );
    for task_id in [TRASHED_TASK, NOTE_DOCUMENT, "missing"] {
        assert_eq!(
            repo.insert_session(&row(2, AUTHOR, task_id, at(20, 9, 0), at(20, 10, 0)))
                .await?,
            InsertSessionOutcome::TaskUnavailable,
            "{task_id}"
        );
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn a_tasks_sessions_are_the_persons_own_earliest_first(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool);
    planned(&repo, 3, AUTHOR, TASK, at(21, 9, 0), at(21, 10, 0)).await;
    planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    planned(&repo, 2, AUTHOR, TASK, at(20, 9, 0), at(20, 11, 0)).await;
    planned(&repo, 4, EDITOR, TASK, at(19, 9, 0), at(19, 10, 0)).await;
    planned(&repo, 5, AUTHOR, OTHER_TASK, at(19, 9, 0), at(19, 10, 0)).await;

    let first = repo
        .task_sessions(TASK, &user(AUTHOR), 2, None, None)
        .await?;
    assert_eq!(ids(&first), vec![1, 2]);
    let after = first.last().map(|session| PlannedSessionCursor {
        starts_at: session.starts_at,
        id: session.id,
    });
    let rest = repo
        .task_sessions(TASK, &user(AUTHOR), 2, after, None)
        .await?;
    assert_eq!(ids(&rest), vec![3]);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn a_tasks_sessions_from_an_instant_are_the_ones_ending_after_it(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool);
    planned(&repo, 1, AUTHOR, TASK, at(19, 9, 0), at(19, 10, 0)).await;
    planned(&repo, 2, AUTHOR, TASK, at(20, 8, 0), at(20, 10, 0)).await;
    planned(&repo, 3, AUTHOR, TASK, at(20, 23, 0), at(21, 3, 0)).await;
    planned(&repo, 4, AUTHOR, TASK, at(19, 10, 0), at(20, 9, 30)).await;
    planned(&repo, 5, AUTHOR, TASK, at(20, 8, 0), at(20, 9, 0)).await;
    let from = Some(at(20, 9, 0));

    let first = repo
        .task_sessions(TASK, &user(AUTHOR), 2, None, from)
        .await?;
    assert_eq!(ids(&first), vec![4, 2]);
    let after = first.last().map(|session| PlannedSessionCursor {
        starts_at: session.starts_at,
        id: session.id,
    });
    let rest = repo
        .task_sessions(TASK, &user(AUTHOR), 2, after, from)
        .await?;
    assert_eq!(ids(&rest), vec![3]);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn a_span_lists_the_persons_sessions_overlapping_it_on_live_tasks(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool.clone());
    // Started a day before the span and still running into it.
    planned(&repo, 1, AUTHOR, TASK, at(19, 9, 30), at(20, 9, 30)).await;
    // Ended as the span began.
    planned(&repo, 2, AUTHOR, TASK, at(20, 8, 0), at(20, 9, 0)).await;
    planned(&repo, 3, AUTHOR, OTHER_TASK, at(20, 10, 0), at(20, 11, 0)).await;
    planned(&repo, 4, AUTHOR, TASK, at(20, 11, 0), at(20, 12, 0)).await;
    // Starts as the span ends.
    planned(&repo, 5, AUTHOR, TASK, at(20, 17, 0), at(20, 18, 0)).await;
    planned(&repo, 6, EDITOR, TASK, at(20, 10, 0), at(20, 11, 0)).await;
    let range = SessionRange::new(at(20, 9, 0), at(20, 17, 0))?;

    let listed = repo.sessions_between(&user(AUTHOR), range, 10).await?;
    assert_eq!(ids(&listed), vec![1, 3, 4]);
    let capped = repo.sessions_between(&user(AUTHOR), range, 2).await?;
    assert_eq!(ids(&capped), vec![1, 3]);

    trash(&pool, OTHER_TASK).await;
    let listed = repo.sessions_between(&user(AUTHOR), range, 10).await?;
    assert_eq!(ids(&listed), vec![1, 4]);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn days_list_the_persons_own_entries_on_live_tasks_oldest_first(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool.clone());
    let day = |date: u32| NaiveDate::from_ymd_opt(2026, 11, date).unwrap();
    for (id, user_id, task_id, date) in [
        (1, AUTHOR, TASK, 17),
        (2, AUTHOR, OTHER_TASK, 18),
        (3, AUTHOR, TASK, 19),
        (4, EDITOR, TASK, 18),
        (5, AUTHOR, TASK, 20),
    ] {
        repo.insert_entry(&NewEntryRow {
            id: Uuid::from_u128(id),
            task_id: task_id.to_string(),
            user_id: user(user_id),
            values: EntryValues {
                date: day(date),
                minutes: 30,
                note: None,
                span: None,
            },
            source: time_tracking_core::models::TimeEntrySource::Manual,
        })
        .await?;
    }
    let days = DayRange::new(day(18), day(19))?;
    let entry_ids = |entries: &[TimeEntry]| -> Vec<u128> {
        entries.iter().map(|entry| entry.id.as_u128()).collect()
    };

    let listed = repo.entries_between(&user(AUTHOR), days, 10).await?;
    assert_eq!(entry_ids(&listed), vec![2, 3]);

    trash(&pool, OTHER_TASK).await;
    let listed = repo.entries_between(&user(AUTHOR), days, 10).await?;
    assert_eq!(entry_ids(&listed), vec![3]);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn only_the_planner_moves_or_removes_a_session_on_a_live_task(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool.clone());
    let session = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    let later = span(at(20, 13, 0), at(20, 15, 0));

    assert_eq!(
        repo.move_session(session.id, &user(EDITOR), later).await?,
        MoveSessionOutcome::SessionMissing
    );
    assert_eq!(
        repo.remove_session(session.id, &user(EDITOR)).await?,
        RemoveSessionOutcome::SessionMissing
    );

    let MoveSessionOutcome::Moved(moved) =
        repo.move_session(session.id, &user(AUTHOR), later).await?
    else {
        panic!("expected the move to be written");
    };
    assert_eq!(
        (moved.starts_at, moved.ends_at, moved.minutes),
        (at(20, 13, 0), at(20, 15, 0), 120)
    );
    assert!(moved.updated_at >= session.updated_at);
    assert_eq!(moved.created_at, session.created_at);

    trash(&pool, TASK).await;
    assert_eq!(
        repo.move_session(session.id, &user(AUTHOR), later).await?,
        MoveSessionOutcome::TaskUnavailable
    );
    assert_eq!(
        repo.remove_session(session.id, &user(AUTHOR)).await?,
        RemoveSessionOutcome::TaskUnavailable
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn removing_a_session_takes_it_away(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool);
    let session = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;

    assert_eq!(
        repo.remove_session(session.id, &user(AUTHOR)).await?,
        RemoveSessionOutcome::Removed
    );
    assert_eq!(repo.session(session.id).await?, None);
    assert_eq!(
        repo.remove_session(session.id, &user(AUTHOR)).await?,
        RemoveSessionOutcome::SessionMissing
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn logging_replaces_the_session_with_its_entry_and_rewrites_the_total(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool.clone());
    let session = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 30)).await;

    let LogSessionOutcome::Logged(logged) =
        repo.log_session(&session, &entry_row(&session)).await?
    else {
        panic!("expected the session to be logged");
    };

    assert_eq!(logged.entry.id, session.id);
    assert_eq!(logged.entry.minutes, 90);
    assert_eq!(logged.entry.started_at, Some(session.starts_at));
    assert_eq!(logged.total_minutes, 90);
    assert_eq!(stored_total(&pool, TASK).await, 90);
    assert_eq!(repo.session(session.id).await?, None);
    assert_eq!(
        repo.log_session(&session, &entry_row(&session)).await?,
        LogSessionOutcome::SessionMissing
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn a_session_moved_since_it_was_read_is_not_logged(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool.clone());
    let read = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    sqlx::query!(
        "UPDATE time_planned_session SET updated_at = updated_at + interval '1 second' WHERE id = $1",
        read.id
    )
    .execute(&pool)
    .await?;

    assert_eq!(
        repo.log_session(&read, &entry_row(&read)).await?,
        LogSessionOutcome::Changed
    );
    assert!(repo.session(read.id).await?.is_some());
    assert_eq!(repo.entry(read.id).await?, None);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn a_session_whose_id_an_entry_has_stays_planned(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool.clone());
    let session = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    repo.insert_entry(&NewEntryRow {
        user_id: user(EDITOR),
        ..entry_row(&session)
    })
    .await?;

    assert_eq!(
        repo.log_session(&session, &entry_row(&session)).await?,
        LogSessionOutcome::IdTaken
    );
    assert_eq!(repo.session(session.id).await?, Some(session));
    assert_eq!(stored_total(&pool, TASK).await, 60);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn a_trashed_tasks_session_is_not_logged(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool.clone());
    let session = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    trash(&pool, TASK).await;

    assert_eq!(
        repo.log_session(&session, &entry_row(&session)).await?,
        LogSessionOutcome::TaskUnavailable
    );
    assert!(repo.session(session.id).await?.is_some());
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn sessions_go_with_their_task_and_their_planner(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool.clone());
    let on_task = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    let by_editor = planned(&repo, 2, EDITOR, OTHER_TASK, at(20, 9, 0), at(20, 10, 0)).await;

    sqlx::query!(r#"DELETE FROM "Document" WHERE id = $1"#, TASK)
        .execute(&pool)
        .await?;
    sqlx::query!(r#"DELETE FROM "User" WHERE id = $1"#, EDITOR)
        .execute(&pool)
        .await?;

    assert_eq!(repo.session(on_task.id).await?, None);
    assert_eq!(repo.session(by_editor.id).await?, None);
    Ok(())
}

fn timer_from(id: u128, task_id: &str, session: Option<&PlannedSession>) -> RunningTimer {
    RunningTimer {
        id: Uuid::from_u128(id),
        task_id: task_id.to_string(),
        started_at: at(20, 9, 0),
        planned_session_id: session.map(|session| session.id),
    }
}

fn timer_row(timer: &RunningTimer, user_id: &str, ended_at: DateTime<Utc>) -> NewEntryRow {
    NewEntryRow {
        id: timer.id,
        task_id: timer.task_id.clone(),
        user_id: user(user_id),
        values: EntryValues {
            date: timer.started_at.date_naive(),
            minutes: u16::try_from((ended_at - timer.started_at).num_minutes()).unwrap(),
            note: None,
            span: Some(EntrySpan {
                started_at: timer.started_at,
                ended_at,
            }),
        },
        source: time_tracking_core::models::TimeEntrySource::Timer,
    }
}

const NOT_REPLACED: StartTimerOutcome = StartTimerOutcome::Started {
    stopped: None,
    replaced_session: None,
};

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn a_timer_started_from_a_session_replaces_it_with_its_entry_when_stopped(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool.clone());
    let session = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    let timer = timer_from(0x71, TASK, Some(&session));

    assert_eq!(
        repo.start_timer(&user(AUTHOR), &timer, None, None).await?,
        NOT_REPLACED
    );
    assert_eq!(repo.timer(&user(AUTHOR)).await?, Some(timer.clone()));

    let stopped = repo
        .stop_timer(&timer_row(&timer, AUTHOR, at(20, 9, 50)))
        .await?;
    let StopTimerOutcome::Stopped {
        logged,
        replaced_session_id,
    } = stopped
    else {
        panic!("expected the timer saved, got {stopped:?}");
    };
    assert_eq!(replaced_session_id, Some(session.id));
    assert_eq!(logged.entry.minutes, 50);
    assert_eq!(logged.entry.ended_at, Some(at(20, 9, 50)));
    assert_eq!(repo.session(session.id).await?, None);
    assert_eq!(stored_total(&pool, TASK).await, 50);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn starting_the_next_timer_replaces_the_session_the_last_one_came_from(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool);
    let first_session = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    let next_session = planned(&repo, 2, AUTHOR, OTHER_TASK, at(20, 10, 0), at(20, 11, 0)).await;
    let first = timer_from(0x71, TASK, Some(&first_session));
    let next = timer_from(0x72, OTHER_TASK, Some(&next_session));
    repo.start_timer(&user(AUTHOR), &first, None, None).await?;

    let outcome = repo
        .start_timer(
            &user(AUTHOR),
            &next,
            Some(PreviousTimer::Stop(&timer_row(
                &first,
                AUTHOR,
                at(20, 9, 40),
            ))),
            None,
        )
        .await?;

    let StartTimerOutcome::Started {
        stopped: Some(stopped),
        replaced_session,
    } = outcome
    else {
        panic!("expected the first timer saved, got {outcome:?}");
    };
    assert_eq!(stopped.entry.id, first.id);
    assert_eq!(
        replaced_session,
        Some(ReplacedSession {
            id: first_session.id,
            starts_at: first_session.starts_at,
            ends_at: first_session.ends_at,
        })
    );
    assert_eq!(repo.session(first_session.id).await?, None);
    assert_eq!(repo.session(next_session.id).await?, Some(next_session));
    assert_eq!(repo.timer(&user(AUTHOR)).await?, Some(next));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn undo_plans_the_replaced_session_again_under_its_id_and_starts_from_it(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool);
    let session = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    let first = timer_from(0x71, TASK, Some(&session));
    let next = timer_from(0x72, OTHER_TASK, None);
    repo.start_timer(&user(AUTHOR), &first, None, None).await?;
    let stop_first = timer_row(&first, AUTHOR, at(20, 9, 40));
    repo.start_timer(
        &user(AUTHOR),
        &next,
        Some(PreviousTimer::Stop(&stop_first)),
        None,
    )
    .await?;

    let restarted = timer_from(0x73, TASK, Some(&session));
    assert_eq!(
        repo.start_timer(
            &user(AUTHOR),
            &restarted,
            Some(PreviousTimer::Drop(next.id)),
            Some(span(at(20, 9, 0), at(20, 10, 0))),
        )
        .await?,
        NOT_REPLACED
    );

    let back = repo.session(session.id).await?.expect("the session back");
    assert_eq!(
        (&back.user_id, &back.task_id, back.starts_at, back.ends_at),
        (
            &session.user_id,
            &session.task_id,
            session.starts_at,
            session.ends_at
        )
    );
    assert_eq!(repo.timer(&user(AUTHOR)).await?, Some(restarted.clone()));
    let StopTimerOutcome::Stopped {
        replaced_session_id,
        ..
    } = repo
        .stop_timer(&timer_row(&restarted, AUTHOR, at(20, 9, 50)))
        .await?
    else {
        panic!("expected the restarted timer stopped");
    };
    assert_eq!(replaced_session_id, Some(session.id));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn a_restore_under_another_persons_session_or_a_logged_id_starts_nothing(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool);
    let editors = planned(&repo, 1, EDITOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    let logged = planned(&repo, 2, AUTHOR, TASK, at(20, 11, 0), at(20, 12, 0)).await;
    repo.log_session(&logged, &entry_row(&logged)).await?;

    for taken in [&editors, &logged] {
        assert_eq!(
            repo.start_timer(
                &user(AUTHOR),
                &timer_from(0x71, TASK, Some(taken)),
                None,
                Some(span(at(20, 13, 0), at(20, 14, 0))),
            )
            .await?,
            StartTimerOutcome::SessionUnavailable,
            "{taken:?}"
        );
    }
    assert_eq!(repo.session(editors.id).await?, Some(editors));
    assert_eq!(repo.session(logged.id).await?, None);
    assert_eq!(repo.timer(&user(AUTHOR)).await?, None);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn only_the_persons_own_session_on_the_timers_task_starts_a_timer(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool);
    let editors = planned(&repo, 1, EDITOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    let other_task = planned(&repo, 2, AUTHOR, OTHER_TASK, at(20, 9, 0), at(20, 10, 0)).await;
    let mut gone = timer_from(0x71, TASK, None);
    gone.planned_session_id = Some(Uuid::from_u128(3));

    for timer in [
        timer_from(0x71, TASK, Some(&editors)),
        timer_from(0x71, TASK, Some(&other_task)),
        gone,
    ] {
        assert_eq!(
            repo.start_timer(&user(AUTHOR), &timer, None, None).await?,
            StartTimerOutcome::SessionUnavailable,
            "{timer:?}"
        );
    }
    assert_eq!(repo.timer(&user(AUTHOR)).await?, None);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn restarting_from_the_session_the_running_timer_replaces_changes_nothing(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool);
    let session = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    let first = timer_from(0x71, TASK, Some(&session));
    repo.start_timer(&user(AUTHOR), &first, None, None).await?;

    assert_eq!(
        repo.start_timer(
            &user(AUTHOR),
            &timer_from(0x72, TASK, Some(&session)),
            Some(PreviousTimer::Stop(&timer_row(
                &first,
                AUTHOR,
                at(20, 9, 40)
            ))),
            None,
        )
        .await?,
        StartTimerOutcome::SessionUnavailable
    );
    assert_eq!(repo.timer(&user(AUTHOR)).await?, Some(first.clone()));
    assert_eq!(repo.session(session.id).await?, Some(session));
    assert_eq!(repo.entry(first.id).await?, None);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn a_session_removed_while_its_timer_runs_leaves_the_timer_unlinked(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool);
    let session = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    let timer = timer_from(0x71, TASK, Some(&session));
    repo.start_timer(&user(AUTHOR), &timer, None, None).await?;

    repo.remove_session(session.id, &user(AUTHOR)).await?;

    assert_eq!(
        repo.timer(&user(AUTHOR)).await?,
        Some(timer_from(0x71, TASK, None))
    );
    let stopped = repo
        .stop_timer(&timer_row(&timer, AUTHOR, at(20, 9, 50)))
        .await?;
    assert!(
        matches!(
            stopped,
            StopTimerOutcome::Stopped {
                replaced_session_id: None,
                ..
            }
        ),
        "{stopped:?}"
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn a_discarded_timer_leaves_its_session_planned(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool);
    let session = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    let timer = timer_from(0x71, TASK, Some(&session));
    repo.start_timer(&user(AUTHOR), &timer, None, None).await?;

    assert!(repo.discard_timer(&user(AUTHOR), timer.id).await?);

    assert_eq!(repo.session(session.id).await?, Some(session));
    Ok(())
}

/// Saves the task's Status as `option` at `at`, as the properties service does.
async fn set_status(pool: &PgPool, task_id: &str, option: Uuid, at: DateTime<Utc>) {
    sqlx::query!(
        r#"
        INSERT INTO entity_properties
            (id, entity_id, entity_type, property_definition_id, values, updated_at,
             status_option_group)
        VALUES ($1, $2, 'TASK', $3,
                jsonb_build_object('type', 'SelectOption', 'value', jsonb_build_array($4::text)), $5,
                -- The group a Rust Status write stores with the value.
                (SELECT option_group FROM property_options WHERE id = $4::uuid))
        ON CONFLICT (entity_id, entity_type, property_definition_id)
        DO UPDATE SET values = EXCLUDED.values, updated_at = EXCLUDED.updated_at,
            status_option_group = EXCLUDED.status_option_group
        "#,
        Uuid::now_v7(),
        task_id,
        SystemPropertyKey::STATUS_UUID,
        option.to_string(),
        at,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn a_release_takes_everyones_sessions_not_started_on_that_task_only(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool.clone());
    let started = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    planned(&repo, 2, AUTHOR, TASK, at(21, 9, 0), at(21, 10, 0)).await;
    planned(&repo, 3, AUTHOR, TASK, at(22, 9, 0), at(22, 10, 0)).await;
    planned(&repo, 4, EDITOR, TASK, at(21, 9, 0), at(21, 10, 0)).await;
    let elsewhere = planned(&repo, 5, AUTHOR, OTHER_TASK, at(21, 9, 0), at(21, 10, 0)).await;
    let logged = planned(&repo, 6, AUTHOR, TASK, at(19, 9, 0), at(19, 10, 0)).await;
    repo.log_session(&logged, &entry_row(&logged)).await?;
    set_status(&pool, TASK, StatusOption::COMPLETED_UUID, at(20, 9, 30)).await;

    let mut people = repo.release_sessions(TASK, at(20, 9, 30)).await?;
    people.sort_by(|left, right| left.as_ref().cmp(right.as_ref()));

    assert_eq!(people, vec![user(AUTHOR), user(EDITOR)]);
    assert_eq!(repo.session(started.id).await?, Some(started));
    assert_eq!(repo.session(elsewhere.id).await?, Some(elsewhere));
    for released in [2, 3, 4] {
        assert_eq!(repo.session(Uuid::from_u128(released)).await?, None);
    }
    assert_eq!(stored_total(&pool, TASK).await, 60);
    assert_eq!(repo.release_sessions(TASK, at(20, 9, 30)).await?, vec![]);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn a_release_waits_for_a_stop_replacing_one_of_its_sessions(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool.clone());
    let session = planned(&repo, 1, AUTHOR, TASK, at(21, 9, 0), at(21, 10, 0)).await;
    let later = planned(&repo, 2, EDITOR, TASK, at(22, 9, 0), at(22, 10, 0)).await;
    let timer = timer_from(0x71, TASK, Some(&session));
    repo.start_timer(&user(AUTHOR), &timer, None, None).await?;
    set_status(&pool, TASK, StatusOption::COMPLETED_UUID, at(20, 12, 0)).await;

    // A stop's statements in its order, held open: the timer, then its session.
    let mut stop = pool.begin().await?;
    sqlx::query!(
        "DELETE FROM time_timer WHERE user_id = $1 AND id = $2",
        AUTHOR,
        timer.id,
    )
    .execute(&mut *stop)
    .await?;
    let mut release = tokio::spawn({
        let repo = repo.clone();
        async move { repo.release_sessions(TASK, at(20, 12, 0)).await }
    });
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(500), &mut release)
            .await
            .is_err(),
        "the release waits for the stop"
    );
    sqlx::query!("DELETE FROM time_planned_session WHERE id = $1", session.id)
        .execute(&mut *stop)
        .await?;
    stop.commit().await?;

    let people = release.await??;
    assert_eq!(people, vec![user(EDITOR)]);
    assert_eq!(repo.session(later.id).await?, None);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn an_old_close_spares_sessions_planned_after_the_task_reopened(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool.clone());
    set_status(&pool, TASK, StatusOption::COMPLETED_UUID, at(20, 9, 0)).await;
    set_status(&pool, TASK, StatusOption::IN_PROGRESS_UUID, at(20, 10, 0)).await;
    let replanned = planned(&repo, 1, AUTHOR, TASK, at(21, 9, 0), at(21, 10, 0)).await;

    assert_eq!(repo.release_sessions(TASK, at(20, 9, 0)).await?, vec![]);
    assert_eq!(repo.session(replanned.id).await?, Some(replanned.clone()));

    // Closed again once the replanned session was under way: the old close
    // takes only what the new one does.
    let later = planned(&repo, 2, EDITOR, TASK, at(22, 9, 0), at(22, 10, 0)).await;
    set_status(&pool, TASK, StatusOption::CANCELED_UUID, at(21, 9, 30)).await;

    assert_eq!(
        repo.release_sessions(TASK, at(20, 9, 0)).await?,
        vec![user(EDITOR)]
    );
    assert_eq!(repo.session(replanned.id).await?, Some(replanned));
    assert_eq!(repo.session(later.id).await?, None);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("time_tracking"))
)]
async fn a_logged_sessions_id_is_not_planned_again(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgTimeTrackingRepository::new(pool);
    let session = planned(&repo, 1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)).await;
    repo.log_session(&session, &entry_row(&session)).await?;

    assert_eq!(
        repo.insert_session(&row(1, AUTHOR, TASK, at(20, 9, 0), at(20, 10, 0)))
            .await?,
        InsertSessionOutcome::Logged
    );
    assert_eq!(repo.session(session.id).await?, None);
    Ok(())
}
