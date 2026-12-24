//! Capability-oriented ports for provider email APIs.

mod mailbox;
pub use mailbox::*;

use std::future::Future;

use email_types::email::service::label::Label;
use email_types::service::contact::Contact;
use email_types::service::link::Link;
use uuid::Uuid;

use super::models::{
    AccessToken, ApiOperationKind, CalendarPart, ChangePage, ContactPage, EmailApiError,
    MessageIdPage, MessageWithCalendarParts, ProviderSubscription, RateLimitRefusal, RequestPermit,
    SendRequest, SentIds, SyncCursor, ThreadListPage, TokenError, TokenFreshness,
};

#[cfg(test)]
mod test;

/// Incremental synchronization and mailbox discovery capabilities.
pub trait MailboxSyncClient: Send + Sync + 'static {
    /// Returns the number of threads currently reported by the mailbox.
    fn get_thread_count(
        &self,
        access_token: &AccessToken,
    ) -> impl Future<Output = Result<u64, EmailApiError>> + Send;

    /// Returns one page of the mailbox changes that follow `cursor`. Pass the
    /// previous page's `next_page_token` to continue.
    fn list_changes_page(
        &self,
        access_token: &AccessToken,
        cursor: &SyncCursor,
        page_token: Option<&str>,
    ) -> impl Future<Output = Result<ChangePage, EmailApiError>> + Send;
}

/// Mailbox push-notification subscription capabilities.
pub trait MailboxSubscriptionClient: Send + Sync + 'static {
    /// Creates or renews the provider notification subscription.
    fn subscribe(
        &self,
        access_token: &AccessToken,
    ) -> impl Future<Output = Result<ProviderSubscription, EmailApiError>> + Send;

    /// Stops provider notifications for the mailbox.
    fn unsubscribe(
        &self,
        access_token: &AccessToken,
    ) -> impl Future<Output = Result<(), EmailApiError>> + Send;
}

/// Message and thread read/write capabilities, excluding message sending.
pub trait MailboxMessageClient: Send + Sync + 'static {
    /// Fetches and normalizes one provider message, surfacing any calendar
    /// invitation parts found in the same wire fetch.
    fn get_message(
        &self,
        access_token: &AccessToken,
        link_id: Uuid,
        provider_message_id: &str,
    ) -> impl Future<Output = Result<Option<MessageWithCalendarParts>, EmailApiError>> + Send;

    /// Fetches the provider label identifiers currently attached to a message.
    fn get_message_label_ids(
        &self,
        access_token: &AccessToken,
        provider_message_id: &str,
    ) -> impl Future<Output = Result<Option<Vec<String>>, EmailApiError>> + Send;

    /// Lists message identifiers carrying all requested provider labels.
    fn list_messages(
        &self,
        access_token: &AccessToken,
        limit: u32,
        label_ids: &[&str],
    ) -> impl Future<Output = Result<Vec<String>, EmailApiError>> + Send;

    /// Lists one page of up to `max_results` identifiers of messages
    /// received at or after `since`, newest first, carrying all requested
    /// provider labels; `page_token` continues a previous page.
    fn list_messages_since(
        &self,
        access_token: &AccessToken,
        max_results: u32,
        label_ids: &[&str],
        since: chrono::DateTime<chrono::Utc>,
        page_token: Option<&str>,
    ) -> impl Future<Output = Result<MessageIdPage, EmailApiError>> + Send;

    /// Lists the message identifiers belonging to a provider thread.
    fn get_message_ids_for_thread(
        &self,
        access_token: &AccessToken,
        provider_thread_id: &str,
    ) -> impl Future<Output = Result<Vec<String>, EmailApiError>> + Send;

    /// Fetches and normalizes every message in a provider thread, each with
    /// its calendar invitation parts, in one provider read.
    fn get_thread(
        &self,
        access_token: &AccessToken,
        link_id: Uuid,
        provider_thread_id: &str,
    ) -> impl Future<Output = Result<Vec<MessageWithCalendarParts>, EmailApiError>> + Send;

    /// Lists one page of provider threads.
    fn list_threads(
        &self,
        access_token: &AccessToken,
        limit: u32,
        next_page_token: Option<&str>,
        label_ids: &[&str],
    ) -> impl Future<Output = Result<ThreadListPage, EmailApiError>> + Send;

    /// Adds and removes provider labels from one message.
    fn modify_message_labels(
        &self,
        access_token: &AccessToken,
        provider_message_id: &str,
        label_ids_to_add: &[String],
        label_ids_to_remove: &[String],
    ) -> impl Future<Output = Result<(), EmailApiError>> + Send;

    /// Adds and removes provider labels from many messages in one request.
    /// The provider reports no per-message outcome: the request succeeds or
    /// fails as a whole.
    fn batch_modify_message_labels(
        &self,
        access_token: &AccessToken,
        provider_message_ids: &[String],
        label_ids_to_add: &[String],
        label_ids_to_remove: &[String],
    ) -> impl Future<Output = Result<(), EmailApiError>> + Send;
}

