use chrono::{NaiveDate, TimeZone};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

use super::*;
use crate::domain::{models::EntryValues, ports::TimeTrackingRepository};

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
            span: Some(crate::domain::models::EntrySpan {
                started_at: session.starts_at,
                ended_at: session.ends_at,
            }),
        },
        source: TimeEntrySource::Manual,
    }
}

async fn stored_total(pool: &PgPool, task_id: &str) -> u32 {
    system_properties::time_logged::read_task_time_logged(pool, task_id)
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

    let first = repo.task_sessions(TASK, &user(AUTHOR), 2, None).await?;
    assert_eq!(ids(&first), vec![1, 2]);
    let after = first.last().map(|session| PlannedSessionCursor {
        starts_at: session.starts_at,
        id: session.id,
    });
    let rest = repo.task_sessions(TASK, &user(AUTHOR), 2, after).await?;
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
            source: TimeEntrySource::Manual,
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
