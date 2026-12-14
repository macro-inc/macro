//! Writes that store a whole provider thread: its row, its messages and the
//! thread state derived from them, in one transaction.

#[cfg(test)]
mod test;

use crate::messages;
use crate::messages::replying_to_id::update_thread_messages_replying_to;
use email_threads_outbound::insert::{blank_thread, insert_thread};
use email_types::parse::service_to_db::addresses_from_message;

use email_types::email::db::address::UpsertedRecipients;
use email_types::email::service::{message, thread};
use sqlx::PgPool;
use sqlx::types::Uuid;
use std::collections::HashMap;

/// inserts a thread and all of its messages into the database
/// returns the db thread id
#[tracing::instrument(
    skip(pool, service_thread),
    fields(
        thread_provider_id = %service_thread.provider_id.clone().unwrap_or_default(),
        link_id = %link_id
    ),
    err
)]
pub async fn insert_thread_and_messages(
    pool: &PgPool,
    service_thread: thread::Thread,
    link_id: Uuid,
) -> anyhow::Result<Uuid> {
    let mut recipient_map: HashMap<String, UpsertedRecipients> = HashMap::new();

    // we have to insert addresses before inserting the messages. these values are shared
    // across messages, so inserting them in the txn can cause deadlocks.
    for message in service_thread.messages.iter() {
        let addresses = addresses_from_message(message);

        let recipients =
            email_contacts_outbound::upsert_message::parse_and_upsert_message_contacts(
                pool, link_id, addresses,
            )
            .await?;

        // can't be null bc we are getting the message from gmail api directly
        recipient_map.insert(message.provider_id.clone().unwrap(), recipients);
    }

    let mut tx = pool.begin().await?;

    let result = async {
        // Insert thread
        let thread_id = insert_thread(&mut tx, &service_thread, link_id).await?;

        // Insert all messages
        for mut message in service_thread.messages.clone() {
            // can't be null bc we are getting the message from gmail api directly
            let provider_id = &message.provider_id.clone().unwrap();
            messages::insert::insert_message_with_tx(
                &mut tx,
                thread_id,
                &mut message,
                link_id,
                recipient_map.remove(provider_id).unwrap(),
                false,
                None,
            )
            .await?;
        }

        // Now that messages have been inserted, we can set replying_to_ids of messages for threads
        // with more than one message. If a thread only has one message, we know it will have no
        // messages replying to other messages and thus no replying_to_ids.
        if service_thread.messages.len() > 1 {
            update_thread_messages_replying_to(&mut tx, thread_id, link_id).await?;
        }

        // Messages were inserted with per-message metadata updates disabled, and
        // insert_thread precomputes the thread columns from Gmail's labels only
        // for a new thread. Recompute them, and is_signal, from the stored
        // labels, which keep pending Macro writes and newly synced messages.
        email_threads_outbound::update::update_thread_metadata(&mut tx, thread_id, link_id).await?;

        Ok(thread_id)
    }
    .await;

    if let Err(err) = result {
        if let Err(rollback_err) = tx.rollback().await {
            anyhow::bail!(
                "Transaction failed: {} AND rollback also failed: {}",
                err,
                rollback_err
            );
        }
        return Err(err);
    }

    tx.commit().await?;

    Ok(result.unwrap())
}

/// Inserts a backfilled thread and all of its messages in one transaction,
/// returning the thread id and the messages it skipped, or `None` when the
/// mailbox already has the thread, including when a concurrent insert won;
/// nothing is written then.
///
/// A message `is_unstorable` rejects is left out under its own savepoint while
/// the rest commit. Any other failure leaves no thread behind, so a retried
/// backfill writes the whole thread again. Thread metadata and `replying_to`
/// links are left to the backfill's metadata step, as with
/// [`email_threads_outbound::insert::insert_blank_thread`].
#[tracing::instrument(skip(pool, messages, is_unstorable), fields(message_count = messages.len()), err)]
pub async fn insert_backfilled_thread(
    pool: &PgPool,
    thread_provider_id: &str,
    link_id: Uuid,
    messages: &mut [message::Message],
    is_unstorable: impl Fn(&anyhow::Error) -> bool,
) -> anyhow::Result<Option<(Uuid, Vec<messages::insert::SkippedMessage>)>> {
    let writer = messages::insert::BackfillMessageWriter {
        pool,
        link_id,
        is_unstorable,
    };
    let mut skipped = Vec::new();
    let recipients = writer.upsert_contacts(messages, &mut skipped).await?;
    let thread = blank_thread(thread_provider_id, link_id);

    let mut tx = pool.begin().await?;
    let id = insert_thread(&mut tx, &thread, link_id).await?;
    if id != thread.db_id {
        tx.rollback().await?;
        return Ok(None);
    }
    writer
        .insert_messages(&mut tx, id, messages, recipients, &mut skipped)
        .await?;
    tx.commit().await?;
    Ok(Some((id, skipped)))
}
