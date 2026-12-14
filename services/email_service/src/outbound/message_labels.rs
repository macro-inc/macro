//! Persistence for message-label batches, preserving their transaction boundaries.
use anyhow::Context;
use email_core::models::UserProvider;
use email_core::ports::EmailRepo;
use email_labels_core::reads::LabelReads;
use email_labels_core::state as label_state;
use email_labels_core::statements::LabelStatements;
use email_labels_outbound::PgLabelState;
use email_links_core::ports::LinkReads;
use email_types::service;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;
use {
    email_core::message_labels::GainingThread, email_core::message_labels::MessageLabelDefinition,
    email_core::message_labels::MessageLabelInbox,
    email_core::message_labels::MessageLabelRepository,
    email_core::message_labels::MessageLabelTarget, email_core::message_labels::StageFailure,
    email_core::message_labels::StagedLabelWrite, email_core::message_labels::StagedMessageLabels,
};
use {
    email_core::models::mailbox_action::MailboxAction,
    email_core::models::mailbox_action::MailboxActionMessage,
    email_core::models::mailbox_action::MailboxActionTarget,
};

pub mod gmail_ops;

#[cfg(test)]
mod test;

/// Message-label persistence on the pool, with the inbox's mailbox commands
/// written through the email repository composed at startup.
pub struct PgMessageLabels<M>(pub sqlx::PgPool, pub M);