/// Message sending capability.
pub trait MailboxSendClient: Send + Sync + 'static {
    /// Builds and sends a message, optionally in an existing provider thread.
    fn send_message(
        &self,
        access_token: &AccessToken,
        request: &SendRequest,
        provider_thread_id: Option<&str>,
    ) -> impl Future<Output = Result<SentIds, EmailApiError>> + Send;
}

/// Explicitly separated provider dispatch and delivery reconciliation.
///
/// This optional capability leaves existing message-send implementations intact.
pub trait MailboxSendRecoveryClient: Send + Sync + 'static {
    /// Dispatches already-built MIME once, without token refresh or send retries.
    fn send_prepared(
        &self,
        access_token: &AccessToken,
        mime: &[u8],
        provider_thread_id: Option<&str>,
    ) -> impl Future<Output = Result<SentIds, EmailApiError>> + Send;

    /// Finds one sent message by the stable RFC 5322 Message-ID. An empty result
    /// does not prove that an earlier ambiguous request was never delivered.
    fn find_sent_message(
        &self,
        access_token: &AccessToken,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<SentIds>, EmailApiError>> + Send;

    /// Lists one page of messages sent shortly after `sent_after` (Unix
    /// seconds), newest first; `page_token` continues a previous page.
    fn list_sent_messages(
        &self,
        access_token: &AccessToken,
        sent_after: i64,
        page_token: Option<&str>,
    ) -> impl Future<Output = Result<MessageIdPage, EmailApiError>> + Send;

    /// Returns one message's identifiers if its delivery header carries
    /// `message_id`.
    fn match_sent_message(
        &self,
        access_token: &AccessToken,
        provider_message_id: &str,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<SentIds>, EmailApiError>> + Send;
}

/// Mailbox label management capabilities.
pub trait MailboxLabelClient: Send + Sync + 'static {
    /// Lists and normalizes all mailbox labels.
    fn list_labels(
        &self,
        access_token: &AccessToken,
        link_id: Uuid,
    ) -> impl Future<Output = Result<Vec<Label>, EmailApiError>> + Send;

    /// Creates and normalizes a user label.
    fn create_label(
        &self,
        access_token: &AccessToken,
        link_id: Uuid,
        name: &str,
    ) -> impl Future<Output = Result<Label, EmailApiError>> + Send;

    /// Deletes a provider label.
    fn delete_label(
        &self,
        access_token: &AccessToken,
        provider_label_id: &str,
    ) -> impl Future<Output = Result<(), EmailApiError>> + Send;
}

/// Providers whose label names can change independently of assignment identity.
pub trait MailboxLabelRenameClient: Send + Sync + 'static {
    /// Renames the provider label without replacing it or changing other fields.
    fn rename_label(
        &self,
        access_token: &AccessToken,
        provider_label_id: &str,
        name: &str,
    ) -> impl Future<Output = Result<(), EmailApiError>> + Send;
}

/// Calendar invitation discovery capability.
///
/// This id-based lookup issues a fresh provider fetch (and pays its quota
/// charge). Ingest paths that already hold the fetched message should use the
/// calendar parts surfaced by [`MailboxMessageClient::get_message`] instead;
/// this port exists for durable re-extraction jobs where a fresh fetch is
/// correct.
pub trait MailboxCalendarClient: Send + Sync + 'static {
    /// Finds provider-neutral calendar parts in one message.
    fn get_calendar_parts(
        &self,
        access_token: &AccessToken,
        provider_message_id: &str,
    ) -> impl Future<Output = Result<Vec<CalendarPart>, EmailApiError>> + Send;
}

/// Message attachment download capability.
pub trait MailboxAttachmentClient: Send + Sync + 'static {
    /// Downloads the decoded bytes of a provider attachment.
    fn get_attachment(
        &self,
        access_token: &AccessToken,
        provider_message_id: &str,
        provider_attachment_id: &str,
    ) -> impl Future<Output = Result<Vec<u8>, EmailApiError>> + Send;
}

