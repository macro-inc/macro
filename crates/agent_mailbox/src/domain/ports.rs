//! Ports the agent mailbox service needs.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::domain::expectations::MailExpectation;
use crate::domain::models::{
    AgentMailbox, AgentMailboxError, CancelQueued, CreateMailbox, DueSend, IndexCursor,
    IndexedMessage, MailMessage, MailboxAddress, MailboxWalk, MessageList, MessagePage,
    OutgoingMessage, ProviderMailbox, ProviderMailboxId, ProviderMessageId, ProvisionAttempt,
    ProvisionFailure, ProvisionedMailbox, QueueEntry, ReceivedMail, ReplyMessage, SendCaps,
    SendFailure, SendLimits, SendRecord, SendReservation, SentMessage, WakeArrival,
};
use crate::domain::snapshots::{MailSnapshot, MailSnapshotId, StoredSnapshot};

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
    /// The provider refused the request as invalid.
    #[error("provider rejected the request")]
    Rejected,
    /// The provider account has no mailbox left: creating one is refused
    /// until a mailbox is deleted or the plan grows.
    #[error("provider mailbox limit reached")]
    MailboxLimit,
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

/// Mailbox rows, the send counts, and the queue of sends past the caps.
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

    /// Index a message in the agent's mailbox with no wake: one it sent, or
    /// one a walk read from the provider's listing. Refreshes an indexed
    /// message's content, never its wake. `send_key` is the provider key a
    /// send went out under, so a retry with it finds the message.
    fn index_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        mailbox: &ProviderMailboxId,
        message: &IndexedMessage,
        send_key: Option<Uuid>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// A page of the agent's indexed messages, newest first, after `after`;
    /// without bodies.
    fn indexed_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<&IndexCursor>,
        limit: u8,
    ) -> impl Future<Output = Result<Vec<IndexedMessage>, Self::Err>> + Send;

    /// One of the agent's indexed messages, with its body.
    fn indexed_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> impl Future<Output = Result<Option<IndexedMessage>, Self::Err>> + Send;

    /// Claim the next ready mailbox whose provider listing was never walked
    /// into the index, holding it from other walkers for `lease`. `None`
    /// when none is due.
    fn claim_unwalked(
        &self,
        lease: chrono::Duration,
    ) -> impl Future<Output = Result<Option<MailboxWalk>, Self::Err>> + Send;

    /// Record that the mailbox was walked once (even cut short at its page
    /// limit, or gone at the provider), so it is never walked again.
    fn record_walked(
        &self,
        walk: &MailboxWalk,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// The agent's received mail that the screen let wake it, recorded after
    /// the event `after` (from the start when `None`), oldest first.
    fn wake_arrivals(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<Uuid>,
        limit: u8,
    ) -> impl Future<Output = Result<Vec<WakeArrival>, Self::Err>> + Send;

    /// Claim up to `limit` seated agent teammates whose mailbox is not
    /// ready and whose retry is due (or never tried), holding each from other
    /// replicas for `lease`.
    fn claim_provisioning(
        &self,
        limit: u8,
        lease: chrono::Duration,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, Self::Err>> + Send;

    /// Record a failed attempt to make the agent's mailbox, putting its next
    /// attempt off: twice as long each time, from 30 seconds to an hour.
    fn record_provision_failure(
        &self,
        agent: &MacroUserIdStr<'_>,
        failure: ProvisionFailure,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Forget the agent's failed attempts: its mailbox is made.
    fn clear_provisioning(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// The agent's last failed attempt, if its mailbox is not made yet.
    fn provision_attempt(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<ProvisionAttempt>, Self::Err>> + Send;

    /// Up to `limit` agents with a mailbox row who are no longer seated
    /// agent teammates: their mailbox is to be released.
    fn unseated(
        &self,
        limit: u8,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, Self::Err>> + Send;

    /// Every provider mailbox this environment records, with its agent.
    fn recorded_mailboxes(
        &self,
    ) -> impl Future<Output = Result<Vec<(ProviderMailboxId, MacroUserIdStr<'static>)>, Self::Err>> + Send;

    /// Count a send under its key against `limits` in the hour and the 24
    /// hours before `now`. A key counted within those 24 hours proceeds
    /// without counting again; one counted before them has expired.
    fn reserve_send(
        &self,
        agent: &MacroUserIdStr<'_>,
        idempotency_key: Uuid,
        limits: SendLimits,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<SendReservation, Self::Err>> + Send;

    /// The send already made under this provider key, queued, sent or failed.
    fn send_by_key(
        &self,
        agent: &MacroUserIdStr<'_>,
        send_key: Uuid,
    ) -> impl Future<Output = Result<Option<SendRecord>, Self::Err>> + Send;

    /// Queue a send, unless `queue_limit` sends are queued already (`None`).
    /// A send already made under its key is returned as it stands.
    fn queue_send(
        &self,
        agent: &MacroUserIdStr<'_>,
        mailbox: &ProviderMailboxId,
        entry: &QueueEntry,
        queue_limit: u32,
    ) -> impl Future<Output = Result<Option<SendRecord>, Self::Err>> + Send;

    /// Take up to `limit` queued sends that are due, and sends whose earlier
    /// claim's lease ran out, marking each `sending` and holding it for
    /// `lease` so no other replica sends it meanwhile.
    fn claim_due_sends(
        &self,
        limit: u16,
        lease: chrono::Duration,
    ) -> impl Future<Output = Result<Vec<DueSend>, Self::Err>> + Send;

    /// Record a claimed send as sent: it takes the provider's id, and `at`
    /// becomes `sent_at`. False when it is no longer `sending` (another
    /// relay, which took it after this one's lease ran out, recorded it).
    fn mark_queued_sent(
        &self,
        due: &DueSend,
        sent: &SentMessage,
        sent_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Put a claimed send back in the queue until `send_at`, with
    /// `attempts` failed so far.
    fn reschedule_queued(
        &self,
        due: &DueSend,
        send_at: DateTime<Utc>,
        attempts: u32,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Mark a claimed send failed for good.
    fn fail_queued(
        &self,
        due: &DueSend,
        failure: SendFailure,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Delete the agent's queued send, unless the relay is sending it.
    fn cancel_queued(
        &self,
        agent: &MacroUserIdStr<'_>,
        queued: &ProviderMessageId,
    ) -> impl Future<Output = Result<CancelQueued, Self::Err>> + Send;

    /// Record that the agent expects mail from a domain until a time,
    /// clearing its closed expectations. Registering the domain again keeps
    /// the later `until`. `None`, recording nothing, when the agent already
    /// holds `max_open` open expectations for other domains; otherwise when
    /// the expectation now closes.
    fn expect_mail(
        &self,
        agent: &MacroUserIdStr<'_>,
        expectation: &MailExpectation,
        max_open: u32,
    ) -> impl Future<Output = Result<Option<DateTime<Utc>>, Self::Err>> + Send;

    /// The agent's sends counted against `limits` in the hour and the 24
    /// hours before `now`, and its queue against `queue_limit`.
    fn send_caps(
        &self,
        agent: &MacroUserIdStr<'_>,
        limits: SendLimits,
        queue_limit: u32,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<SendCaps, Self::Err>> + Send;
}

/// Whether agent teammates are on for an agent: `enable-agent-teammates` as
/// the person who invited it sees it. Fails closed.
pub trait TeammatesRollout: Send + Sync + 'static {
    /// Whether `agent` may use its mailbox now.
    fn enabled(&self, agent: &MacroUserIdStr<'_>) -> impl Future<Output = bool> + Send;
}

/// The arrivals outbox: one row per received message, written when a
/// provider delivery is accepted, and relayed (event, then wake) afterwards.
pub trait ArrivalOutbox: Send + Sync + 'static {
    /// The error type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The ready mailbox with this provider mailbox, if any.
    fn mailbox_by_provider(
        &self,
        mailbox: &ProviderMailboxId,
    ) -> impl Future<Output = Result<Option<AgentMailbox>, Self::Err>> + Send;

    /// The agent's expectations still open, at most a handful.
    fn open_expectations(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<MailExpectation>, Self::Err>> + Send;

    /// Index a received message with its wake, once. False when the webhook
    /// already recorded it; a message only walked before gets its wake.
    fn record_received(
        &self,
        mail: &ReceivedMail,
        message: &IndexedMessage,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Take up to `limit` received messages still to relay, holding each
    /// for `lease` so no other replica relays it meanwhile.
    fn claim_due(
        &self,
        limit: u16,
        lease: chrono::Duration,
    ) -> impl Future<Output = Result<Vec<ReceivedMail>, Self::Err>> + Send;

    /// Record that `mail.received` went out for it.
    fn mark_published(
        &self,
        mail: &ReceivedMail,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Mark a received message relayed.
    fn mark_relayed(
        &self,
        mail: &ReceivedMail,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Put a failed relay off, longer after each failure.
    fn defer(&self, mail: &ReceivedMail) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// Publishes the `mail.received` event to the agent.
pub trait MailEvents: Send + Sync + 'static {
    /// The error type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Publish one received message, under its event id.
    fn received(&self, mail: &ReceivedMail) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// Tells live views of an agent's mailbox (its team admins', in the web app)
/// which index entries changed. A hint with ids only: it is not retried, and
/// readers read the mailbox again whenever they resubscribe.
pub trait MailChanges: Send + Sync + 'static {
    /// The index entries `messages` of `agent`'s mailbox were created,
    /// changed or removed. Never fails or delays the change it follows;
    /// an adapter logs what it could not publish.
    fn changed(&self, agent: &MacroUserIdStr<'_>, messages: &[ProviderMessageId]);
}

/// Wakes an agent teammate's computer if it is hibernated. Never waits for
/// the agent to connect.
pub trait AgentWakes: Send + Sync + 'static {
    /// The error type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Wake the agent's computer for received mail.
    fn wake(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// The provider account's mailboxes, for operators.
pub trait MailboxInventory: Send + Sync + 'static {
    /// Every mailbox the provider account holds, all environments' alike.
    fn mailboxes(&self)
    -> impl Future<Output = Result<Vec<ProviderMailbox>, ProviderError>> + Send;
}

/// Reads a message from the calling agent's own mailbox, with every check
/// the agent's own read makes (a seated agent teammate, its rollout, the
/// message in its mailbox).
pub trait OwnMail: Send + Sync + 'static {
    /// One message in the agent's own mailbox; `NotFound` when it isn't there.
    fn read_own_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> impl Future<Output = Result<MailMessage, AgentMailboxError>> + Send;
}

/// Who is in a channel.
pub trait ChannelParticipants: Send + Sync + 'static {
    /// The error type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Whether `user` is a participant of `channel` now (joined, not left).
    fn is_participant(
        &self,
        channel: Uuid,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;
}

/// Stored snapshots of agent mail.
pub trait MailSnapshotRepository: Send + Sync + 'static {
    /// The error type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Store the snapshot, unless one of the same agent, message and channel
    /// exists: then that one's id is answered and nothing is written.
    fn store(
        &self,
        snapshot: &MailSnapshot,
    ) -> impl Future<Output = Result<StoredSnapshot, Self::Err>> + Send;

    /// One snapshot by its id.
    fn snapshot(
        &self,
        id: MailSnapshotId,
    ) -> impl Future<Output = Result<Option<MailSnapshot>, Self::Err>> + Send;
}

/// The addresses of agents' mailboxes, for showing an agent teammate's email
/// beside its name.
pub trait MailboxAddresses: Send + Sync + 'static {
    /// The error type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The address of each of `agents`' ready mailboxes. An agent whose
    /// mailbox is not made yet, or not ready, is left out.
    fn ready_addresses(
        &self,
        agents: &[MacroUserIdStr<'_>],
    ) -> impl Future<Output = Result<Vec<MailboxAddress>, Self::Err>> + Send;
}
