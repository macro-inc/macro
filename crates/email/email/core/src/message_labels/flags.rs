//! Read and starred flag updates on messages, the flags Gmail's `UNREAD` and
//! `STARRED` labels drive.

use uuid::Uuid;

#[cfg(test)]
mod test;

/// Statement-sized message flag updates.
pub trait MessageFlagQueries: Send {
    /// Update one message's read flag, returning its id when found.
    fn read(
        &mut self,
        message: Uuid,
        link: Uuid,
        read: bool,
    ) -> impl Future<Output = anyhow::Result<Option<Uuid>>> + Send;
    /// Update read flags and return their affected count.
    fn read_batch(
        &mut self,
        messages: Vec<Uuid>,
        link: Uuid,
        read: bool,
    ) -> impl Future<Output = anyhow::Result<usize>> + Send;
    /// Update starred flags and return their affected count.
    fn starred_batch(
        &mut self,
        messages: Vec<Uuid>,
        link: Uuid,
        starred: bool,
    ) -> impl Future<Output = anyhow::Result<usize>> + Send;
}

/// Update one message's read state and diagnose a missing or foreign message.
#[tracing::instrument(target = "email_db_client::messages::update", skip(tx), err)]
pub async fn update_message_read_status<Q: MessageFlagQueries>(
    tx: &mut Q,
    message_id: Uuid,
    link_id: Uuid,
    is_read: bool,
) -> anyhow::Result<Option<Uuid>> {
    let result = tx.read(message_id, link_id, is_read).await?;
    if result.is_none() {
        tracing::warn!(target: "email_db_client::messages::update", message_id = %message_id, link_id = %link_id,
            "No message was updated - message may not exist or doesn't belong to the inbox");
    }
    Ok(result)
}

/// Update a read batch and interpret the number of matching messages.
#[tracing::instrument(target = "email_db_client::messages::update", skip(executor), err)]
pub async fn update_message_read_status_batch<Q: MessageFlagQueries>(
    executor: &mut Q,
    message_ids: Vec<Uuid>,
    link_id: Uuid,
    is_read: bool,
) -> anyhow::Result<usize> {
    if message_ids.is_empty() {
        return Ok(0);
    }
    let requested_count = message_ids.len();
    let updated_count = executor.read_batch(message_ids, link_id, is_read).await?;
    if updated_count == 0 {
        anyhow::bail!(
            "no messages updated for link {link_id}: none of the {} requested ids belong to it",
            requested_count
        );
    }
    if updated_count < requested_count {
        tracing::warn!(target: "email_db_client::messages::update", requested_count = requested_count, updated_count = updated_count, link_id = %link_id,
            "Some messages were not updated - they may not exist or don't belong to the inbox");
    }
    Ok(updated_count)
}

/// Update a starred batch; unlike read batches a zero count only warns.
#[tracing::instrument(target = "email_db_client::messages::update", skip(executor), err)]
pub async fn update_message_starred_status_batch<Q: MessageFlagQueries>(
    executor: &mut Q,
    message_ids: Vec<Uuid>,
    link_id: Uuid,
    is_starred: bool,
) -> anyhow::Result<usize> {
    if message_ids.is_empty() {
        return Ok(0);
    }
    let requested_count = message_ids.len();
    let updated_count = executor
        .starred_batch(message_ids, link_id, is_starred)
        .await?;
    if updated_count < requested_count {
        tracing::warn!(target: "email_db_client::messages::update", requested_count = requested_count, updated_count = updated_count, link_id = %link_id,
            "Some messages were not updated - they may not exist or don't belong to the inbox");
    }
    Ok(updated_count)
}