#[derive(Debug, thiserror::Error)]
pub enum MessageLabelPersistenceError {
    #[error(transparent)]
    Database(#[from] anyhow::Error),
    /// The inbox stayed locked past the lock timeout; the change can be retried.
    #[error(transparent)]
    Contended(email_core::models::EmailErr),
}

impl<M> MessageLabelRepository for PgMessageLabels<M>
where
    M: EmailRepo<Err = sqlx::Error>,
{
    type Err = MessageLabelPersistenceError;

    fn is_contended(&self, error: &Self::Err) -> bool {
        matches!(error, MessageLabelPersistenceError::Contended(_))
    }

    async fn inbox_for_message(
        &self,
        caller_macro_id: &str,
        message_id: Uuid,
    ) -> Result<Option<MessageLabelInbox>, Self::Err> {
        let link = email_links_outbound::PgEmailLinks::new(self.0.clone())
            .owned_link_for_message(caller_macro_id, message_id)
            .await
            .inspect_err(|e| {
                tracing::error!(error=?e, "unable to resolve inbox for messages");
            })
            .map_err(anyhow::Error::from)?;
        Ok(link.map(|link| MessageLabelInbox {
            id: link.id,
            macro_id: link.macro_id,
            provider: match link.provider {
                service::link::UserProvider::Gmail => UserProvider::Gmail,
                service::link::UserProvider::Outlook => UserProvider::Outlook,
                service::link::UserProvider::Imap => UserProvider::Imap,
            },
        }))
    }

    async fn label(
        &self,
        label_id: Uuid,
        link_id: Uuid,
    ) -> Result<Option<MessageLabelDefinition>, Self::Err> {
        let label = email_labels_outbound::PgLabelCatalog(&self.0)
            .label_by_id(label_id, link_id)
            .await
            .inspect_err(|e| {
                tracing::error!(error=?e, "unable to fetch label from db");
            })?;
        Ok(label.map(|label| MessageLabelDefinition {
            id: label.id,
            provider_label_id: label.provider_label_id,
            name: label.name,
        }))
    }

    async fn messages(
        &self,
        message_ids: &[Uuid],
        caller_fusionauth_user_id: &str,
    ) -> Result<Vec<MessageLabelTarget>, Self::Err> {
        let message_ids = message_ids.to_vec();
        let messages = email_db_client::messages::get_simple_messages::get_simple_messages_batch(
            &self.0,
            &message_ids,
            caller_fusionauth_user_id,
        )
        .await
        .inspect_err(|e| {
            tracing::error!(error=?e, "unable to fetch messages from db");
        })?;
        Ok(messages
            .into_iter()
            .map(|message| MessageLabelTarget {
                db_id: message.db_id,
                thread_db_id: message.thread_db_id,
                provider_id: message.provider_id,
            })
            .collect())
    }

    async fn stage(&self, write: StagedLabelWrite) -> Result<StagedMessageLabels, StageFailure> {
        let StagedLabelWrite {
            link_id,
            thread_ids,
            messages,
            provider_label_id,
            add: is_adding,
            write_id: pending_write_id,
        } = write;
        let message_db_ids: Vec<Uuid> = messages.iter().map(|m| m.db_id).collect();
        let mut tx = self.0.begin().await.map_err(|e| {
            tracing::error!(error=?e, "unable to begin transaction");
            StageFailure::Begin
        })?;

        // The changed messages Gmail knows about; drafts have no provider_id.
        let transaction_result: anyhow::Result<StagedMessageLabels> = async {
            if message_db_ids.is_empty() {
                return Ok(StagedMessageLabels::default());
            }
            PgLabelState(&mut tx)
                .lock_thread_label_writes(&thread_ids)
                .await
                .context("Failed to lock the messages' threads")?;
            let changed_ids = PgLabelState(&mut tx)
                .messages_changing_label(link_id, &message_db_ids, &provider_label_id, is_adding)
                .await
                .context("Failed to read which messages change")?;
            let provider_messages: Vec<(Uuid, String)> = messages
                .iter()
                .filter(|msg| changed_ids.contains(&msg.db_id))
                .filter_map(|msg| {
                    msg.provider_id
                        .as_ref()
                        .filter(|pid| !pid.is_empty())
                        .map(|pid| (msg.db_id, pid.clone()))
                })
                .collect();
            let provider_message_ids: Vec<Uuid> =
                provider_messages.iter().map(|(id, _)| *id).collect();
            label_state::mark_pending_label_writes(
                &mut PgLabelState(&mut tx),
                link_id,
                &provider_message_ids,
                &provider_label_id,
                is_adding,
                pending_write_id,
            )
            .await
            .context("Failed to mark pending label writes")?;

            let mut absent = Vec::new();
            if is_adding {
                for thread_id in &thread_ids {
                    let missing = PgLabelState(&mut tx)
                        .absent_from_thread(
                            link_id,
                            *thread_id,
                            std::slice::from_ref(&provider_label_id),
                        )
                        .await
                        .context("Failed to read the threads' labels")?;
                    absent.extend(missing.into_iter().map(|label| (*thread_id, label)));
                }
                label_state::insert_message_labels_batch(
                    &mut PgLabelState(&mut tx),
                    &message_db_ids,
                    &provider_label_id,
                    link_id,
                )
                .await
                .context("Failed to add label to messages in database")?;
            } else {
                label_state::delete_message_labels_batch(
                    &mut PgLabelState(&mut tx),
                    &message_db_ids,
                    &provider_label_id,
                    link_id,
                )
                .await
                .context("Failed to remove label from messages in database")?;
            }

            if provider_label_id.as_str() == service::label::system_labels::UNREAD {
                email_core::message_labels::flags::update_message_read_status_batch(
                    &mut email_outbound::message_flags_pg::PgMessageFlags(&mut tx),
                    message_db_ids.clone(),
                    link_id,
                    !is_adding,
                )
                .await
                .context("Failed to update message read status")?;
            } else if provider_label_id.as_str() == service::label::system_labels::STARRED {
                email_core::message_labels::flags::update_message_starred_status_batch(
                    &mut email_outbound::message_flags_pg::PgMessageFlags(&mut tx),
                    message_db_ids.clone(),
                    link_id,
                    is_adding,
                )
                .await
                .context("Failed to update message starred status")?;
            }

            for thread_id in &thread_ids {
                email_db_client::threads::update::update_thread_metadata(
                    &mut tx, *thread_id, link_id,
                )
                .await
                .context("Failed to update thread state")?;
            }

            let absent_labels: Vec<Uuid> = absent.iter().map(|(_, label)| *label).collect();
            let gaining = PgLabelState(&mut tx)
                .carried_by_messages(&message_db_ids, &absent_labels)
                .await
                .context("Failed to read which threads gained the label")?
                .into_iter()
                .filter(|label| absent.contains(&(label.thread_id, label.label_id)))
                .map(|label| GainingThread {
                    thread_id: label.thread_id,
                    message_id: label.message_id,
                    label_id: label.label_id,
                })
                .collect();

            Ok(StagedMessageLabels {
                provider_messages,
                gaining,
            })
        }
        .await;

        match transaction_result {
            Ok(staged) => {
                tx.commit().await.map_err(|e| {
                    tracing::error!(error=?e, "unable to commit transaction");
                    StageFailure::Commit
                })?;
                Ok(staged)
            }
            Err(e) => {
                tracing::error!(error=?e, "Transaction failed, rolling back");
                if let Err(rollback_err) = tx.rollback().await {
                    tracing::error!(error=?rollback_err, "Failed to rollback transaction");
                }
                Err(StageFailure::Change)
            }
        }
    }

    async fn revert_unsent(
        &self,
        link_id: Uuid,
        thread_ids: &[Uuid],
        message_ids: &[Uuid],
        write_id: Uuid,
    ) -> Result<Vec<Uuid>, Self::Err> {
        self.revert_unsent_write(link_id, thread_ids, message_ids, write_id)
            .await
            .inspect_err(|e| {
                tracing::error!(error=?e, "Failed to revert label write after enqueue failure");
            })
            .map_err(Into::into)
    }

    async fn mailbox_action_messages(
        &self,
        link_id: Uuid,
        thread_id: Uuid,
    ) -> Result<Vec<MailboxActionMessage>, Self::Err> {
        self.1
            .mailbox_action_messages(link_id, thread_id)
            .await
            .map_err(|e| anyhow::Error::from(e).into())
    }

    async fn enqueue_mailbox_action(
        &self,
        link_id: Uuid,
        actor: MacroUserIdStr<'static>,
        action: &MailboxAction,
        targets: &[MailboxActionTarget],
    ) -> Result<Uuid, Self::Err> {
        self.1
            .enqueue_mailbox_action(link_id, actor, action, targets)
            .await
            .map_err(|error| match error {
                email_core::models::EmailErr::Contended => {
                    MessageLabelPersistenceError::Contended(error)
                }
                error => anyhow::Error::from(error).into(),
            })
    }
}

impl<M> PgMessageLabels<M> {
    /// Restore an unqueued write while holding the same thread label-write locks.
    async fn revert_unsent_write(
        &self,
        link_id: Uuid,
        thread_ids: &[Uuid],
        message_ids: &[Uuid],
        write_id: Uuid,
    ) -> anyhow::Result<Vec<Uuid>> {
        let mut tx = self.0.begin().await?;
        PgLabelState(&mut tx)
            .lock_thread_label_writes(thread_ids)
            .await?;
        let restored = label_state::abandon_pending_label_writes(
            &mut PgLabelState(&mut tx),
            link_id,
            message_ids,
            write_id,
        )
        .await?;
        for thread_id in thread_ids {
            email_db_client::threads::update::update_thread_metadata(&mut tx, *thread_id, link_id)
                .await?;
        }
        tx.commit().await?;
        Ok(restored)
    }
}