/// Original message source capability.
pub trait MailboxRawMessageClient: Send + Sync + 'static {
    /// Fetches a message's original RFC 822 bytes.
    fn get_raw_message(
        &self,
        access_token: &AccessToken,
        provider_message_id: &str,
    ) -> impl Future<Output = Result<Vec<u8>, EmailApiError>> + Send;
}

/// Mailbox contact synchronization capabilities.
pub trait MailboxContactsClient: Send + Sync + 'static {
    /// Fetches and normalizes the mailbox owner's contact record.
    fn get_self_contact(
        &self,
        access_token: &AccessToken,
        link_id: Uuid,
    ) -> impl Future<Output = Result<Contact, EmailApiError>> + Send;

    /// Fetches and normalizes one page of primary contacts from an optional
    /// synchronization token. Pass the previous page's `next_page_token` to continue.
    fn list_contacts_page(
        &self,
        access_token: &AccessToken,
        link_id: Uuid,
        sync_token: Option<&str>,
        page_token: Option<&str>,
    ) -> impl Future<Output = Result<ContactPage, EmailApiError>> + Send;

    /// Fetches and normalizes one page of automatically collected contacts.
    fn list_other_contacts_page(
        &self,
        access_token: &AccessToken,
        link_id: Uuid,
        sync_token: Option<&str>,
        page_token: Option<&str>,
    ) -> impl Future<Output = Result<ContactPage, EmailApiError>> + Send;
}

/// Blocked-sender management capabilities.
pub trait MailboxBlocklistClient: Send + Sync + 'static {
    /// Ensures messages from `email_address` are sent to trash.
    fn block_sender(
        &self,
        access_token: &AccessToken,
        email_address: &str,
    ) -> impl Future<Output = Result<(), EmailApiError>> + Send;

    /// Removes the blocked-sender rule for `email_address`, when present.
    fn unblock_sender(
        &self,
        access_token: &AccessToken,
        email_address: &str,
    ) -> impl Future<Output = Result<(), EmailApiError>> + Send;

    /// Lists email addresses covered by blocked-sender rules.
    fn list_blocked_senders(
        &self,
        access_token: &AccessToken,
    ) -> impl Future<Output = Result<Vec<String>, EmailApiError>> + Send;
}

/// Provider repository assembled from the eight core mailbox capabilities.
///
/// [`MailboxCalendarClient`] is deliberately not part of this bound: calendar
/// part discovery is optional and composed separately where needed.
pub trait EmailApiClientRepository:
    MailboxSyncClient
    + MailboxSubscriptionClient
    + MailboxMessageClient
    + MailboxSendClient
    + MailboxLabelClient
    + MailboxAttachmentClient
    + MailboxContactsClient
    + MailboxBlocklistClient
{
}

impl<T> EmailApiClientRepository for T where
    T: MailboxSyncClient
        + MailboxSubscriptionClient
        + MailboxMessageClient
        + MailboxSendClient
        + MailboxLabelClient
        + MailboxAttachmentClient
        + MailboxContactsClient
        + MailboxBlocklistClient
{
}

/// Acquires provider access tokens for a linked mailbox.
pub trait ProviderTokenSource: Send + Sync + 'static {
    /// Returns an access token with the requested freshness.
    fn get_access_token(
        &self,
        link_id: Uuid,
        freshness: TokenFreshness,
    ) -> impl Future<Output = Result<AccessToken, TokenError>> + Send;

    /// Returns an access token for a link that may not have been persisted yet.
    ///
    /// Required (no default): a default delegating to the id-based lookup
    /// would contradict this method's purpose — the link's row may not exist
    /// yet — and an implementor silently relying on it would break mailbox
    /// initialization.
    fn get_access_token_for_link(
        &self,
        link: &Link,
        freshness: TokenFreshness,
    ) -> impl Future<Output = Result<AccessToken, TokenError>> + Send;

    /// Returns an access token without recording token-health side effects.
    ///
    /// Teardown flows use this: a failed acquisition while deleting a link
    /// must not mark the link as needing reauthorization or notify the user
    /// about an inbox that is being intentionally removed.
    fn get_access_token_health_neutral(
        &self,
        link: &Link,
        freshness: TokenFreshness,
    ) -> impl Future<Output = Result<AccessToken, TokenError>> + Send;
}

/// Applies provider quota policy before an outbound request.
pub trait ProviderRateLimiter: Send + Sync + 'static {
    /// Allows or refuses an operation for a linked mailbox.
    fn check_rate_limit(
        &self,
        link_id: Uuid,
        operation: ApiOperationKind,
    ) -> impl Future<Output = Result<(), RateLimitRefusal>> + Send;
}

