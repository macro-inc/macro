use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::{Pool, Postgres};

const OWNER: &str = "macro|owner@example.com";
const OTHER: &str = "macro|other@example.com";
const LIVE: &str = "c1000000-0000-0000-0000-000000000001";
const TRASHED: &str = "c1000000-0000-0000-0000-000000000002";
const MISSING: &str = "c1000000-0000-0000-0000-000000000099";

async fn insert_chats(pool: &Pool<Postgres>) -> anyhow::Result<()> {
    sqlx::query!(
        r#"INSERT INTO "Chat" ("id", "name", "userId", "deletedAt")
           VALUES ($1, 'Live chat', $3, NULL), ($2, 'Trashed chat', $3, NOW())"#,
        LIVE,
        TRASHED,
        OWNER,
    )
    .execute(pool)
    .await?;
    Ok(())
}

fn found_ids(previews: &[ChatPreviewV2]) -> Vec<&str> {
    previews
        .iter()
        .filter_map(|preview| match preview {
            ChatPreviewV2::Found(data) => Some(data.chat_id.as_str()),
            ChatPreviewV2::DoesNotExist(_) => None,
        })
        .collect()
}

fn ids() -> Vec<String> {
    [LIVE, TRASHED, MISSING].map(str::to_owned).to_vec()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn trashed_chat_previews_only_for_its_owner(pool: Pool<Postgres>) -> anyhow::Result<()> {
    insert_chats(&pool).await?;
    let owner = MacroUserIdStr::try_from(OWNER.to_owned())?;
    let other = MacroUserIdStr::try_from(OTHER.to_owned())?;

    let for_owner = batch_get_document_preview_v2(&pool, &ids(), Some(&owner)).await?;
    let for_other = batch_get_document_preview_v2(&pool, &ids(), Some(&other)).await?;
    let for_nobody = batch_get_document_preview_v2(&pool, &ids(), None).await?;

    assert_eq!(found_ids(&for_owner), vec![LIVE, TRASHED]);
    assert_eq!(found_ids(&for_other), vec![LIVE]);
    assert_eq!(found_ids(&for_nobody), vec![LIVE]);
    // Every requested id answers, in request order.
    for previews in [&for_owner, &for_other, &for_nobody] {
        assert_eq!(previews.len(), 3);
        assert!(matches!(
            &previews[2],
            ChatPreviewV2::DoesNotExist(missing) if missing.chat_id == MISSING
        ));
    }
    Ok(())
}
