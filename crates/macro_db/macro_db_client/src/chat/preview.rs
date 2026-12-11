use std::collections::HashMap;

use macro_user_id::user_id::MacroUserIdStr;
use shared_types::chat::preview::{ChatPreviewData, ChatPreviewV2, WithChatId};

#[cfg(test)]
mod test;

/// Previews the given chats for `viewer_id`. Only its owner can still open a
/// chat in the trash, so for anyone else (or no viewer) it previews as not
/// existing. This applies no other access rule.
#[tracing::instrument(skip(db, viewer_id))]
pub async fn batch_get_document_preview_v2(
    db: &sqlx::Pool<sqlx::Postgres>,
    chat_ids: &[String],
    viewer_id: Option<&MacroUserIdStr<'_>>,
) -> anyhow::Result<Vec<ChatPreviewV2>> {
    let viewer_id: Option<&str> = viewer_id.map(|id| id.as_ref());
    let found_chats: Vec<ChatPreviewData> = sqlx::query_as!(
        ChatPreviewData,
        r#"
            SELECT
                c.id as chat_id,
                c.name as chat_name,
                c."userId" as owner,
                c."updatedAt"::timestamptz as "updated_at"
            FROM
                "Chat" c
            WHERE
                c."id" = ANY($1)
                AND (c."deletedAt" IS NULL OR c."userId" = $2)
        "#,
        chat_ids,
        viewer_id,
    )
    .fetch_all(db)
    .await?;

    let found: HashMap<String, ChatPreviewData> = found_chats
        .into_iter()
        .map(|row| (row.chat_id.clone(), row))
        .collect();

    Ok(chat_ids
        .iter()
        .map(|id| match found.get(id) {
            Some(row) => ChatPreviewV2::Found(row.clone()),
            None => ChatPreviewV2::DoesNotExist(WithChatId {
                chat_id: id.clone(),
            }),
        })
        .collect())
}