/// Admits provider requests for a linked mailbox. An admitted request holds a
/// permit until it completes. A permit dropped unfinished releases itself, and
/// a crashed process's permits expire on their own.
pub trait ProviderRequestGate: Send + Sync + 'static {
    /// Admits one operation, or reports when the mailbox may try again. An
    /// adapter may hold the caller briefly for room before refusing.
    fn acquire(
        &self,
        link_id: Uuid,
        operation: ApiOperationKind,
    ) -> impl Future<Output = Result<RequestPermit, RateLimitRefusal>> + Send;

    /// Releases a permit. A provider rate limit in `error` makes every caller
    /// for the mailbox wait out a shared cooldown.
    fn finish(
        &self,
        permit: RequestPermit,
        error: Option<&EmailApiError>,
    ) -> impl Future<Output = ()> + Send;
}

/// Mailbox adapter used when provider capabilities are intentionally unavailable.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoOpMailboxClient;

/// Token source used when provider token acquisition is intentionally unavailable.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoOpProviderTokenSource;

/// Rate limiter that permits every operation.
#[derive(Debug, Clone, Copy, Default)]
pub struct AlwaysAllowRateLimiter;

fn unavailable() -> EmailApiError {
    EmailApiError::Permanent {
        message: "email provider capability is not configured".to_string(),
    }
}

impl MailboxSyncClient for NoOpMailboxClient {
    async fn get_thread_count(&self, _: &AccessToken) -> Result<u64, EmailApiError> {
        Err(unavailable())
    }

    async fn list_changes_page(
        &self,
        _: &AccessToken,
        _: &SyncCursor,
        _: Option<&str>,
    ) -> Result<ChangePage, EmailApiError> {
        Err(unavailable())
    }
}

impl MailboxSubscriptionClient for NoOpMailboxClient {
    async fn subscribe(&self, _: &AccessToken) -> Result<ProviderSubscription, EmailApiError> {
        Err(unavailable())
    }

    async fn unsubscribe(&self, _: &AccessToken) -> Result<(), EmailApiError> {
        Err(unavailable())
    }
}

impl MailboxMessageClient for NoOpMailboxClient {
    async fn get_message(
        &self,
        _: &AccessToken,
        _: Uuid,
        _: &str,
    ) -> Result<Option<MessageWithCalendarParts>, EmailApiError> {
        Err(unavailable())
    }

    async fn get_message_label_ids(
        &self,
        _: &AccessToken,
        _: &str,
    ) -> Result<Option<Vec<String>>, EmailApiError> {
        Err(unavailable())
    }

    async fn list_messages(
        &self,
        _: &AccessToken,
        _: u32,
        _: &[&str],
    ) -> Result<Vec<String>, EmailApiError> {
        Err(unavailable())
    }

    async fn list_messages_since(
        &self,
        _: &AccessToken,
        _: u32,
        _: &[&str],
        _: chrono::DateTime<chrono::Utc>,
        _: Option<&str>,
    ) -> Result<MessageIdPage, EmailApiError> {
        Err(unavailable())
    }

    async fn get_message_ids_for_thread(
        &self,
        _: &AccessToken,
        _: &str,
    ) -> Result<Vec<String>, EmailApiError> {
        Err(unavailable())
    }

    async fn get_thread(
        &self,
        _: &AccessToken,
        _: Uuid,
        _: &str,
    ) -> Result<Vec<MessageWithCalendarParts>, EmailApiError> {
        Err(unavailable())
    }

    async fn list_threads(
        &self,
        _: &AccessToken,
        _: u32,
        _: Option<&str>,
        _: &[&str],
    ) -> Result<ThreadListPage, EmailApiError> {
        Err(unavailable())
    }

    async fn modify_message_labels(
        &self,
        _: &AccessToken,
        _: &str,
        _: &[String],
        _: &[String],
    ) -> Result<(), EmailApiError> {
        Err(unavailable())
    }

    async fn batch_modify_message_labels(
        &self,
        _: &AccessToken,
        _: &[String],
        _: &[String],
        _: &[String],
    ) -> Result<(), EmailApiError> {
        Err(unavailable())
    }
}

impl MailboxSendClient for NoOpMailboxClient {
    async fn send_message(
        &self,
        _: &AccessToken,
        _: &SendRequest,
        _: Option<&str>,
    ) -> Result<SentIds, EmailApiError> {
        Err(unavailable())
    }
}

