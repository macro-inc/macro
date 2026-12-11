//! One provider-neutral inbox catalog for connection and feature state.

use super::*;
use crate::models::link::{calendar_permission_required, is_own_inbox};
use crate::models::{EmailBackfillStatus, EmailSyncStatus};
use email_types::service::{
    link::{Link, UserProvider},
    settings::Settings,
};
use macro_user_id::user_id::MacroUserIdStr;

pub struct InboxCatalogFacts {
    pub mailbox_issue: Option<email_types::service::link::MailboxIssue>,
    pub unreadable_messages: u32,
    pub link: Link,
    pub settings: Settings,
    pub latest_backfill_status: Option<EmailBackfillStatus>,
    pub photo_url: Option<String>,
    pub granted_scopes: Vec<String>,
    pub calendar_disabled: bool,
    pub has_calendar_data: bool,
    pub mailbox_unavailable: bool,
    /// Disconnected, with its background deletion still running.
    pub removing: bool,
    /// Owned by a promoted shared mailbox, which everyone reaches through a
    /// delegation edge.
    pub promoted_shared: bool,
    /// Someone besides the reader holds a delegation edge to the inbox.
    pub delegated_to_others: bool,
}
pub struct InboxCatalogEntry {
    pub facts: InboxCatalogFacts,
    pub access: InboxAccess,
    pub sync_status: EmailSyncStatus,
    pub needs_calendar_permission: bool,
    /// Whether the reader removing the inbox would disconnect it for everyone,
    /// as [`super::lifecycle`] decides when the removal runs.
    pub removal_disconnects: bool,
}
pub trait InboxCatalogRepository: Send + Sync + 'static {
    fn accessible_details(
        &self,
        actor: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<InboxCatalogFacts>, MailboxError>> + Send;
}

/// Raw address lookup for provider notifications, without caller-access filtering.
pub trait InboxAddressLookup: Send + Sync + 'static {
    type Err: std::error::Error + Send + Sync + 'static;
    fn by_provider_email(
        &self,
        email_address: &str,
        provider: UserProvider,
    ) -> impl Future<Output = Result<Option<Uuid>, Self::Err>> + Send;
}

/// Inboxes attached to a credential owner, in the repository's existing order.
pub trait InboxCredentialOwnerLookup: Send + Sync + 'static {
    type Err: std::error::Error + Send + Sync + 'static;
    fn by_credential_owner(
        &self,
        owner: &str,
    ) -> impl Future<Output = Result<Vec<Uuid>, Self::Err>> + Send;
}
pub struct InboxCatalogService<R>(pub R);
impl<R: InboxCatalogRepository> InboxCatalogService<R> {
    pub async fn list(
        &self,
        actor: &MacroUserIdStr<'_>,
    ) -> Result<Vec<InboxCatalogEntry>, MailboxError> {
        Ok(self
            .0
            .accessible_details(actor)
            .await?
            .into_iter()
            .map(|facts| {
                let mut sync_status = EmailSyncStatus::derive(
                    facts.removing,
                    facts.link.is_sync_active,
                    facts.link.needs_reauth,
                    facts.mailbox_unavailable,
                    facts.latest_backfill_status,
                );
                if !facts.removing
                    && facts.mailbox_issue.is_some()
                    && facts.link.is_sync_active
                    && !facts.link.needs_reauth
                {
                    sync_status = EmailSyncStatus::Error;
                }
                let access = if is_own_inbox(&facts.link.macro_id, actor.as_ref()) {
                    InboxAccess::Own
                } else {
                    InboxAccess::Delegated
                };
                InboxCatalogEntry {
                    removal_disconnects: super::lifecycle::removal_disconnects(
                        access == InboxAccess::Own,
                        facts.promoted_shared,
                        facts.delegated_to_others,
                    ),
                    needs_calendar_permission: calendar_permission_required(
                        facts.link.provider,
                        &facts.granted_scopes,
                        facts.calendar_disabled,
                    ),
                    access,
                    sync_status,
                    facts,
                }
            })
            .collect())
    }
}

/// Basic inbox facts, shared by catalog consumers without loading feature details.
pub trait InboxAccessRepository: Send + Sync + 'static {
    /// Original persistence failure, preserved for the caller's existing error handling.
    type Err: std::error::Error + Send + Sync + 'static;
    /// Read an inbox without filtering by the caller.
    fn inbox(&self, link: Uuid) -> impl Future<Output = Result<Option<Link>, Self::Err>> + Send;
    /// Whether a delegation edge connects this caller to this inbox's owner.
    fn delegated(
        &self,
        caller: &str,
        owner: &str,
        link: Uuid,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;
    /// Read the caller's owned and delegated inboxes in their existing order.
    fn accessible_inboxes(
        &self,
        caller: &str,
    ) -> impl Future<Output = Result<Vec<Link>, Self::Err>> + Send;
}

/// How an authenticated caller reaches an inbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxAccess {
    /// The caller owns the inbox.
    Own,
    /// The caller has an explicit delegation edge.
    Delegated,
}

/// An inbox could not be resolved or accessed.
#[derive(Debug, thiserror::Error)]
pub enum InboxAccessError<E> {
    /// No inbox has this identifier.
    #[error("inbox not found")]
    NotFound,
    /// The caller has neither ownership nor a delegation edge.
    #[error("not authorized for this inbox")]
    Forbidden,
    /// A fact lookup failed.
    #[error(transparent)]
    Query(E),
}

impl<R: InboxAccessRepository> InboxCatalogService<R> {
    /// Resolve ownership first, querying delegation only for another owner's inbox.
    pub async fn authorize(
        &self,
        caller: &str,
        link: Uuid,
    ) -> Result<(Link, InboxAccess), InboxAccessError<R::Err>> {
        let link = self
            .0
            .inbox(link)
            .await
            .map_err(InboxAccessError::Query)?
            .ok_or(InboxAccessError::NotFound)?;
        if is_own_inbox(&link.macro_id, caller) {
            return Ok((link, InboxAccess::Own));
        }
        if self
            .0
            .delegated(caller, link.macro_id.as_ref(), link.id)
            .await
            .map_err(InboxAccessError::Query)?
        {
            Ok((link, InboxAccess::Delegated))
        } else {
            Err(InboxAccessError::Forbidden)
        }
    }

    /// Collection reads include both owned and delegated inboxes.
    pub async fn accessible_inboxes(&self, caller: &str) -> Result<Vec<Link>, R::Err> {
        self.0.accessible_inboxes(caller).await
    }
}

#[cfg(test)]
mod test;
