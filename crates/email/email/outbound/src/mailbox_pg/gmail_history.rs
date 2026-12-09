use super::*;
use email_core::mailbox::{gmail_history::*, lifecycle::InboxLifecycleEffect};

#[cfg(test)]
mod test;

const MAX_INSERT_ROWS_PER_STATEMENT: usize = 500;

impl GmailHistoryRepository for PgMailboxSync {
    async fn commit_history(
        &self,
        link: Uuid,
        expected: &str,
        next: &str,
        work: &[HistoryWork],
    ) -> Result<(), MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        // The commit never writes the link, so a share lock is enough to hold
        // its lifecycle against a disconnect while letting CRM populations,
        // which share-lock it for their whole transaction, run alongside. The
        // timeout sends a commit that still cannot lock back for redelivery
        // instead of holding a pooled connection.
        let current=sqlx::query!(r#"SELECT h.history_id FROM email_links l JOIN email_gmail_histories h ON h.link_id=l.id
            WHERE l.id=$1 AND l.provider='GMAIL' AND l.is_sync_active AND l.disconnect_requested_at IS NULL FOR SHARE OF l FOR UPDATE OF h"#,link)
            .fetch_optional(&mut *tx).await.map_err(db_error)?.ok_or(MailboxError::Stale)?;
        if current.history_id != expected {
            return Err(MailboxError::Stale);
        }
        let batch_count = work.len().div_ceil(GMAIL_HISTORY_BATCH_SIZE);
        let mut ids = Vec::with_capacity(batch_count);
        let mut payloads = Vec::with_capacity(batch_count);
        for chunk in work.chunks(GMAIL_HISTORY_BATCH_SIZE) {
            ids.push(macro_uuid::generate_uuid_v7());
            payloads.push(
                serde_json::to_value(InboxLifecycleEffect::GmailHistoryBatch {
                    work: chunk.to_vec(),
                })
                .map_err(|_| MailboxError::Persistence)?,
            );
        }
        for (id_chunk, payload_chunk) in ids
            .chunks(MAX_INSERT_ROWS_PER_STATEMENT)
            .zip(payloads.chunks(MAX_INSERT_ROWS_PER_STATEMENT))
        {
            sqlx::query!(
                "INSERT INTO email_mailbox_lifecycle_outbox(id,link_id,payload) \
                 SELECT id,$1,payload FROM UNNEST($2::uuid[],$3::jsonb[]) AS batch(id,payload)",
                link,
                id_chunk,
                payload_chunk,
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        sqlx::query!(
            "UPDATE email_gmail_histories SET history_id=$2,updated_at=now() WHERE link_id=$1",
            link,
            next
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)
    }
}
