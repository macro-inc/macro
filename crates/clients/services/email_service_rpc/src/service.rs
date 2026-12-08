//! The internal API as Rust traits: what the email service implements
//! (served by [`crate::server`]) and what the client implements
//! ([`crate::client::EmailRpcClient`]). One trait per gRPC service.

use std::future::Future;

use uuid::Uuid;

use crate::api::{
    DraftAheadOutcome, ExistingMailbox, IndexCursor, IndexPage, IndexedMessage, MacroUserIdStr,
    MailCommand, MailOutcome, MessageList, MessagePage, OverseenMessage,
    RecentInboxMessagesResponse, RecentRead,
};
use crate::errors::CallError;

/// Mail read straight from a user's own Gmail and Outlook mailboxes.
pub trait RecentMail: Send + Sync + 'static {
    /// Why a request failed.
    type Error: CallError;

    /// `read` across `user`'s own mailboxes, newest first. Mailboxes that
    /// could not be read are listed, not failed.
    fn recent_messages(
        &self,
        user: MacroUserIdStr<'static>,
        read: RecentRead,
    ) -> impl Future<Output = Result<RecentInboxMessagesResponse, Self::Error>> + Send;
}

/// Agent teammates' mailboxes, by the agent's user id. Reads never make a
/// mailbox; reads and [`Self::release`] are retried while the service is
/// unreachable, while [`Self::provision`] is sent once per call.
pub trait AgentMailboxes: Send + Sync + 'static {
    /// Why a request failed.
    type Error: CallError;

    /// The agent's mailbox, if it has one, and where making it stands.
    fn mailbox(
        &self,
        agent: MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<ExistingMailbox, Self::Error>> + Send;

    /// A page of the agent's messages, newest first. `InvalidRequest` for a
    /// bad cursor or limit.
    fn messages(
        &self,
        agent: MacroUserIdStr<'static>,
        page: MessagePage,
    ) -> impl Future<Output = Result<MessageList, Self::Error>> + Send;

    /// One message with its sanitized HTML. `NotFound` when it is not in
    /// the agent's mailbox or the agent has none.
    fn message(
        &self,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> impl Future<Output = Result<OverseenMessage, Self::Error>> + Send;

    /// A page of the mailbox index after `after`, newest first.
    fn indexed_messages(
        &self,
        agent: MacroUserIdStr<'static>,
        after: Option<IndexCursor>,
    ) -> impl Future<Output = Result<IndexPage, Self::Error>> + Send;

    /// One message of the mailbox index, with its body. `NotFound` as
    /// [`Self::message`].
    fn indexed_message(
        &self,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> impl Future<Output = Result<IndexedMessage, Self::Error>> + Send;

    /// Make the agent's mailbox now (sent once per call). `Unavailable` when
    /// it is not made yet: failures are recorded and retried in the background.
    fn provision(
        &self,
        agent: MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Delete the agent's mailbox and its mail. Safe to repeat.
    fn release(
        &self,
        agent: MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
}

/// The operator's `mail` commands. Not idempotent: a call runs its command
/// once and is never retried.
pub trait MailAdmin: Send + Sync + 'static {
    /// Why a command was not done: `InvalidRequest` (malformed or
    /// unconfirmed), `NotFound`, `Refused`, `Upstream` or `Internal`, with
    /// the operator's message.
    type Error: CallError;

    /// Run `command`.
    fn run(
        &self,
        command: MailCommand,
    ) -> impl Future<Output = Result<MailOutcome, Self::Error>> + Send;
}

/// Reply drafts written ahead of time. Not idempotent: a call may spend a
/// model call and a slot of the owner's daily cap, so it is never retried.
pub trait DraftReplies: Send + Sync + 'static {
    /// Why a request failed.
    type Error: CallError;

    /// Draft a reply to `thread_id` as its `owner`, under their settings,
    /// usage and daily cap.
    fn draft_ahead(
        &self,
        owner: MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> impl Future<Output = Result<DraftAheadOutcome, Self::Error>> + Send;
}
