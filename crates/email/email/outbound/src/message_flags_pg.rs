//! PostgreSQL statements for the read and starred flag rules.

use email_core::message_labels::flags::MessageFlagQueries;
use email_db_client::messages::update;
use sqlx::PgConnection;
use uuid::Uuid;

/// Flag statements on the caller's existing transaction.
pub struct PgMessageFlags<'a>(pub &'a mut PgConnection);

impl MessageFlagQueries for PgMessageFlags<'_> {
    async fn read(
        &mut self,
        message: Uuid,
        link: Uuid,
        read: bool,
    ) -> anyhow::Result<Option<Uuid>> {
        update::update_message_read_status(self.0, message, link, read).await
    }
    async fn read_batch(
        &mut self,
        messages: Vec<Uuid>,
        link: Uuid,
        read: bool,
    ) -> anyhow::Result<usize> {
        update::update_message_read_status_batch(&mut *self.0, messages, link, read).await
    }
    async fn starred_batch(
        &mut self,
        messages: Vec<Uuid>,
        link: Uuid,
        starred: bool,
    ) -> anyhow::Result<usize> {
        update::update_message_starred_status_batch(&mut *self.0, messages, link, starred).await
    }
}
