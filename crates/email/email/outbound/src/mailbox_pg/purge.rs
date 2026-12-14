//! PostgreSQL transaction mechanics for the domain's incremental link purge.
//!
//! The purge is storage-latency bound; a covering `(link_id, thread_id, id)`
//! index was benchmarked and rejected.

use super::PgMailboxSync;
use email_core::mailbox::link_manager::purge::{
    LinkPurgeRepository, LinkPurgeTransaction, PurgeContact, PurgeMessage,
};
use email_links_core::ports::LinkWrites;
use email_links_outbound::PgEmailLinks;
use sqlx::{Postgres, Transaction};
use std::num::NonZeroU32;
use uuid::Uuid;

mod statements;
#[cfg(test)]
mod test;

/// One transaction holding the original advisory purge lock until commit or drop.
pub struct PgLinkPurgeTransaction(Transaction<'static, Postgres>);

impl LinkPurgeRepository for PgMailboxSync {
    type Transaction = PgLinkPurgeTransaction;
    async fn mark_link_deleting(&self, link_id: Uuid) -> anyhow::Result<()> {
        Ok(PgEmailLinks::new(self.db.clone())
            .mark_deleting(link_id)
            .await?)
    }
    async fn begin_batch(&self, link_id: Uuid) -> anyhow::Result<Self::Transaction> {
        statements::begin_purge_batch(&self.db, link_id)
            .await
            .map(PgLinkPurgeTransaction)
    }
}

impl LinkPurgeTransaction for PgLinkPurgeTransaction {
    async fn messages(
        &mut self,
        link_id: Uuid,
        thread_cursor: Uuid,
        limit: NonZeroU32,
    ) -> anyhow::Result<Vec<PurgeMessage>> {
        Ok(
            statements::select_purge_messages(&mut self.0, link_id, thread_cursor, limit)
                .await?
                .into_iter()
                .map(|row| PurgeMessage {
                    id: row.id,
                    thread_id: row.thread_id,
                })
                .collect(),
        )
    }
    async fn delete_message_labels(&mut self, ids: &[Uuid]) -> anyhow::Result<()> {
        statements::delete_message_labels(&mut self.0, ids)
            .await
            .map(|_| ())
    }
    async fn delete_message_recipients(&mut self, ids: &[Uuid]) -> anyhow::Result<()> {
        statements::delete_message_recipients(&mut self.0, ids)
            .await
            .map(|_| ())
    }
    async fn detach_message_files(&mut self, ids: &[Uuid]) -> anyhow::Result<()> {
        statements::detach_message_files(&mut self.0, ids)
            .await
            .map(|_| ())
    }
    async fn delete_message_attachments(&mut self, ids: &[Uuid]) -> anyhow::Result<()> {
        statements::delete_message_attachments(&mut self.0, ids)
            .await
            .map(|_| ())
    }
    async fn delete_scheduled_messages(&mut self, ids: &[Uuid]) -> anyhow::Result<()> {
        statements::delete_scheduled_messages(&mut self.0, ids)
            .await
            .map(|_| ())
    }
    async fn delete_message_rows(&mut self, ids: &[Uuid]) -> anyhow::Result<u64> {
        statements::delete_message_rows(&mut self.0, ids).await
    }
    async fn delete_thread_history(&mut self, link_id: Uuid, ids: &[Uuid]) -> anyhow::Result<()> {
        statements::delete_thread_history(&mut self.0, link_id, ids)
            .await
            .map(|_| ())
    }
    async fn delete_thread_rows(&mut self, link_id: Uuid, ids: &[Uuid]) -> anyhow::Result<u64> {
        statements::delete_thread_rows(&mut self.0, link_id, ids).await
    }
    async fn threads(&mut self, link_id: Uuid, limit: NonZeroU32) -> anyhow::Result<Vec<Uuid>> {
        statements::select_purge_threads(&mut self.0, link_id, limit).await
    }
    async fn contacts(
        &mut self,
        link_id: Uuid,
        email_cursor: &str,
        limit: NonZeroU32,
    ) -> anyhow::Result<Vec<PurgeContact>> {
        Ok(
            statements::select_purge_contacts(&mut self.0, link_id, email_cursor, limit)
                .await?
                .into_iter()
                .map(|row| PurgeContact {
                    id: row.id,
                    email_address: row.email_address,
                })
                .collect(),
        )
    }
    async fn delete_contact_rows(&mut self, ids: &[Uuid]) -> anyhow::Result<u64> {
        statements::delete_contact_rows(&mut self.0, ids).await
    }
    async fn delete_marked_link(&mut self, link_id: Uuid) -> anyhow::Result<u64> {
        let deleted = email_links_outbound::delete_marked_link(&mut self.0, link_id).await?;
        // The removal finished, so nothing sends its delete again. After the
        // link's own row: a sweep that queued one waits on that row's lock.
        if deleted > 0 {
            sqlx::query!(
                "DELETE FROM email_mailbox_lifecycle_outbox WHERE link_id = $1 AND payload->>'kind' = 'delete_mailbox'",
                link_id
            )
            .execute(&mut *self.0)
            .await?;
        }
        Ok(deleted)
    }
    async fn commit(self) -> anyhow::Result<()> {
        self.0.commit().await?;
        Ok(())
    }
}
