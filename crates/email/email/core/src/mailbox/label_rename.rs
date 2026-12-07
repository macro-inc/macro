//! Rename labels through their provider, then reuse catalog reconciliation.

use super::inbox_sync::{LabelCatalogRepository, ThreadReindexQueue, sync_labels};
use super::{MailboxError, settings::SettingsMailbox};
use email_api_client_core::models::EmailApiError;
use email_types::service::{
    label::{Label, LabelType},
    link::UserProvider,
};
use macro_user_id::user_id::MacroUserIdStr;
use std::future::Future;
use uuid::Uuid;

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
    R: LabelCatalogRepository,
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
        let stored = self
            .repository
            .stored_catalog(link_id)
            .await
            .map_err(|_| MailboxError::Persistence)?;
        let label = stored
            .iter()
            .find(|label| label.id == Some(label_id) && label.type_ == Some(LabelType::User))
            .ok_or(EmailApiError::NotFound)?;
        self.gateway
            .rename(link_id, &label.provider_label_id, name)
            .await?;

        // PATCH replies can arrive out of order or after deletion. Reconcile a
        // fresh provider read instead, retaining the existing reindex-before-save
        // protocol. A failed refresh leaves acceptance intact for normal sync.
        let published = self.publish(actor, &inbox, link_id).await;
        if let Err(error) = published {
            tracing::warn!(error = ?error, "label rename accepted; catalog refresh deferred");
            return Ok(false);
        }
        match self.repository.stored_catalog(link_id).await {
            Ok(stored) => Ok(stored
                .iter()
                .any(|label| label.id == Some(label_id) && label.name.as_deref() == Some(name))),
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
        link_id: Uuid,
    ) -> Result<(), MailboxError> {
        let labels = self.gateway.catalog(link_id).await?;
        let current = self.access.inbox(actor, link_id).await?;
        if current.mailbox.key != inbox.mailbox.key || current.owner != inbox.owner {
            return Err(MailboxError::Stale);
        }
        sync_labels(
            &self.repository,
            &self.queue,
            link_id,
            &inbox.owner,
            &labels,
        )
        .await
        .map_err(|_| MailboxError::Persistence)
    }
}
