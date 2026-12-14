use super::*;
use crate::indexes::index_ready;
use crate::set_windows::{CALENDAR_WINDOW_INDEX, SENT_WINDOW_INDEX, window_index};
use chrono::TimeZone;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

const VIEWER: &str = "macro|viewer@corp.test";

async fn insert_link(pool: &PgPool) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, $2, $3, 'GMAIL')"#,
        id,
        VIEWER,
        format!("viewer+{id}@corp.test"),
    )
    .execute(pool)
    .await
    .unwrap();
    id
}

fn at(minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 10, minute, 0).unwrap()
}

/// A thread whose newest message is at `latest`, or without one, last
/// updated at `updated`; in `set` or, with `in_set` false, in neither set.
async fn insert_thread(
    pool: &PgPool,
    link_id: Uuid,
    set: WindowSet,
    in_set: bool,
    latest: Option<DateTime<Utc>>,
    updated: DateTime<Utc>,
) -> Uuid {
    let id = Uuid::now_v7();
    let sent = (in_set && set == WindowSet::Sent).then_some(updated);
    let calendar = in_set && set == WindowSet::Calendar;
    sqlx::query!(
        r#"INSERT INTO email_threads
               (id, link_id, latest_outbound_message_ts, has_calendar_attachment,
                latest_non_spam_message_ts, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6)"#,
        id,
        link_id,
        sent,
        calendar,
        latest,
        updated,
    )
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn in_set_at(pool: &PgPool, link_id: Uuid, set: WindowSet, minute: u32) -> Uuid {
    insert_thread(pool, link_id, set, true, Some(at(minute)), at(0)).await
}

fn threads(rows: SetWindowRows) -> (Vec<Uuid>, Vec<Uuid>) {
    let (_, newer, window) = all_threads(rows);
    (newer, window)
}

/// The undated, newer and window threads a read found.
fn all_threads(rows: SetWindowRows) -> (Vec<Uuid>, Vec<Uuid>, Vec<Uuid>) {
    match rows {
        SetWindowRows::Threads {
            undated,
            newer,
            window,
        } => (
            undated,
            newer,
            window.iter().map(|thread| thread.id).collect(),
        ),
        SetWindowRows::TooManyNewer => panic!("expected threads"),
    }
}

/// A message in `thread`, a draft or not, dated or not.
async fn insert_message(
    pool: &PgPool,
    link_id: Uuid,
    thread_id: Uuid,
    is_draft: bool,
    date: Option<DateTime<Utc>>,
) {
    sqlx::query!(
        r#"INSERT INTO email_messages (id, thread_id, link_id, is_draft, internal_date_ts)
           VALUES ($1, $2, $3, $4, $5)"#,
        Uuid::now_v7(),
        thread_id,
        link_id,
        is_draft,
        date,
    )
    .execute(pool)
    .await
    .unwrap();
}

const SETS: [WindowSet; 2] = [WindowSet::Sent, WindowSet::Calendar];

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn each_window_index_is_ready_until_it_is_dropped(pool: PgPool) {
    for set in SETS {
        assert!(
            index_ready(&pool, window_index(set)).await.unwrap(),
            "{set:?}"
        );
    }
    sqlx::query!("DROP INDEX idx_email_threads_sent_view_latest_ts_id")
        .execute(&pool)
        .await
        .unwrap();
    assert!(!index_ready(&pool, SENT_WINDOW_INDEX).await.unwrap());
    assert!(index_ready(&pool, CALENDAR_WINDOW_INDEX).await.unwrap());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_window_holds_the_newest_threads_below_its_start_and_every_thread_after_it(pool: PgPool) {
    for set in SETS {
        let link = insert_link(&pool).await;
        let mut by_minute = Vec::new();
        for minute in 1..=10 {
            by_minute.push(in_set_at(&pool, link, set, minute).await);
            insert_thread(&pool, link, set, false, Some(at(minute)), at(0)).await;
        }
        let thread = |minute: usize| by_minute[minute - 1];

        let (newer, window) = threads(
            set_window(&pool, set, &[link], Some(at(6)), Some(100), 3)
                .await
                .unwrap(),
        );
        let mut newer_sorted = newer.clone();
        newer_sorted.sort();
        let mut expected_newer: Vec<Uuid> = (6..=10).map(thread).collect();
        expected_newer.sort();
        assert_eq!(
            newer_sorted, expected_newer,
            "{set:?}: at or after the start"
        );
        assert_eq!(
            window,
            vec![thread(5), thread(4), thread(3)],
            "{set:?}: the newest below the start, newest first"
        );

        let (newer, window) = threads(
            set_window(&pool, set, &[link], None, Some(100), 2)
                .await
                .unwrap(),
        );
        assert!(
            newer.is_empty(),
            "{set:?}: a first window starts above everything"
        );
        assert_eq!(window, vec![thread(10), thread(9)], "{set:?}");

        let (newer, window) = threads(
            set_window(&pool, set, &[link], Some(at(6)), None, 2)
                .await
                .unwrap(),
        );
        assert!(
            newer.is_empty(),
            "{set:?}: a later window skips the newer threads"
        );
        assert_eq!(window, vec![thread(5), thread(4)], "{set:?}");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn more_newer_threads_than_the_read_takes_are_too_many(pool: PgPool) {
    for set in SETS {
        let link = insert_link(&pool).await;
        for minute in 1..=10 {
            in_set_at(&pool, link, set, minute).await;
        }
        assert_eq!(
            set_window(&pool, set, &[link], Some(at(6)), Some(4), 3)
                .await
                .unwrap(),
            SetWindowRows::TooManyNewer,
            "{set:?}"
        );
        let (newer, _) = threads(
            set_window(&pool, set, &[link], Some(at(6)), Some(5), 3)
                .await
                .unwrap(),
        );
        assert_eq!(newer.len(), 5, "{set:?}: exactly the limit is not too many");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn newer_threads_count_against_the_limit_across_inboxes(pool: PgPool) {
    for set in SETS {
        let first = insert_link(&pool).await;
        let second = insert_link(&pool).await;
        for minute in 7..=9 {
            in_set_at(&pool, first, set, minute).await;
            in_set_at(&pool, second, set, minute).await;
        }
        let older = in_set_at(&pool, second, set, 2).await;
        assert_eq!(
            set_window(&pool, set, &[first, second], Some(at(6)), Some(5), 3)
                .await
                .unwrap(),
            SetWindowRows::TooManyNewer,
            "{set:?}: three in each inbox are six"
        );
        let (newer, window) = threads(
            set_window(&pool, set, &[first, second], Some(at(6)), Some(6), 3)
                .await
                .unwrap(),
        );
        assert_eq!((newer.len(), window), (6, vec![older]), "{set:?}");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn inboxes_merge_into_one_window_by_time_then_id(pool: PgPool) {
    for set in SETS {
        let first = insert_link(&pool).await;
        let second = insert_link(&pool).await;
        let a9 = in_set_at(&pool, first, set, 9).await;
        let a7 = in_set_at(&pool, first, set, 7).await;
        let a5 = in_set_at(&pool, first, set, 5).await;
        let b8 = in_set_at(&pool, second, set, 8).await;
        let b7 = in_set_at(&pool, second, set, 7).await;
        in_set_at(&pool, second, set, 3).await;
        let tied_newest = a7.max(b7);
        let tied_oldest = a7.min(b7);

        let (_, window) = threads(
            set_window(&pool, set, &[first, second], None, Some(100), 4)
                .await
                .unwrap(),
        );
        assert_eq!(window, vec![a9, b8, tied_newest, tied_oldest], "{set:?}");

        let (_, window) = threads(
            set_window(&pool, set, &[second], None, Some(100), 10)
                .await
                .unwrap(),
        );
        assert!(!window.contains(&a5), "{set:?}: only the inboxes asked for");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_thread_without_a_newest_message_sorts_at_its_last_update(pool: PgPool) {
    for set in SETS {
        let link = insert_link(&pool).await;
        let newest = in_set_at(&pool, link, set, 9).await;
        let undated = insert_thread(&pool, link, set, true, None, at(8)).await;
        let oldest = in_set_at(&pool, link, set, 7).await;

        let SetWindowRows::Threads { window, .. } =
            set_window(&pool, set, &[link], None, Some(100), 10)
                .await
                .unwrap()
        else {
            panic!("expected threads");
        };
        assert_eq!(
            window,
            vec![
                WindowThread {
                    id: newest,
                    latest_at: at(9)
                },
                WindowThread {
                    id: undated,
                    latest_at: at(8)
                },
                WindowThread {
                    id: oldest,
                    latest_at: at(7)
                },
            ],
            "{set:?}"
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn no_inbox_reads_nothing(pool: PgPool) {
    for set in SETS {
        assert_eq!(
            set_window(&pool, set, &[], None, Some(100), 10)
                .await
                .unwrap(),
            SetWindowRows::Threads {
                undated: Vec::new(),
                newer: Vec::new(),
                window: Vec::new()
            }
        );
    }
}

/// How long a window read may wait before it gives up: its 5 s statement
/// timeout, with room for a loaded test machine.
const WINDOW_READ_GIVES_UP_WITHIN: std::time::Duration = std::time::Duration::from_secs(8);

const STATEMENT_TIMEOUT_SQLSTATE: &str = "57014";

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_window_read_gives_up_after_its_timeout(pool: PgPool) -> anyhow::Result<()> {
    let link = insert_link(&pool).await;
    for set in SETS {
        let mut lock = pool.begin().await?;
        sqlx::query!("LOCK TABLE email_threads IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *lock)
            .await?;
        let started = std::time::Instant::now();
        let error = tokio::time::timeout(
            WINDOW_READ_GIVES_UP_WITHIN,
            set_window(&pool, set, &[link], None, Some(100), 10),
        )
        .await
        .expect("the read still waits on the lock: it has no statement timeout")
        .expect_err("the read waits on the lock until its timeout");
        let code = error
            .downcast_ref::<sqlx::Error>()
            .and_then(sqlx::Error::as_database_error)
            .and_then(|error| error.code())
            .map(|code| code.into_owned());
        assert_eq!(code.as_deref(), Some(STATEMENT_TIMEOUT_SQLSTATE), "{set:?}");
        assert!(started.elapsed() < WINDOW_READ_GIVES_UP_WITHIN, "{set:?}");
        lock.rollback().await?;
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_first_window_holds_every_thread_of_the_set_with_an_undated_draft(pool: PgPool) {
    for set in SETS {
        let link = insert_link(&pool).await;
        let other_link = insert_link(&pool).await;
        let old_with_draft = in_set_at(&pool, link, set, 1).await;
        insert_message(&pool, link, old_with_draft, true, None).await;
        insert_message(&pool, link, old_with_draft, true, None).await;
        let dated_draft = in_set_at(&pool, link, set, 2).await;
        insert_message(&pool, link, dated_draft, true, Some(at(2))).await;
        let undated_received = in_set_at(&pool, link, set, 3).await;
        insert_message(&pool, link, undated_received, false, None).await;
        let outside = insert_thread(&pool, link, set, false, Some(at(4)), at(0)).await;
        insert_message(&pool, link, outside, true, None).await;
        let other_inbox = in_set_at(&pool, other_link, set, 5).await;
        insert_message(&pool, other_link, other_inbox, true, None).await;
        for minute in 6..=9 {
            in_set_at(&pool, link, set, minute).await;
        }

        let (undated, newer, window) = all_threads(
            set_window(&pool, set, &[link], None, Some(100), 2)
                .await
                .unwrap(),
        );
        assert_eq!(
            undated,
            vec![old_with_draft],
            "{set:?}: once each, in the set, in the inboxes read, without a date"
        );
        assert!(newer.is_empty(), "{set:?}");
        assert_eq!(window.len(), 2, "{set:?}");

        let (undated, _, _) = all_threads(
            set_window(&pool, set, &[link], Some(at(6)), None, 2)
                .await
                .unwrap(),
        );
        assert!(undated.is_empty(), "{set:?}: a later window reads none");

        assert_eq!(
            set_window(&pool, set, &[link], Some(at(9)), Some(1), 2)
                .await
                .unwrap(),
            SetWindowRows::TooManyNewer,
            "{set:?}: the undated thread and the one newer thread pass a limit of one"
        );
        let (undated, newer, _) = all_threads(
            set_window(&pool, set, &[link], Some(at(9)), Some(2), 2)
                .await
                .unwrap(),
        );
        assert_eq!((undated.len(), newer.len()), (1, 1), "{set:?}");
    }
}
