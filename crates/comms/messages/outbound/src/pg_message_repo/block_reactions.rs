use super::PgMessageRepository;
use messages_core::{
    block_reactions::{BlockReactionRepository, DocumentBlockReaction, DocumentBlockReactions},
    ports::{MessageError, MessageRepository},
};
use std::collections::BTreeMap;

fn database_error(error: sqlx::Error) -> MessageError {
    // Database error details can include a row's emoji and user ID.
    let code = error.as_database_error().and_then(|error| error.code());
    match code.as_deref() {
        Some("23503") => MessageError::NotFound,
        Some("23514") => MessageError::Invalid("invalid block reaction"),
        _ => MessageError::Repository(
            rootcause::report!(
                "block reaction database operation failed (SQLSTATE {})",
                code.as_deref().unwrap_or("unavailable"),
            )
            .into(),
        ),
    }
}

impl BlockReactionRepository for PgMessageRepository {
    async fn live_document_file_type(
        &self,
        document_id: &str,
    ) -> Result<Option<String>, MessageError> {
        self.document_file_type(document_id).await
    }

    async fn list(&self, document_id: &str) -> Result<Vec<DocumentBlockReactions>, MessageError> {
        let mut tx = self.pool.begin().await.map_err(database_error)?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        let rows = sqlx::query!(
            r#"SELECT block_id, emoji, array_agg(user_id ORDER BY user_id) AS "users!"
               FROM document_block_reactions
               WHERE document_id = $1
               GROUP BY block_id, emoji
               ORDER BY block_id, emoji"#,
            document_id,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;

        let mut blocks = BTreeMap::<_, Vec<_>>::new();
        for row in rows {
            blocks
                .entry(row.block_id)
                .or_default()
                .push(DocumentBlockReaction {
                    emoji: row.emoji,
                    count: row.users.len(),
                    users: row.users,
                });
        }
        Ok(blocks
            .into_iter()
            .map(|(block_id, reactions)| DocumentBlockReactions {
                block_id,
                reactions,
            })
            .collect())
    }

    async fn set_reaction(
        &self,
        document_id: &str,
        block_id: &str,
        emoji: &str,
        user_id: &str,
        add: bool,
    ) -> Result<bool, MessageError> {
        let result = if add {
            sqlx::query!(
                "INSERT INTO document_block_reactions (document_id, block_id, emoji, user_id)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT DO NOTHING",
                document_id,
                block_id,
                emoji,
                user_id,
            )
            .execute(&self.pool)
            .await
        } else {
            sqlx::query!(
                "DELETE FROM document_block_reactions
                 WHERE document_id = $1 AND block_id = $2 AND emoji = $3 AND user_id = $4",
                document_id,
                block_id,
                emoji,
                user_id,
            )
            .execute(&self.pool)
            .await
        };
        Ok(result.map_err(database_error)?.rows_affected() > 0)
    }

    async fn clear(&self, document_id: &str, block_id: &str) -> Result<bool, MessageError> {
        let mut tx = self.pool.begin().await.map_err(database_error)?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        let result = sqlx::query!(
            "DELETE FROM document_block_reactions WHERE document_id = $1 AND block_id = $2",
            document_id,
            block_id,
        )
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;
        Ok(result.rows_affected() > 0)
    }
}
