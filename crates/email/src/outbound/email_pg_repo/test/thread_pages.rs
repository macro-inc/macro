//! A batch of message pages reads what each page would read alone.

use super::*;
use crate::domain::ports::MessagePageRequest;
use entity_access::domain::models::{
    AccessLevel, Entity, EntityAccessAuth, EntityAccessReceipt, EntityPermission, EntityType,
    ViewAccessLevel,
};

const THREAD_ONE: Uuid = uuid::uuid!("11111111-1111-1111-1111-111111111111");
const THREAD_TWO: Uuid = uuid::uuid!("22222222-2222-2222-2222-222222222222");
const REDIRECTED: Uuid = uuid::uuid!("33333333-3333-3333-3333-333333333333");
const ALT_THREAD: Uuid = uuid::uuid!("cccccccc-0000-0000-0000-0000000000c4");
const NO_THREAD: Uuid = uuid::uuid!("99999999-9999-9999-9999-999999999999");
const INBOX: Uuid = uuid::uuid!("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa");
const MOVED_DRAFT: Uuid = uuid::uuid!("ee000005-0000-0000-0000-000000000005");

fn request(
    auth: &EntityAccessAuth,
    thread_id: Uuid,
    access_level: AccessLevel,
    offset: i64,
    limit: i64,
) -> MessagePageRequest {
    MessagePageRequest {
        receipt: EntityAccessReceipt::<ViewAccessLevel>::try_new(
            auth.clone(),
            Entity {
                entity_type: EntityType::EmailThread,
                entity_id: thread_id.to_string(),
            },
            EntityPermission::AccessLevel { access_level },
        )
        .unwrap(),
        offset,
        limit,
    }
}

/// The fixture inbox's owner.
async fn owner(pool: &Pool<Postgres>) -> anyhow::Result<MacroUserIdStr<'static>> {
    let macro_id = sqlx::query_scalar!("SELECT macro_id FROM email_links WHERE id = $1", INBOX)
        .fetch_one(pool)
        .await?;
    Ok(MacroUserIdStr::try_from(macro_id)?)
}

/// Every shape a batch merges: owners and viewers, a redirect, a missing
/// thread, a thread asked for twice with overlapping pages, and a reply
/// draft from another inbox.
fn requests(owner: &MacroUserIdStr<'static>) -> anyhow::Result<Vec<MessagePageRequest>> {
    let owner = EntityAccessAuth::Authenticated(owner.clone());
    let stranger =
        EntityAccessAuth::Authenticated(MacroUserIdStr::try_from_email("stranger@example.com")?);
    Ok(vec![
        request(&owner, THREAD_ONE, AccessLevel::Owner, 0, 20),
        request(&owner, THREAD_TWO, AccessLevel::View, 0, 20),
        request(&owner, REDIRECTED, AccessLevel::View, 0, 20),
        request(&owner, ALT_THREAD, AccessLevel::Edit, 0, 20),
        request(&owner, NO_THREAD, AccessLevel::Owner, 0, 20),
        request(&owner, THREAD_ONE, AccessLevel::Owner, 1, 1),
        request(&stranger, THREAD_ONE, AccessLevel::View, 0, 20),
        request(
            &EntityAccessAuth::Unauthenticated,
            REDIRECTED,
            AccessLevel::View,
            0,
            20,
        ),
    ])
}

async fn alias_redirected(pool: &Pool<Postgres>) -> anyhow::Result<()> {
    sqlx::query!(
        "DELETE FROM email_messages WHERE thread_id = $1",
        REDIRECTED
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_thread_client_ids (client_id, link_id, thread_id) VALUES ($1, $2, $3)",
        REDIRECTED,
        INBOX,
        THREAD_ONE,
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn full_pages_match_each_thread_read_alone(pool: Pool<Postgres>) -> anyhow::Result<()> {
    alias_redirected(&pool).await?;
    let owner = owner(&pool).await?;
    let service = super::thread_unread::service(pool);

    let batched = service
        .get_message_pages_full_impl(requests(&owner)?)
        .await?;

    assert_eq!(batched.len(), requests(&owner)?.len());
    for (request, page) in requests(&owner)?.into_iter().zip(&batched) {
        let alone = service
            .get_thread_with_messages_impl(request.receipt, request.offset, request.limit)
            .await?
            .map(|thread| thread.messages);
        assert_eq!(format!("{page:?}"), format!("{alone:?}"));
    }
    let owner_page = batched[0].as_ref().unwrap();
    assert!(
        owner_page
            .iter()
            .any(|message| message.db_id == MOVED_DRAFT),
        "the owner's page carries the reply drafted in another inbox"
    );
    assert!(batched[4].is_none(), "a missing thread has no page");
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn parsed_pages_match_each_thread_read_alone(pool: Pool<Postgres>) -> anyhow::Result<()> {
    alias_redirected(&pool).await?;
    let owner = owner(&pool).await?;
    let service = super::thread_unread::service(pool);

    let batched = service
        .get_message_pages_parsed_impl(requests(&owner)?)
        .await?;

    assert_eq!(batched.len(), requests(&owner)?.len());
    for (request, page) in requests(&owner)?.into_iter().zip(&batched) {
        let alone = service
            .get_thread_parsed_impl(request.receipt, request.offset, request.limit)
            .await?
            .map(|thread| thread.messages);
        assert_eq!(format!("{page:?}"), format!("{alone:?}"));
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn pages_split_across_queries_match_each_thread_read_alone(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // More threads than one page query reads, so the batch spans chunks.
    let thread_ids: Vec<Uuid> = (0..60).map(|_| Uuid::new_v4()).collect();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) SELECT id, $2 FROM unnest($1::uuid[]) AS t(id)",
        &thread_ids,
        INBOX,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO email_messages (id, thread_id, link_id, internal_date_ts, subject)
           SELECT gen_random_uuid(), t.id, $2, now() - make_interval(mins => n), 'message ' || n
           FROM unnest($1::uuid[]) AS t(id) CROSS JOIN generate_series(1, 3) AS n"#,
        &thread_ids,
        INBOX,
    )
    .execute(&pool)
    .await?;
    let owner = EntityAccessAuth::Authenticated(owner(&pool).await?);
    let requests = || {
        thread_ids
            .iter()
            .map(|&thread_id| request(&owner, thread_id, AccessLevel::Owner, 0, 2))
            .collect::<Vec<_>>()
    };
    let service = super::thread_unread::service(pool);

    let batched = service.get_message_pages_full_impl(requests()).await?;

    for (request, page) in requests().into_iter().zip(&batched) {
        let alone = service
            .get_thread_with_messages_impl(request.receipt, request.offset, request.limit)
            .await?
            .map(|thread| thread.messages);
        assert_eq!(page.as_ref().map(Vec::len), Some(2));
        assert_eq!(format!("{page:?}"), format!("{alone:?}"));
    }
    Ok(())
}