impl MailboxSendRecoveryClient for NoOpMailboxClient {
    async fn send_prepared(
        &self,
        _: &AccessToken,
        _: &[u8],
        _: Option<&str>,
    ) -> Result<SentIds, EmailApiError> {
        Err(unavailable())
    }

    async fn find_sent_message(
        &self,
        _: &AccessToken,
        _: &str,
    ) -> Result<Option<SentIds>, EmailApiError> {
        Err(unavailable())
    }

    async fn list_sent_messages(
        &self,
        _: &AccessToken,
        _: i64,
        _: Option<&str>,
    ) -> Result<MessageIdPage, EmailApiError> {
        Err(unavailable())
    }

    async fn match_sent_message(
        &self,
        _: &AccessToken,
        _: &str,
        _: &str,
    ) -> Result<Option<SentIds>, EmailApiError> {
        Err(unavailable())
    }
}

impl MailboxLabelClient for NoOpMailboxClient {
    async fn list_labels(&self, _: &AccessToken, _: Uuid) -> Result<Vec<Label>, EmailApiError> {
        Err(unavailable())
    }

    async fn create_label(
        &self,
        _: &AccessToken,
        _: Uuid,
        _: &str,
    ) -> Result<Label, EmailApiError> {
        Err(unavailable())
    }

    async fn delete_label(&self, _: &AccessToken, _: &str) -> Result<(), EmailApiError> {
        Err(unavailable())
    }
}

impl MailboxAttachmentClient for NoOpMailboxClient {
    async fn get_attachment(
        &self,
        _: &AccessToken,
        _: &str,
        _: &str,
    ) -> Result<Vec<u8>, EmailApiError> {
        Err(unavailable())
    }
}

impl MailboxRawMessageClient for NoOpMailboxClient {
    async fn get_raw_message(&self, _: &AccessToken, _: &str) -> Result<Vec<u8>, EmailApiError> {
        Err(unavailable())
    }
}

impl MailboxContactsClient for NoOpMailboxClient {
    async fn get_self_contact(&self, _: &AccessToken, _: Uuid) -> Result<Contact, EmailApiError> {
        Err(unavailable())
    }

    async fn list_contacts_page(
        &self,
        _: &AccessToken,
        _: Uuid,
        _: Option<&str>,
        _: Option<&str>,
    ) -> Result<ContactPage, EmailApiError> {
        Err(unavailable())
    }

    async fn list_other_contacts_page(
        &self,
        _: &AccessToken,
        _: Uuid,
        _: Option<&str>,
        _: Option<&str>,
    ) -> Result<ContactPage, EmailApiError> {
        Err(unavailable())
    }
}

impl MailboxBlocklistClient for NoOpMailboxClient {
    async fn block_sender(&self, _: &AccessToken, _: &str) -> Result<(), EmailApiError> {
        Err(unavailable())
    }

    async fn unblock_sender(&self, _: &AccessToken, _: &str) -> Result<(), EmailApiError> {
        Err(unavailable())
    }

    async fn list_blocked_senders(&self, _: &AccessToken) -> Result<Vec<String>, EmailApiError> {
        Err(unavailable())
    }
}

impl ProviderTokenSource for NoOpProviderTokenSource {
    async fn get_access_token(
        &self,
        _: Uuid,
        _: TokenFreshness,
    ) -> Result<AccessToken, TokenError> {
        Err(TokenError::Permanent {
            message: "email provider token source is not configured".to_string(),
        })
    }

    async fn get_access_token_for_link(
        &self,
        _: &Link,
        _: TokenFreshness,
    ) -> Result<AccessToken, TokenError> {
        Err(TokenError::Permanent {
            message: "email provider token source is not configured".to_string(),
        })
    }

    async fn get_access_token_health_neutral(
        &self,
        _: &Link,
        _: TokenFreshness,
    ) -> Result<AccessToken, TokenError> {
        Err(TokenError::Permanent {
            message: "email provider token source is not configured".to_string(),
        })
    }
}

impl ProviderRateLimiter for AlwaysAllowRateLimiter {
    async fn check_rate_limit(&self, _: Uuid, _: ApiOperationKind) -> Result<(), RateLimitRefusal> {
        Ok(())
    }
}

impl ProviderRequestGate for AlwaysAllowRateLimiter {
    async fn acquire(
        &self,
        link_id: Uuid,
        _: ApiOperationKind,
    ) -> Result<RequestPermit, RateLimitRefusal> {
        Ok(RequestPermit::new(link_id, Uuid::nil(), |_, _| {}))
    }

    async fn finish(&self, permit: RequestPermit, _: Option<&EmailApiError>) {
        permit.disarm();
    }
}
