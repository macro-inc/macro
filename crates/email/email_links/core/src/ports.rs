//! The reads and writes of `email_links`, `email_links_history` and
//! `email_gmail_histories`.
//!
//! Reads that pick among or sweep across a user's links see only the
//! providers this binary decodes: a newer binary can store links of another
//! provider, and one such row must not hide or fail the user's other inboxes.
//! Lookups of one link by id stay unfiltered.
//!
//! Writes that must commit with the caller's own statements (connecting an
//! inbox, recording a Gmail history id inside a sync, removing a purged link)
//! take the caller's transaction and live as functions in the outbound crate.

use std::future::Future;

use email_types::service::link::{Link, UserProvider};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::models::{InboxDetails, ReadableInbox, SearchInbox};

/// Lookups of single links and of the links behind one sign-in.
pub trait LinkReads: Send + Sync {
    /// Why a read failed.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The link with this id, of any provider.
    fn link_by_id(
        &self,
        link_id: Uuid,
    ) -> impl Future<Output = Result<Option<Link>, Self::Err>> + Send;

    /// The link of this provider for this exact (stored, lowercased) address.
    fn link_by_email(
        &self,
        email_address: &str,
        provider: UserProvider,
    ) -> impl Future<Output = Result<Option<Link>, Self::Err>> + Send;

    /// The user's most recently connected link.
    fn link_by_macro_id(
        &self,
        macro_id: &str,
    ) -> impl Future<Output = Result<Option<Link>, Self::Err>> + Send;

    /// The user's link whose address matches, compared case-insensitively.
    /// Used by the CRM backfill and teardown path, where the address is
    /// derived from the macro_id itself (`macro|<email>`): it resolves the
    /// inbox that *is* the user rather than the most recently connected one
    /// [`LinkReads::link_by_macro_id`] returns.
    fn link_by_macro_id_and_email_address(
        &self,
        macro_id: &str,
        email_address: &str,
    ) -> impl Future<Output = Result<Option<Link>, Self::Err>> + Send;

    /// Every link of a FusionAuth user, newest first. One FusionAuth user can
    /// have several links, each with its own macro_id.
    fn links_by_fusionauth_user_id(
        &self,
        fusionauth_user_id: &str,
    ) -> impl Future<Output = Result<Vec<Link>, Self::Err>> + Send;

    /// The inbox that owns a message, but only when that inbox belongs to the
    /// given user or is delegated to them. `None` when the message doesn't
    /// exist or its inbox is neither; callers answer not found.
    fn owned_link_for_message(
        &self,
        macro_id: &str,
        message_id: Uuid,
    ) -> impl Future<Output = Result<Option<Link>, Self::Err>> + Send;
}

/// The inboxes a user reaches: their own and those delegated to them.
pub trait InboxDirectory: Send + Sync {
    /// Why a read failed.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Every link the user can access, own and delegated, newest first.
    fn accessible_inboxes(
        &self,
        macro_id: &str,
    ) -> impl Future<Output = Result<Vec<Link>, Self::Err>> + Send;

    /// The user's own and delegated inboxes, with only the link id email
    /// search scopes by and whether each is being disconnected. Unlike
    /// [`InboxDirectory::accessible_inboxes`], it includes links of every
    /// provider, since it decodes no provider.
    fn search_inboxes(
        &self,
        macro_id: &str,
    ) -> impl Future<Output = Result<Vec<SearchInbox>, Self::Err>> + Send;

    /// The accessible inboxes, newest first, each with its settings (defaults
    /// when it has none), newest backfill status and self-contact photo.
    fn inbox_details(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<InboxDetails>, Self::Err>> + Send;

    /// The inboxes the user owns (not delegated ones) that are syncing and
    /// whose credentials still work, newest first, for reading straight from
    /// the provider.
    fn readable_owned_inboxes(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<ReadableInbox>, Self::Err>> + Send;
}

/// Changes to one link's credentials and lifecycle.
pub trait LinkWrites: Send + Sync {
    /// Why a write failed.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Marks a link as needing reauth and records when the failure was
    /// observed. `true` only when this call flipped the link from healthy to
    /// needs-reauth, so callers notify once on that edge; `false` when it was
    /// already flagged or no such link exists.
    ///
    /// A CRM contact population share-locks a link row for its whole
    /// transaction. A health write behind one gives up after 5 s (SQLSTATE
    /// 55P03) instead of holding the caller, and its pooled connection, until
    /// it ends; the next attempt writes it again.
    fn set_needs_reauth(
        &self,
        link_id: Uuid,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Clears a link's reauth flag once its token is healthy again. A no-op
    /// when the flag isn't set, so it is cheap on every successful token
    /// fetch. Gives up behind a lock like [`LinkWrites::set_needs_reauth`].
    fn clear_needs_reauth(
        &self,
        link_id: Uuid,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Re-homes a link's `fusionauth_user_id`. Used after a shared mailbox's
    /// Google grant is relocated onto a dedicated FusionAuth user so token
    /// resolution follows it there. Fails when no such link exists.
    fn update_fusionauth_user_id(
        &self,
        link_id: Uuid,
        fusionauth_user_id: &str,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Marks a link as being deleted and stops its sync. A marked link never
    /// resumes syncing: reconnecting the same mailbox refuses it until the
    /// purge has removed the row.
    ///
    /// Idempotent and cheap to repeat: an already-marked link keeps its
    /// original `deleting_at` and the row is not rewritten. A no-op for a
    /// missing link.
    fn mark_deleting(&self, link_id: Uuid) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// The history of which mailboxes were connected, kept after they go.
pub trait LinkHistory: Send + Sync {
    /// Why a write failed.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Records that a mailbox was connected.
    fn record_connected(
        &self,
        link_id: Uuid,
        fusionauth_user_id: &str,
        email_address: &str,
        provider: UserProvider,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Records why a link's open history entries ended.
    fn record_deleted(
        &self,
        link_id: Uuid,
        deletion_reason: &str,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// Where a Gmail link's incremental sync resumes.
pub trait GmailHistories: Send + Sync {
    /// Why a read failed.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The history id stored for the link of this provider and address
    /// (lowercased first). `None` when no such link exists.
    fn history_id_for_link(
        &self,
        email_address: &str,
        provider: UserProvider,
    ) -> impl Future<Output = Result<Option<String>, Self::Err>> + Send;
}
