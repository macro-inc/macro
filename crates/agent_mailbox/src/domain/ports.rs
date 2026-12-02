//! Ports the agent mailbox service needs.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::domain::models::{
    AgentMailbox, CreateMailbox, MailMessage, MessageList, MessagePage, OutgoingMessage,
    ProviderMailboxId, ProviderMessageId, ProvisionedMailbox, ReplyMessage, SendReservation,
    SentMessage,
};

/// How a provider call failed, in the terms the service decides on.
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    /// The provider refused Macro's key: revoked, wrong, or it asked for
    /// payment. A deployment fault, not the caller's.
    #[error("the provider refused Macro's key")]
    KeyRefused,
    /// The requested address is taken.
    #[error("address taken")]
    AddressTaken,
    /// The provider's own send limit is full.
    #[error("provider send limit reached")]
    SendLimit,
    /// The thing named does not exist.
    #[error("not found at the provider")]
    NotFound,
    /// The provider refused the request as invalid, or its account is full.
    #[error("provider rejected the request")]
    Rejected,
    /// The provider could not be reached, throttled, or failed; the outcome
    /// is unknown and the same request may be retried.
    #[error("provider unavailable")]
    Unavailable,
}

/// The mail provider, called with one server-side credential. Only the
/// service decides which mailbox a call names.
pub trait MailProvider: Send + Sync + 'static {
    /// Create a mailbox. Replaying the same idempotency key returns the same one.
    fn create_mailbox(
        &self,
        request: &CreateMailbox,
    ) -> impl Future<Output = Result<ProvisionedMailbox, ProviderError>> + Send;

    /// Cap the mailbox's sends per hour at the provider. Repeatable.
    fn limit_sends_per_hour(
        &self,
        mailbox: &ProviderMailboxId,
        max_sends_per_hour: u32,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;

    /// Delete a mailbox and its mail. Deleting one already gone succeeds.
    fn delete_mailbox(
        &self,
        mailbox: &ProviderMailboxId,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;

    /// One page of messages, newest first.
    fn list_messages(
        &self,
        mailbox: &ProviderMailboxId,
        page: &MessagePage,
    ) -> impl Future<Output = Result<MessageList, ProviderError>> + Send;

    /// One message with its body.
    fn read_message(
        &self,
        mailbox: &ProviderMailboxId,
        message: &ProviderMessageId,
    ) -> impl Future<Output = Result<MailMessage, ProviderError>> + Send;

    /// Send a new message. Replaying the idempotency key sends nothing new.
    fn send(
        &self,
        mailbox: &ProviderMailboxId,
        message: &OutgoingMessage,
        idempotency_key: Uuid,
    ) -> impl Future<Output = Result<SentMessage, ProviderError>> + Send;

    /// Reply to a message. Replaying the idempotency key sends nothing new.
    fn reply(
        &self,
        mailbox: &ProviderMailboxId,
        message: &ProviderMessageId,
        reply: &ReplyMessage,
        idempotency_key: Uuid,
    ) -> impl Future<Output = Result<SentMessage, ProviderError>> + Send;
}

/// Facts about Macro accounts.
pub trait AgentDirectory: Send + Sync + 'static {
    /// The error type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The name of this account when it is an agent teammate's; `None` for
    /// anyone else.
    fn agent_name(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<String>, Self::Err>> + Send;
}

/// Mailbox rows and the daily send count.
pub trait AgentMailboxRepository: Send + Sync + 'static {
    /// The error type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The agent's mailbox row, made with `create_key` when it has none.
    fn reserve(
        &self,
        agent: &MacroUserIdStr<'_>,
        create_key: Uuid,
    ) -> impl Future<Output = Result<AgentMailbox, Self::Err>> + Send;

    /// Record the provider's mailbox on the row `create_key` made. False when
    /// that row is gone (released meanwhile).
    fn record_created(
        &self,
        agent: &MacroUserIdStr<'_>,
        create_key: Uuid,
        mailbox: &ProvisionedMailbox,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Mark the row `create_key` made ready. False when that row is gone.
    fn mark_ready(
        &self,
        agent: &MacroUserIdStr<'_>,
        create_key: Uuid,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// The agent's mailbox row, if any.
    fn mailbox(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<AgentMailbox>, Self::Err>> + Send;

    /// Delete the agent's row and its send count, only if it is still the row
    /// `create_key` made with this provider mailbox (or none). False when it
    /// changed or is gone.
    fn delete_unchanged(
        &self,
        agent: &MacroUserIdStr<'_>,
        create_key: Uuid,
        provider_mailbox: Option<&ProviderMailboxId>,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Count a send under its key against `per_day` sends in the 24 hours
    /// before `now`. A key counted within those 24 hours proceeds without
    /// counting again; one counted before them has expired.
    fn reserve_send(
        &self,
        agent: &MacroUserIdStr<'_>,
        idempotency_key: Uuid,
        per_day: u32,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<SendReservation, Self::Err>> + Send;
}

/// Whether agent teammates are on for an agent: `enable-agent-teammates` as
/// the person who invited it sees it. Fails closed.
pub trait TeammatesRollout: Send + Sync + 'static {
    /// Whether `agent` may use its mailbox now.
    fn enabled(&self, agent: &MacroUserIdStr<'_>) -> impl Future<Output = bool> + Send;
}

/// Where the agent's provider calls are recorded as its usage. Awaited: a
/// call whose record fails answers `Unavailable`.
///
/// Boxed rather than native async: the service holds it as
/// `Arc<dyn MailUsage>`, which needs an object-safe trait (CS-60).
pub trait MailUsage: Send + Sync + 'static {
    /// Record one billed call of the agent's under `key` (the same key is the
    /// same call).
    fn record<'a>(
        &'a self,
        agent: &'a MacroUserIdStr<'_>,
        call: crate::domain::models::MailCall,
        key: String,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<(), rootcause::Report>> + Send + 'a>>;
}
