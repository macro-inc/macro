use chrono::{TimeZone, Utc};
use favorites_outbound::pg_favorites_repo::PgFavoritesRepo;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use readonly_pool::ReadOnlyPool;
use sqlx::PgPool;
use uuid::Uuid;

use super::{EmailSearchPgSource, WindowIndexes};
use search_service_core::email_search::{
    EmailSearchSource, ReceivedMail, ReceivedMessage, SetThread, SetWindowRead,
};
use search_service_core::sender_narrowing::SenderSearch;
use search_service_core::set_windows::WindowedSet;

const OWNER: &str = "macro|owner@example.com";

fn source(pool: &PgPool, index: &WindowIndexes) -> EmailSearchPgSource {
    EmailSearchPgSource {
        db: ReadOnlyPool(pool.clone()),
        favorites: PgFavoritesRepo::new(pool.clone()),
        window_indexes: index.clone(),
    }
}

async fn insert_link(pool: &PgPool, address: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, $2, $3, 'GMAIL')"#,
        id,
        OWNER,
        address,
    )
    .execute(pool)
    .await
    .unwrap();
    id
}

/// One inbox holding one message received from `ana@example.com`.
async fn inbox_with_mail_from_ana(pool: &PgPool) -> (Uuid, Uuid) {
    let link = insert_link(pool, "owner@example.com").await;
    let contact = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_contacts (id, link_id, email_address) VALUES ($1, $2, 'ana@example.com')",
        contact,
        link,
    )
    .execute(pool)
    .await
    .unwrap();
    let thread = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        thread,
        link,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO email_messages (id, thread_id, link_id, from_contact_id, internal_date_ts)
           VALUES ($1, $2, $3, $4, '2026-12-01T10:00:00Z')"#,
        Uuid::now_v7(),
        thread,
        link,
        contact,
    )
    .execute(pool)
    .await
    .unwrap();
    (link, thread)
}

fn sender(address: &str, link_ids: Vec<Uuid>, inbox_link_ids: Vec<Uuid>) -> SenderSearch {
    SenderSearch {
        condition_text: address.to_string(),
        address: address.to_string(),
        link_ids,
        inbox_link_ids,
        shared_thread_ids: Vec::new(),
    }
}

async fn drop_window_index(pool: &PgPool) {
    sqlx::query!("DROP INDEX idx_email_messages_from_contact_received_occurred")
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_sender_window_reads_the_senders_mail_once_its_index_is_ready(pool: PgPool) {
    let (link, thread) = inbox_with_mail_from_ana(&pool).await;
    let ana = sender("ana@example.com", vec![link], vec![link]);

    let read = source(&pool, &WindowIndexes::default())
        .received_from(&ana, None, 10)
        .await
        .unwrap();

    assert_eq!(
        read,
        ReceivedMail::Messages(vec![ReceivedMessage {
            thread_id: thread,
            received_at: Utc.with_ymd_and_hms(2026, 12, 1, 10, 0, 0).unwrap(),
        }])
    );
}

/// Before the migration that builds the index reaches a database, the window
/// is not read, so the search runs as it did; once the index is seen it is
/// trusted, and a missing one is looked for again only after a while.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn without_its_index_a_sender_window_is_not_read(pool: PgPool) {
    let (link, _) = inbox_with_mail_from_ana(&pool).await;
    let ana = sender("ana@example.com", vec![link], vec![link]);
    let checked_ready = WindowIndexes::default();
    source(&pool, &checked_ready)
        .received_from(&ana, None, 10)
        .await
        .unwrap();

    drop_window_index(&pool).await;
    let missing = WindowIndexes::default();
    assert_eq!(
        source(&pool, &missing)
            .received_from(&ana, None, 10)
            .await
            .unwrap(),
        ReceivedMail::IndexMissing
    );

    sqlx::query!(
        r#"CREATE INDEX idx_email_messages_from_contact_received_occurred
               ON email_messages (from_contact_id, COALESCE(internal_date_ts, created_at))
               WHERE NOT is_sent AND NOT is_draft"#
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        source(&pool, &missing)
            .received_from(&ana, None, 10)
            .await
            .unwrap(),
        ReceivedMail::IndexMissing,
        "a missing index is looked for again after a while, not on every search"
    );
    assert!(matches!(
        source(&pool, &WindowIndexes::default())
            .received_from(&ana, None, 10)
            .await
            .unwrap(),
        ReceivedMail::Messages(_)
    ));
    assert!(matches!(
        source(&pool, &checked_ready)
            .received_from(&ana, None, 10)
            .await
            .unwrap(),
        ReceivedMail::Messages(_)
    ));
}

