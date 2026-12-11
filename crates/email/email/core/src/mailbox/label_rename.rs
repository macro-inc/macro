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
use tracing::Instrument;
use uuid::Uuid;

/// Each durable worker turn reads and queues at most this many messages.
const REINDEX_PAGE: u16 = 1_000;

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
        after: Uuid,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<LabelledMessage>, MailboxError>> + Send;
    /// Persist refresh/reindex work and reserve its first lease for the request.
    fn begin_refresh(
        &self,
        actor: &MacroUserIdStr<'_>,
        inbox: &LabelRenameInbox,
        label: &Label,
    ) -> impl Future<Output = Result<LabelRefreshLease, MailboxError>> + Send;
    /// Claim one due label; leased work becomes due again after a crash.
    fn claim_refresh(
        &self,
    ) -> impl Future<Output = Result<Option<LabelRefreshLease>, MailboxError>> + Send;
    /// Publish the existing label and retain its reindex work in one transaction.
    fn publish_refresh(
        &self,
        lease: &LabelRefreshLease,
        name: &str,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    /// Retain the same cursor after a failed provider read or queue request.
    fn defer_refresh(
        &self,
        lease: &LabelRefreshLease,
    ) -> impl Future<Output = Result<(), MailboxError>> + Send;
    /// Advance only after durable queue acceptance; None completes this revision.
    fn advance_refresh(
        &self,
        lease: &LabelRefreshLease,
        after: Option<Uuid>,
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

/// A lease on one label's durable catalog refresh and subsequent reindex pages.
#[derive(Clone)]
pub struct LabelRefreshLease {
    pub label_id: Uuid,
    pub provider_id: String,
    pub mailbox: SettingsMailbox,
    pub owner: MacroUserIdStr<'static>,
    /// Originating request context retained through recovery and reindex pages.
    pub traceparent: Option<String>,
    pub revision: i64,
    pub lease_id: Uuid,
    pub refresh_catalog: bool,
    pub after: Uuid,
}

/// Mailbox authorization, provider rename, and durable catalog publication.
pub struct LabelRenameService<A, R, G, Q> {
    pub access: A,
    pub repository: R,
    pub gateway: G,
    pub queue: Q,
}

impl<A, R, G, Q> LabelRenameService<A, R, G, Q>
where
    A: LabelRenameAccess,
    R: LabelRenameRecords,
    G: LabelRenameGateway,
    Q: ThreadReindexQueue,
{
    /// Returns whether the accepted name is already visible in the local catalog.
    #[tracing::instrument(skip_all, fields(%link_id, %label_id))]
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
        // Do not report pending until work is durable. If persistence fails, a
        // repeated name-only PATCH is safe and the caller receives an error.
        let lease = self.repository.begin_refresh(actor, &inbox, &label).await?;
        match self.refresh_catalog(&lease).await {
            Ok(published) => Ok(published.as_deref() == Some(name)),
            Err(error) => {
                tracing::warn!(
                    error_kind = super::telemetry::defer_reason(&error),
                    "accepted label rename awaits durable catalog refresh"
                );
                self.repository.defer_refresh(&lease).await?;
                Ok(false)
            }
        }
    }

    /// One bounded worker turn; no incoming Gmail history is required.
    pub async fn execute_once(&self) -> Result<bool, MailboxError> {
        let Some(lease) = self.repository.claim_refresh().await? else {
            return Ok(false);
        };
        let span = tracing::info_span!("email.label.refresh", label_id=%lease.label_id, link_id=%lease.mailbox.key.link_id, revision=lease.revision, refresh_catalog=lease.refresh_catalog);
        crate::trace_context::adopt(&span, lease.traceparent.as_deref());
        async {
            if let Err(error) = self.process_refresh(&lease).await {
                tracing::warn!(
                    defer_reason = super::telemetry::defer_reason(&error),
                    "label refresh deferred"
                );
                self.repository.defer_refresh(&lease).await?;
                return Err(error);
            }
            Ok(true)
        }
        .instrument(span)
        .await
    }

    #[tracing::instrument(skip_all, fields(label_id=%lease.label_id, link_id=%lease.mailbox.key.link_id, refresh_catalog=lease.refresh_catalog))]
    async fn process_refresh(&self, lease: &LabelRefreshLease) -> Result<(), MailboxError> {
        let inbox = match self
            .access
            .inbox(&lease.owner, lease.mailbox.key.link_id)
            .await
        {
            Ok(inbox) => inbox,
            Err(
                MailboxError::Stale
                | MailboxError::Provider(EmailApiError::NotFound | EmailApiError::Forbidden),
            ) => return self.repository.advance_refresh(lease, None).await,
            Err(error) => return Err(error),
        };
        if inbox.mailbox.key != lease.mailbox.key || inbox.owner != lease.owner {
            return self.repository.advance_refresh(lease, None).await;
        }
        if lease.refresh_catalog {
            self.refresh_catalog(lease).await?;
            return Ok(());
        }
        let page = self
            .repository
            .messages(
                lease.mailbox.key.link_id,
                &lease.provider_id,
                lease.after,
                REINDEX_PAGE,
            )
            .await?;
        let after = (page.len() == usize::from(REINDEX_PAGE))
            .then(|| page.last().map(|message| message.message_id))
            .flatten();
        let threads: BTreeSet<_> = page.into_iter().map(|message| message.thread_id).collect();
        if !threads.is_empty() {
            self.queue
                .enqueue_thread_reindex(&lease.owner, threads.into_iter().collect())
                .await
                .map_err(|_| MailboxError::Persistence)?;
        }
        self.repository.advance_refresh(lease, after).await
    }

    #[tracing::instrument(skip_all, fields(label_id=%lease.label_id, link_id=%lease.mailbox.key.link_id))]
    async fn refresh_catalog(
        &self,
        lease: &LabelRefreshLease,
    ) -> Result<Option<String>, MailboxError> {
        let labels = self.gateway.catalog(lease.mailbox.key.link_id).await?;
        let Some(name) = labels
            .into_iter()
            .find(|label| label.provider_label_id == lease.provider_id)
            .and_then(|label| label.name)
        else {
            self.repository.advance_refresh(lease, None).await?;
            return Ok(None);
        };
        let current = self
            .access
            .inbox(&lease.owner, lease.mailbox.key.link_id)
            .await?;
        if current.mailbox.key != lease.mailbox.key || current.owner != lease.owner {
            self.repository.advance_refresh(lease, None).await?;
            return Ok(None);
        }
        // Publication and the reindex phase commit together. A worker failure
        // cannot lose the remaining pages even though the name is already visible.
        self.repository.publish_refresh(lease, &name).await?;
        Ok(Some(name))
    }
}
