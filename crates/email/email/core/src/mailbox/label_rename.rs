//! Rename labels through their provider, then publish a bounded catalog update.

use super::inbox_sync::{LabelledMessage, ThreadReindexQueue};
use super::{MailboxError, settings::SettingsMailbox};
use email_api_client_core::models::EmailApiError;
use email_types::service::{
    label::{Label, LabelType},
    link::UserProvider,
};
use macro_user_id::user_id::MacroUserIdStr;
use std::{collections::BTreeSet, future::Future};
use uuid::Uuid;

/// Large labels finish through the existing background catalog refresh.
const IMMEDIATE_REINDEX_MESSAGES: u16 = 1_000;

/// The inbox and credential generation the actor may manage.
pub struct LabelRenameInbox {
    /// Authenticated inbox capability, rechecked after provider work.
    pub mailbox: SettingsMailbox,
    /// Catalog reindexing belongs to the inbox's owner, including for delegates.
    pub owner: MacroUserIdStr<'static>,
}

/// Access to a mailbox's label settings.
pub trait LabelRenameAccess: Send + Sync {
    /// Refuses disconnected inboxes and actors who no longer manage them.
    fn inbox(
        &self,
        actor: &MacroUserIdStr<'_>,
        link: Uuid,
    ) -> impl Future<Output = Result<LabelRenameInbox, MailboxError>> + Send;
}

/// Single-label persistence, with a bounded read of affected messages.
pub trait LabelRenameRecords: Send + Sync {
    /// Look up exactly one label in the selected inbox.
    fn label(
        &self,
        link: Uuid,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<Label>, MailboxError>> + Send;
    /// Read no more than `limit` messages for this label.
    fn messages(
        &self,
        link: Uuid,
        provider_id: &str,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<LabelledMessage>, MailboxError>> + Send;
    /// Update an existing user label under the mailbox's authorization lock.
    /// Refuse a missing label, a pending deletion or a changed credential generation.
    fn store_name(
        &self,
        actor: &MacroUserIdStr<'_>,
        mailbox: SettingsMailbox,
        id: Uuid,
        provider_id: &str,
        name: &str,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
}

/// Provider operations whose responses never directly overwrite stored labels.
pub trait LabelRenameGateway: Send + Sync {
    /// Rename only the display name, preserving assignments and other settings.
    fn rename(
        &self,
        link: Uuid,
        provider_id: &str,
        name: &str,
    ) -> impl Future<Output = Result<(), EmailApiError>> + Send;
    /// Read the current provider catalog after the mutation.
    fn catalog(&self, link: Uuid)
    -> impl Future<Output = Result<Vec<Label>, EmailApiError>> + Send;
}

/// Mailbox authorization and provider-neutral catalog publication for a rename.
pub struct LabelRenameService<A, R, G, Q> {
    /// Inbox management access.
    pub access: A,
    /// Existing catalog persistence; preserves local label identities.
    pub repository: R,
    /// Provider labels.
    pub gateway: G,
    /// Existing durable reindex queue.
    pub queue: Q,
}

impl<A, R, G, Q> LabelRenameService<A, R, G, Q>
where
    A: LabelRenameAccess,
    R: LabelRenameRecords,
    G: LabelRenameGateway,
    Q: ThreadReindexQueue,
{
    /// Returns whether the accepted provider name has also been published locally.
    #[tracing::instrument(skip_all, fields(%link_id, %label_id), err)]
    pub async fn rename(
        &self,
        actor: &MacroUserIdStr<'_>,
        link_id: Uuid,
        label_id: Uuid,
        name: &str,
    ) -> Result<bool, MailboxError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 255 || name.chars().any(char::is_control) {
            return Err(MailboxError::InvalidInput("invalid label name"));
        }
        let inbox = self.access.inbox(actor, link_id).await?;
        if inbox.mailbox.provider != UserProvider::Gmail {
            return Err(MailboxError::InvalidInput(
                "this provider does not support renaming labels",
            ));
        }
        let label = self
            .repository
            .label(link_id, label_id)
            .await?
            .filter(|label| label.type_ == Some(LabelType::User))
            .ok_or(EmailApiError::NotFound)?;
        self.gateway
            .rename(link_id, &label.provider_label_id, name)
            .await?;

        // PATCH replies can arrive out of order or after deletion. Reconcile a
        // fresh provider read instead, retaining the existing reindex-before-save
        // protocol. A failed refresh leaves acceptance intact for normal sync.
        let published = self.publish(actor, &inbox, label_id, &label).await;
        if let Err(error) = published {
            tracing::warn!(error = ?error, "label rename accepted; catalog refresh deferred");
            return Ok(false);
        }
        match self.repository.label(link_id, label_id).await {
            Ok(stored) => Ok(stored.is_some_and(|label| label.name.as_deref() == Some(name))),
            Err(_) => {
                tracing::warn!("label rename accepted; catalog confirmation deferred");
                Ok(false)
            }
        }
    }

    async fn publish(
        &self,
        actor: &MacroUserIdStr<'_>,
        inbox: &LabelRenameInbox,
        label_id: Uuid,
        original: &Label,
    ) -> Result<(), MailboxError> {
        let link_id = inbox.mailbox.key.link_id;
        let labels = self.gateway.catalog(link_id).await?;
        let Some(current_label) = labels
            .into_iter()
            .find(|label| label.provider_label_id == original.provider_label_id)
        else {
            return Ok(());
        };
        let current = self.access.inbox(actor, link_id).await?;
        if current.mailbox.key != inbox.mailbox.key || current.owner != inbox.owner {
            return Err(MailboxError::Stale);
        }
        // A delayed reply cannot introduce a missing label or reconcile unrelated
        // catalog deletions on this user-action path.
        let stored = self.repository.label(link_id, label_id).await?;
        let Some(stored) =
            stored.filter(|label| label.provider_label_id == original.provider_label_id)
        else {
            return Ok(());
        };
        if stored.name == current_label.name {
            return Ok(());
        }
        let messages = self
            .repository
            .messages(
                link_id,
                &original.provider_label_id,
                IMMEDIATE_REINDEX_MESSAGES + 1,
            )
            .await?;
        if messages.len() > usize::from(IMMEDIATE_REINDEX_MESSAGES) {
            tracing::info!("label rename accepted; large label awaits background catalog refresh");
            return Ok(());
        }
        let threads: BTreeSet<_> = messages
            .into_iter()
            .map(|message| message.thread_id)
            .collect();
        // Match background catalog sync: queue first so a queue failure leaves
        // the old name discoverable for the next refresh.
        if !threads.is_empty() {
            self.queue
                .enqueue_thread_reindex(&inbox.owner, threads.into_iter().collect())
                .await
                .map_err(|_| MailboxError::Persistence)?;
        }
        let name = current_label
            .name
            .as_deref()
            .ok_or(MailboxError::Persistence)?;
        self.repository
            .store_name(
                actor,
                inbox.mailbox,
                label_id,
                &original.provider_label_id,
                name,
            )
            .await
    }
}