/// An address of any inbox the caller reads is their own, also when the
/// search reads another inbox alone.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_address_of_the_callers_own_inbox_is_searched_as_before(pool: PgPool) {
    let (link, _) = inbox_with_mail_from_ana(&pool).await;
    let second = insert_link(&pool, "Second@Example.com").await;
    let own = sender("second@example.com", vec![link], vec![link, second]);

    assert_eq!(
        source(&pool, &WindowIndexes::default())
            .received_from(&own, None, 10)
            .await
            .unwrap(),
        ReceivedMail::OwnInbox
    );
}

/// One inbox with one thread in Sent and one in Calendar, its newest message
/// at 10:00 and 09:00.
async fn inbox_with_sent_and_calendar(pool: &PgPool) -> (Uuid, SetThread, SetThread) {
    let link = insert_link(pool, "owner@example.com").await;
    let sent = SetThread {
        thread_id: Uuid::now_v7(),
        latest_at: Utc.with_ymd_and_hms(2026, 12, 1, 10, 0, 0).unwrap(),
    };
    let calendar = SetThread {
        thread_id: Uuid::now_v7(),
        latest_at: Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).unwrap(),
    };
    for (thread, in_sent) in [(&sent, true), (&calendar, false)] {
        sqlx::query!(
            r#"INSERT INTO email_threads
                   (id, link_id, latest_outbound_message_ts, has_calendar_attachment,
                    latest_non_spam_message_ts)
               VALUES ($1, $2, $3, $4, $5)"#,
            thread.thread_id,
            link,
            in_sent.then_some(thread.latest_at),
            !in_sent,
            thread.latest_at,
        )
        .execute(pool)
        .await
        .unwrap();
    }
    (link, sent, calendar)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_set_window_reads_the_sets_threads_by_their_newest_message(pool: PgPool) {
    let (link, sent, calendar) = inbox_with_sent_and_calendar(&pool).await;
    sqlx::query!(
        r#"INSERT INTO email_messages (id, thread_id, link_id, is_draft)
           VALUES ($1, $2, $3, TRUE)"#,
        Uuid::now_v7(),
        sent.thread_id,
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    let source = source(&pool, &WindowIndexes::default());

    for (set, thread, undated) in [
        (WindowedSet::Sent, sent, vec![sent.thread_id]),
        (WindowedSet::Calendar, calendar, Vec::new()),
    ] {
        assert_eq!(
            source
                .set_window(&[link], set, None, Some(5), 10)
                .await
                .unwrap(),
            SetWindowRead::Threads {
                undated,
                newer: Vec::new(),
                window: vec![thread],
            },
            "{set:?}: a draft without a date in Sent's thread"
        );
    }
    assert_eq!(
        source
            .set_window(
                &[link],
                WindowedSet::Sent,
                Some(sent.latest_at),
                Some(5),
                10
            )
            .await
            .unwrap(),
        SetWindowRead::Threads {
            undated: vec![sent.thread_id],
            newer: vec![sent.thread_id],
            window: Vec::new(),
        },
        "a thread at the window's start is newer than it"
    );
    assert_eq!(
        source
            .set_window(
                &[link],
                WindowedSet::Sent,
                Some(sent.latest_at),
                Some(0),
                10
            )
            .await
            .unwrap(),
        SetWindowRead::TooManyNewer
    );
}

/// Each set's index is checked on its own: Sent's can still be building
/// while Calendar's is long there.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn without_its_index_a_set_window_is_not_read(pool: PgPool) {
    let (link, _, calendar) = inbox_with_sent_and_calendar(&pool).await;
    sqlx::query!("DROP INDEX idx_email_threads_sent_view_latest_ts_id")
        .execute(&pool)
        .await
        .unwrap();
    let source = source(&pool, &WindowIndexes::default());

    assert_eq!(
        source
            .set_window(&[link], WindowedSet::Sent, None, Some(5), 10)
            .await
            .unwrap(),
        SetWindowRead::IndexMissing
    );
    assert_eq!(
        source
            .set_window(&[link], WindowedSet::Calendar, None, Some(5), 10)
            .await
            .unwrap(),
        SetWindowRead::Threads {
            undated: Vec::new(),
            newer: Vec::new(),
            window: vec![calendar],
        }
    );
}
