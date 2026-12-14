use super::*;
use chrono::Duration;
use email_links_core::ports::LinkReads;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::{Pool, Postgres};

const LINK: &str = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
const THREAD: &str = "11111111-1111-1111-1111-111111111111";
const RECEIVED: &str = "ee000001-0000-0000-0000-000000000001";
const SENT: &str = "ee000002-0000-0000-0000-000000000002";
const DRAFT: &str = "ee000003-0000-0000-0000-000000000003";

fn id(value: &str) -> Uuid {
    Uuid::parse_str(value).unwrap()
}

async fn stored_receipt(pool: &PgPool, message: &str) -> (i32, Option<DateTime<Utc>>) {
    let row = sqlx::query!(
        "SELECT open_count, first_opened_at FROM email_message_read_receipts WHERE message_id = $1",
        id(message)
    )
    .fetch_one(pool)
    .await
    .unwrap();
    (row.open_count, row.first_opened_at)
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_message"))
)]
async fn tracking_follows_the_inbox_setting(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = ReadReceiptPgRepository(pool.clone());
    assert!(repo.tracking_enabled(id(LINK)).await?);

    sqlx::query!(
        "INSERT INTO email_settings (link_id, read_receipts_enabled) VALUES ($1, FALSE)",
        id(LINK)
    )
    .execute(&pool)
    .await?;
    assert!(!repo.tracking_enabled(id(LINK)).await?);

    sqlx::query!(
        "UPDATE email_settings SET read_receipts_enabled = TRUE WHERE link_id = $1",
        id(LINK)
    )
    .execute(&pool)
    .await?;
    assert!(repo.tracking_enabled(id(LINK)).await?);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_message"))
)]
async fn a_message_keeps_its_first_token(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = ReadReceiptPgRepository(pool);
    let first = ReadReceiptToken::generate();
    assert_eq!(repo.message_token(id(SENT), &first).await?, first);
    assert_eq!(
        repo.message_token(id(SENT), &ReadReceiptToken::generate())
            .await?,
        first
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_message"))
)]
async fn opens_count_only_for_sent_messages_outside_the_debounce(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = ReadReceiptPgRepository(pool.clone());
    let draft = repo
        .message_token(id(DRAFT), &ReadReceiptToken::generate())
        .await?;
    let sent = repo
        .message_token(id(SENT), &ReadReceiptToken::generate())
        .await?;
    let first = Utc::now();
    let debounce = Duration::seconds(5);

    assert!(
        !repo
            .record_open(
                &draft,
                first,
                first - debounce,
                ReadReceiptRequest::from_user_agent(None)
            )
            .await?
    );
    assert_eq!(stored_receipt(&pool, DRAFT).await, (0, None));

    assert!(
        repo.record_open(
            &sent,
            first,
            first - debounce,
            ReadReceiptRequest::from_user_agent(None)
        )
        .await?
    );
    let soon = first + Duration::seconds(1);
    assert!(
        !repo
            .record_open(
                &sent,
                soon,
                soon - debounce,
                ReadReceiptRequest::from_user_agent(None)
            )
            .await?
    );
    let later = first + Duration::minutes(1);
    assert!(
        repo.record_open(
            &sent,
            later,
            later - debounce,
            ReadReceiptRequest::from_user_agent(None)
        )
        .await?
    );

    let (count, first_opened_at) = stored_receipt(&pool, SENT).await;
    assert_eq!(count, 2);
    let events = repo.message_events(id(THREAD), id(SENT), None, 50).await?;
    assert_eq!(events.len(), 2);
    assert_eq!(
        events[0].observed_at.timestamp_micros(),
        later.timestamp_micros()
    );
    assert_eq!(
        events[1].observed_at.timestamp_micros(),
        first.timestamp_micros()
    );
    assert_eq!(
        first_opened_at.map(|at| at.timestamp_micros()),
        Some(first.timestamp_micros())
    );
    assert!(
        !repo
            .record_open(
                &ReadReceiptToken::generate(),
                later,
                later - debounce,
                ReadReceiptRequest::from_user_agent(None)
            )
            .await?
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_message"))
)]
async fn history_keeps_legacy_fetches_and_never_fabricates_events(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = ReadReceiptPgRepository(pool.clone());
    let token = repo
        .message_token(id(SENT), &ReadReceiptToken::generate())
        .await?;
    sqlx::query!(
        "UPDATE email_message_read_receipts SET open_count = 7 WHERE message_id = $1",
        id(SENT)
    )
    .execute(&pool)
    .await?;
    let now = Utc::now();
    let request =
        ReadReceiptRequest::from_user_agent(Some("Mozilla/5.0 (Windows NT 10.0) GoogleImageProxy"));
    assert!(
        repo.record_open(&token, now, now - Duration::seconds(5), request)
            .await?
    );
    // An older service can still count a fetch during the rolling deployment.
    sqlx::query!(
        "UPDATE email_message_read_receipts SET open_count = open_count + 1 WHERE message_id = $1",
        id(SENT)
    )
    .execute(&pool)
    .await?;
    let receipts = repo.thread_receipts(id(THREAD), 10).await?;
    assert_eq!(receipts[0].open_count, 9);
    assert_eq!(receipts[0].historical_open_count, 8);
    let events = repo.message_events(id(THREAD), id(SENT), None, 50).await?;
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0].source,
        email_core::read_receipts::ReadReceiptSource::Proxy
    );
    assert_eq!(
        events[0].device,
        email_core::read_receipts::ReadReceiptDevice::Unknown
    );
    assert!(
        repo.message_events(Uuid::now_v7(), id(SENT), None, 50)
            .await?
            .is_empty()
    );
    assert!(
        repo.message_events(id(THREAD), id(RECEIVED), None, 50)
            .await?
            .is_empty()
    );
    assert!(
        repo.recent_events(&[Uuid::now_v7()], None, 50)
            .await?
            .is_empty()
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_message"))
)]
async fn concurrent_fetches_create_one_event_and_recent_pages_do_not_repeat_it(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = ReadReceiptPgRepository(pool.clone());
    let token = repo
        .message_token(id(SENT), &ReadReceiptToken::generate())
        .await?;
    let now = Utc::now();
    let request = ReadReceiptRequest::from_user_agent(Some("Mozilla/5.0 (iPhone) Mobile"));
    let (first, second) = tokio::join!(
        repo.record_open(&token, now, now - Duration::seconds(5), request),
        repo.record_open(&token, now, now - Duration::seconds(5), request),
    );
    assert_ne!(first?, second?);
    let later = now + Duration::seconds(6);
    assert!(
        repo.record_open(&token, later, later - Duration::seconds(5), request)
            .await?
    );
    // Repeated activity in one thread occupies only one full-view row.
    assert_eq!(repo.recent_events(&[id(LINK)], None, 50).await?.len(), 1);
    sqlx::query!(
        "UPDATE email_messages SET is_sent = true, is_draft = false WHERE id = $1",
        id(DRAFT)
    )
    .execute(&pool)
    .await?;
    let other = repo
        .message_token(id(DRAFT), &ReadReceiptToken::generate())
        .await?;
    let newest = later + Duration::seconds(6);
    assert!(
        repo.record_open(&other, newest, newest - Duration::seconds(5), request)
            .await?
    );
    let page = repo.recent_events(&[id(LINK)], None, 1).await?;
    assert_eq!(page.len(), 1);
    let cursor = ReadReceiptCursor {
        observed_at: page[0].event.observed_at,
        id: page[0].event.id,
    };
    let next = repo.recent_events(&[id(LINK)], Some(&cursor), 1).await?;
    assert_eq!(next.len(), 1);
    assert_ne!(page[0].event.id, next[0].event.id);
    assert!(page[0].event.observed_at > next[0].event.observed_at);
    assert_eq!(repo.thread_receipts(id(THREAD), 10).await?[0].open_count, 2);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_message"))
)]
async fn thread_receipts_list_only_sent_messages_in_the_authorized_thread(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = ReadReceiptPgRepository(pool);
    for message in [RECEIVED, SENT] {
        repo.message_token(id(message), &ReadReceiptToken::generate())
            .await?;
    }

    let receipts = repo.thread_receipts(id(THREAD), 10).await?;
    assert_eq!(
        receipts,
        [MessageReadReceipt {
            message_id: id(SENT),
            open_count: 0,
            first_opened_at: None,
            last_opened_at: None,
            historical_open_count: 0,
        }]
    );
    assert!(repo.thread_receipts(Uuid::now_v7(), 10).await?.is_empty());
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_message"))
)]
async fn accessible_inboxes_include_the_owners_link(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = ReadReceiptPgRepository(pool.clone());
    let link = PgEmailLinks::new(pool.clone())
        .link_by_id(id(LINK))
        .await?
        .expect("fixture link exists");
    assert_eq!(repo.accessible_inboxes(&link.macro_id).await?, [id(LINK)]);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_message"))
)]
async fn authenticated_readers_deduplicate_independently_and_never_name_pixel_fetches(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    use email_core::read_receipts::{ReadReceiptDevice, ReadReceiptSource};
    let first_user = Uuid::now_v7();
    let second_user = Uuid::now_v7();
    for (id, email) in [
        (first_user, "first-reader@example.com"),
        (second_user, "second-reader@example.com"),
    ] {
        sqlx::query!("INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)", id, email, id.to_string())
            .execute(&pool).await?;
        sqlx::query!(
            r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
            format!("macro|{email}"),
            email,
            id
        )
        .execute(&pool)
        .await?;
    }
    let first = MacroUserIdStr::parse_from_str("macro|first-reader@example.com")?;
    let second = MacroUserIdStr::parse_from_str("macro|second-reader@example.com")?;
    let repo = ReadReceiptPgRepository(pool.clone());
    let token = repo
        .message_token(id(SENT), &ReadReceiptToken::generate())
        .await?;
    sqlx::query!(
        "UPDATE email_messages SET global_id = 'tracked-message@example.com' WHERE id = $1",
        id(SENT)
    )
    .execute(&pool)
    .await?;
    let target = ReadReceiptTarget {
        token: token.clone(),
        global_id: "tracked-message@example.com".to_owned(),
    };
    let now = Utc::now();
    let before = now - Duration::seconds(5);
    assert!(
        !repo
            .record_authenticated(
                &target,
                &first,
                &[id(LINK)],
                now,
                before,
                ReadReceiptDevice::Computer
            )
            .await?
    );
    let quoted = ReadReceiptTarget {
        token: token.clone(),
        global_id: "a-reply@example.com".to_owned(),
    };
    assert!(
        !repo
            .record_authenticated(
                &quoted,
                &first,
                &[],
                now,
                before,
                ReadReceiptDevice::Computer
            )
            .await?
    );
    let (one, duplicate) = tokio::join!(
        repo.record_authenticated(
            &target,
            &first,
            &[],
            now,
            before,
            ReadReceiptDevice::Computer
        ),
        repo.record_authenticated(
            &target,
            &first,
            &[],
            now,
            before,
            ReadReceiptDevice::Computer
        )
    );
    assert_ne!(one?, duplicate?);
    assert!(
        repo.record_authenticated(&target, &second, &[], now, before, ReadReceiptDevice::Phone)
            .await?
    );
    let later = now + Duration::seconds(6);
    assert!(
        repo.record_open(
            &token,
            later,
            later - Duration::seconds(5),
            ReadReceiptRequest::from_user_agent(Some("GoogleImageProxy"))
        )
        .await?
    );
    let events = repo.message_events(id(THREAD), id(SENT), None, 50).await?;
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].source, ReadReceiptSource::Proxy);
    assert_eq!(events[0].user_id, None);
    assert_eq!(events[0].device, ReadReceiptDevice::Unknown);
    assert!(events.iter().any(|event| event.user_id == Some(first_user)
        && event.source == ReadReceiptSource::Macro
        && event.device == ReadReceiptDevice::Computer));
    assert!(events.iter().any(|event| event.user_id == Some(second_user)
        && event.source == ReadReceiptSource::Macro
        && event.device == ReadReceiptDevice::Phone));
    assert_eq!(repo.thread_receipts(id(THREAD), 10).await?[0].open_count, 3);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_message"))
)]
async fn authenticated_open_body_cannot_escape_the_authorized_received_message(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    sqlx::query!("UPDATE email_messages SET body_html_sanitized = '<p>received body</p>', global_id = 'received-message@example.com'")
        .execute(&pool)
        .await?;
    let repo = ReadReceiptPgRepository(pool);
    assert_eq!(
        repo.received_html(id(THREAD), id(RECEIVED))
            .await?
            .as_ref()
            .map(|message| message.html.as_str()),
        Some("<p>received body</p>")
    );
    assert_eq!(
        repo.received_html(id(THREAD), id(RECEIVED))
            .await?
            .unwrap()
            .link_id,
        id(LINK)
    );
    assert!(
        repo.received_html(Uuid::now_v7(), id(RECEIVED))
            .await?
            .is_none()
    );
    assert!(repo.received_html(id(THREAD), id(SENT)).await?.is_none());
    assert!(
        repo.received_html(id("22222222-2222-2222-2222-222222222222"), id(DRAFT))
            .await?
            .is_none()
    );
    Ok(())
}
