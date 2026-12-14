use super::*;
use crate::indexes::index_ready;
use crate::sender_mail::RECEIVED_FROM_INDEX;
use chrono::TimeZone;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

const OWNER: &str = "macro|owner@corp.test";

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

async fn insert_contact(pool: &PgPool, link_id: Uuid, address: &str) -> Uuid {
    sqlx::query_scalar!(
        r#"INSERT INTO email_contacts (id, link_id, email_address) VALUES ($1, $2, $3)
           RETURNING id"#,
        Uuid::now_v7(),
        link_id,
        address,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn insert_thread(pool: &PgPool, link_id: Uuid) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        id,
        link_id,
    )
    .execute(pool)
    .await
    .unwrap();
    id
}

#[derive(Clone, Copy)]
enum Kind {
    Received,
    Sent,
    Draft,
}

async fn insert_message(
    pool: &PgPool,
    link_id: Uuid,
    thread_id: Uuid,
    from: Uuid,
    kind: Kind,
    date: Option<DateTime<Utc>>,
) {
    sqlx::query!(
        r#"INSERT INTO email_messages
               (id, thread_id, link_id, from_contact_id, is_sent, is_draft, internal_date_ts)
           VALUES ($1, $2, $3, $4, $5, $6, $7)"#,
        Uuid::now_v7(),
        thread_id,
        link_id,
        from,
        matches!(kind, Kind::Sent),
        matches!(kind, Kind::Draft),
        date,
    )
    .execute(pool)
    .await
    .unwrap();
}

fn at(minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 10, minute, 0).unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_index_the_window_walks_is_ready_until_it_is_dropped(pool: PgPool) {
    assert!(index_ready(&pool, RECEIVED_FROM_INDEX).await.unwrap());

    sqlx::query!("DROP INDEX idx_email_messages_from_contact_received_occurred")
        .execute(&pool)
        .await
        .unwrap();
    assert!(!index_ready(&pool, RECEIVED_FROM_INDEX).await.unwrap());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_inbox_address_is_known_whatever_its_case(pool: PgPool) {
    let link = insert_link(&pool, "Owner@Corp.test").await;
    let other = insert_link(&pool, "second@corp.test").await;

    assert!(
        is_inbox_address(&pool, &[link], "owner@corp.test")
            .await
            .unwrap()
    );
    assert!(
        !is_inbox_address(&pool, &[other], "owner@corp.test")
            .await
            .unwrap()
    );
    assert!(
        !is_inbox_address(&pool, &[link], "ana@corp.test")
            .await
            .unwrap()
    );
}

/// The window reads every case of the sender's address in every inbox
/// searched, received mail alone, newest first, below `before`.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_window_holds_the_senders_newest_received_mail(pool: PgPool) {
    let link = insert_link(&pool, "owner@corp.test").await;
    let second = insert_link(&pool, "second@corp.test").await;
    let unsearched = insert_link(&pool, "third@corp.test").await;
    let ana = insert_contact(&pool, link, "ana@corp.test").await;
    let ana_cased = insert_contact(&pool, link, "Ana@Corp.test").await;
    let ana_second = insert_contact(&pool, second, "ana@corp.test").await;
    let ana_unsearched = insert_contact(&pool, unsearched, "ana@corp.test").await;
    let bea = insert_contact(&pool, link, "bea@corp.test").await;

    let newest = insert_thread(&pool, link).await;
    let cased = insert_thread(&pool, link).await;
    let in_second = insert_thread(&pool, second).await;
    let oldest = insert_thread(&pool, link).await;
    let undated = insert_thread(&pool, link).await;
    insert_message(&pool, link, newest, ana, Kind::Received, Some(at(50))).await;
    insert_message(&pool, link, cased, ana_cased, Kind::Received, Some(at(40))).await;
    insert_message(
        &pool,
        second,
        in_second,
        ana_second,
        Kind::Received,
        Some(at(30)),
    )
    .await;
    insert_message(&pool, link, oldest, ana, Kind::Received, Some(at(10))).await;
    insert_message(&pool, link, undated, ana, Kind::Received, None).await;

    let left_out = insert_thread(&pool, link).await;
    insert_message(&pool, link, left_out, ana, Kind::Sent, Some(at(45))).await;
    insert_message(&pool, link, left_out, ana, Kind::Draft, Some(at(44))).await;
    insert_message(&pool, link, left_out, bea, Kind::Received, Some(at(43))).await;
    let elsewhere = insert_thread(&pool, unsearched).await;
    insert_message(
        &pool,
        unsearched,
        elsewhere,
        ana_unsearched,
        Kind::Received,
        Some(at(42)),
    )
    .await;

    let links = [link, second];
    let all = received_from(&pool, &links, "ana@corp.test", Some(at(59)), 10)
        .await
        .unwrap();
    assert_eq!(
        all,
        vec![
            ReceivedMessage {
                thread_id: newest,
                received_at: at(50)
            },
            ReceivedMessage {
                thread_id: cased,
                received_at: at(40)
            },
            ReceivedMessage {
                thread_id: in_second,
                received_at: at(30)
            },
            ReceivedMessage {
                thread_id: oldest,
                received_at: at(10)
            },
        ],
        "mail without a date counts at when it was stored, after these"
    );

    let first = received_from(&pool, &links, "ana@corp.test", None, 1)
        .await
        .unwrap();
    assert_eq!(
        first.iter().map(|m| m.thread_id).collect::<Vec<_>>(),
        vec![undated],
        "with nothing before it, mail without a date counts as just stored"
    );

    let window = received_from(&pool, &links, "ana@corp.test", Some(at(40)), 2)
        .await
        .unwrap();
    assert_eq!(
        window.iter().map(|m| m.thread_id).collect::<Vec<_>>(),
        vec![in_second, oldest],
        "before is exclusive"
    );
}

/// Sent mail and drafts from the sender, from any searched inbox, at or after
/// the window's oldest message and before its start.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn own_mail_holds_mail_sent_as_the_sender_and_its_drafts(pool: PgPool) {
    let link = insert_link(&pool, "owner@corp.test").await;
    let alias = insert_contact(&pool, link, "Alias@corp.test").await;
    let owner = insert_contact(&pool, link, "owner@corp.test").await;

    let sent = insert_thread(&pool, link).await;
    let at_after = insert_thread(&pool, link).await;
    let too_old = insert_thread(&pool, link).await;
    let too_new = insert_thread(&pool, link).await;
    let undated = insert_thread(&pool, link).await;
    let draft = insert_thread(&pool, link).await;
    let by_owner = insert_thread(&pool, link).await;
    let received = insert_thread(&pool, link).await;
    insert_message(&pool, link, sent, alias, Kind::Sent, Some(at(30))).await;
    insert_message(&pool, link, at_after, alias, Kind::Sent, Some(at(20))).await;
    insert_message(&pool, link, too_old, alias, Kind::Sent, Some(at(19))).await;
    insert_message(&pool, link, too_new, alias, Kind::Sent, Some(at(40))).await;
    insert_message(&pool, link, undated, alias, Kind::Sent, None).await;
    insert_message(&pool, link, draft, alias, Kind::Draft, Some(at(1))).await;
    insert_message(&pool, link, by_owner, owner, Kind::Sent, Some(at(25))).await;
    insert_message(&pool, link, received, alias, Kind::Received, Some(at(25))).await;

    let threads = own_mail_threads(&pool, &[link], "alias@corp.test", at(20), Some(at(40)), 10)
        .await
        .unwrap()
        .expect("under the cap");
    let mut expected = vec![sent, at_after, draft];
    expected.sort();
    let mut threads = threads;
    threads.sort();
    assert_eq!(threads, expected);
}

/// More sent mail and drafts in the span than the cap, whoever sent them,
/// is too many to look through.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn too_much_own_mail_to_look_through_is_none(pool: PgPool) {
    let link = insert_link(&pool, "owner@corp.test").await;
    let owner = insert_contact(&pool, link, "owner@corp.test").await;
    let alias = insert_contact(&pool, link, "alias@corp.test").await;
    for minute in 0..3 {
        let thread = insert_thread(&pool, link).await;
        insert_message(
            &pool,
            link,
            thread,
            owner,
            Kind::Sent,
            Some(at(20 + minute)),
        )
        .await;
    }
    let draft = insert_thread(&pool, link).await;
    insert_message(&pool, link, draft, alias, Kind::Draft, None).await;

    let under = own_mail_threads(&pool, &[link], "alias@corp.test", at(0), None, 4)
        .await
        .unwrap();
    assert_eq!(under, Some(vec![draft]));
    let over = own_mail_threads(&pool, &[link], "alias@corp.test", at(0), None, 3)
        .await
        .unwrap();
    assert_eq!(over, None);
}
