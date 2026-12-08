//! The agent mailbox use cases: an agent teammate reads, sends and replies
//! from its own mailbox, made the first time it asks; deleting the agent
//! (or removing it from its team) deletes the mailbox.
//!
//! The mailbox is always the one the caller's own account owns; no operation
//! takes a mailbox id from the caller. The only other reader is the agent's
//! team admins, read only through team_agents (the `existing_*` reads, keyed
//! by the agent's user id on internal routes), which never make a mailbox.
//! Message ids the agent passes reach the
//! provider only under its own mailbox's path, and the service checks the
//! mailbox the provider reports for every message it returns.

mod expectations;
mod provisioning;
mod queued;
/// Fakes shared with agent_mailbox_inbound's tests.
#[cfg(any(test, feature = "test-utils"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
#[doc(hidden)]
pub mod test;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument;
use uuid::Uuid;

use crate::expectations::MailExpectation;
use crate::models::{
    AgentMailbox, AgentMailboxError, CreateMailbox, IndexCursor, IndexPage, IndexedMessage,
    InjectionRisk, LocalPart, MailMessage, MailboxSetup, MailboxWalk, MessageDirection,
    MessageList, MessagePage, OutgoingMessage, OverseenMailMessage, ProviderMailboxId,
    ProviderMessageId, ProvisionedMailbox, QueueEntry, ReplyMessage, SendCaps, SendLimits,
    SendOutcome, SendRecord, SendReservation, SendState, SentMessage, VendorMode, WakeArrivals,
    WalkOutcome, WalkRound, preview,
};
use crate::ports::{
    AgentDirectory, AgentMailboxRepository, MailChanges, MailProvider, ProviderError,
    TeammatesRollout,
};

/// Most sends a mailbox makes in an hour, counted by Macro and held by the
/// provider as its guardrail too.
pub const SENDS_PER_HOUR: u32 = 10;
/// Most sends a mailbox makes in 24 hours, counted by Macro.
pub const SENDS_PER_DAY: u32 = 40;
/// Most sends a mailbox holds queued past the caps.
pub const MAX_QUEUED_SENDS: u32 = 100;
/// Both caps.
const SEND_LIMITS: SendLimits = SendLimits {
    per_hour: SENDS_PER_HOUR,
    per_day: SENDS_PER_DAY,
};
/// Most recipients, `to` and `cc` together, on one message.
pub const MAX_RECIPIENTS: usize = 20;
/// Largest body, in bytes.
pub const MAX_BODY_BYTES: usize = 256 * 1024;
/// Longest subject, in characters.
pub const MAX_SUBJECT_CHARS: usize = 998;
/// Largest page of messages.
pub const MAX_PAGE_SIZE: u8 = 50;
/// Longest display name, in characters.
pub const MAX_DISPLAY_NAME_CHARS: usize = 64;

/// Most provider pages one walk of a mailbox reads; older mail stays out of
/// the index, with a warning.
pub const WALK_PAGES: u16 = 20;
/// How long a claimed walk is held from other walkers; also the wait before
/// a failed walk is retried. Covers a whole walk at its slowest.
pub const WALK_LEASE: chrono::Duration = chrono::Duration::minutes(5);

/// How many times a release rereads a row a create changed under it.
const RELEASE_ROUNDS: u8 = 3;

/// Words a From display name may not contain, so an agent can't pass for
/// Macro or a domain's administrator.
const RESERVED_DISPLAY_WORDS: &[&str] = &[
    "abuse",
    "admin",
    "administrator",
    "hostmaster",
    "macro",
    "noreply",
    "no-reply",
    "postmaster",
    "security",
    "webmaster",
];

/// Punctuation a display name may use besides letters, digits and spaces.
/// Everything else is left off, so the From phrase can never show an address
/// (`@`, `<`, `>` and their lookalikes), quote itself out, carry an RFC 2047
/// encoded word (`=?`) or a format character. No comma: it needs a quoted
/// phrase, and the provider's quoting is unverified.
const DISPLAY_NAME_PUNCTUATION: [char; 6] = ['.', '-', '\'', '(', ')', '&'];

/// The agent mailbox service.
pub struct AgentMailboxService<Repository, Provider, Directory, Rollout, Changes> {
    repository: Repository,
    provider: Provider,
    directory: Directory,
    rollout: Rollout,
    changes: Changes,
    vendor_mode: VendorMode,
}

/// The caller's mailbox as it sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailboxAddress {
    /// The address.
    pub address: String,
    /// Whether the provider behind it is real.
    pub vendor_mode: VendorMode,
}

fn internal<Error: std::error::Error + Send + Sync + 'static>(error: Error) -> AgentMailboxError {
    AgentMailboxError::Internal(rootcause::Report::new(error).into_dynamic())
}

fn provider_error(error: ProviderError) -> AgentMailboxError {
    match error {
        ProviderError::NotFound => AgentMailboxError::NotFound,
        ProviderError::KeyRefused => AgentMailboxError::KeyRefused,
        ProviderError::MailboxLimit => AgentMailboxError::MailboxLimit,
        ProviderError::Rejected | ProviderError::AddressTaken => AgentMailboxError::Rejected,
        // Only a send meets the provider's cap, and a send queues on it
        // instead; anywhere else it is the provider throttling.
        ProviderError::SendLimit | ProviderError::Unavailable => AgentMailboxError::Unavailable,
    }
}

/// What a retry under a key answers: the send as it stands, or a refusal
/// for one that failed for good.
fn answered(record: SendRecord) -> Result<SendOutcome, AgentMailboxError> {
    match record {
        SendRecord::Outcome(outcome) => Ok(outcome),
        SendRecord::Failed => Err(AgentMailboxError::Rejected),
    }
}

/// When a counted send may go out.
enum Admission {
    /// Now: it is counted.
    Now,
    /// Once both caps fit it.
    At(DateTime<Utc>),
}

/// The provider idempotency key of one operation on one mailbox, so no two
/// mailboxes or operations ever share one.
fn provider_key(mailbox: &AgentMailbox, operation: &[u8]) -> Uuid {
    Uuid::new_v5(&mailbox.create_key, operation)
}

impl<Repository, Provider, Directory, Rollout, Changes>
    AgentMailboxService<Repository, Provider, Directory, Rollout, Changes>
where
    Repository: AgentMailboxRepository,
    Provider: MailProvider,
    Directory: AgentDirectory,
    Rollout: TeammatesRollout,
    Changes: MailChanges,
{
    /// Compose the service.
    pub fn new(
        repository: Repository,
        provider: Provider,
        directory: Directory,
        rollout: Rollout,
        changes: Changes,
        vendor_mode: VendorMode,
    ) -> Self {
        Self {
            repository,
            provider,
            directory,
            rollout,
            changes,
            vendor_mode,
        }
    }

    /// The agent's mailbox, created the first time it is asked for.
    ///
    /// Safe to repeat and to race. The row is reserved first with one create
    /// key and every attempt creates under that key, so the provider makes
    /// one mailbox however many requests arrive at once. The provider's
    /// mailbox is recorded as soon as it exists, so a release from then on
    /// deletes it; the row is ready once the hourly cap is set. A step that
    /// fails is retried by the next call.
    #[tracing::instrument(name = "agent_mailbox.ensure", skip_all, fields(agent_mailbox.created, agent_mailbox.teammates_off), err)]
    async fn ensure(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(AgentMailbox, ProvisionedMailbox), AgentMailboxError> {
        // Only a seated agent teammate uses a mailbox: a removed one keeps its
        // account, and must neither reach a mailbox a failed release left
        // behind nor make a new one nothing would delete.
        let name = self
            .directory
            .agent_name(agent)
            .await
            .map_err(internal)?
            .ok_or(AgentMailboxError::NotAnAgent)?;
        // With agent teammates off for its creator, the agent has no mailbox,
        // as it has no brain or repository: answered like any non-agent.
        // Its rollout span (a child of this one) names the agent and why.
        if !self.rollout.enabled(agent).await {
            tracing::Span::current().record("agent_mailbox.teammates_off", true);
            tracing::warn!("agent teammates are off for this agent (its creator's rollout)");
            return Err(AgentMailboxError::NotAnAgent);
        }

        if let Some(mailbox) = self.repository.mailbox(agent).await.map_err(internal)?
            && mailbox.ready
            && let Some(provisioned) = mailbox.provider.clone()
        {
            tracing::Span::current().record("agent_mailbox.created", false);
            return Ok((mailbox, provisioned));
        }

        let mailbox = self
            .repository
            .reserve(agent, Uuid::now_v7())
            .await
            .map_err(internal)?;

        let provisioned = match mailbox.provider.clone() {
            Some(provisioned) => provisioned,
            None => {
                let provisioned = self.create(&mailbox, &name).await?;
                let recorded = self
                    .repository
                    .record_created(agent, mailbox.create_key, &provisioned)
                    .await
                    .map_err(internal)?;
                if !recorded {
                    // Released while the create ran: delete what it made, so
                    // the release leaves nothing behind.
                    self.provider
                        .delete_mailbox(&provisioned.id)
                        .await
                        .map_err(provider_error)?;
                    return Err(AgentMailboxError::NotAnAgent);
                }
                provisioned
            }
        };

        self.provider
            .limit_sends_per_hour(&provisioned.id, SENDS_PER_HOUR)
            .await
            .map_err(provider_error)?;
        // A release that ran meanwhile saw the recorded mailbox and deleted it.
        let ready = self
            .repository
            .mark_ready(agent, mailbox.create_key)
            .await
            .map_err(internal)?;
        if !ready {
            return Err(AgentMailboxError::NotAnAgent);
        }

        tracing::Span::current().record("agent_mailbox.created", true);
        Ok((mailbox, provisioned))
    }

    /// Create the provider mailbox for a reserved row, named after the agent.
    async fn create(
        &self,
        mailbox: &AgentMailbox,
        name: &str,
    ) -> Result<ProvisionedMailbox, AgentMailboxError> {
        let display_name = display_name(name);
        let local_part = LocalPart::from_name(name);
        let suffixed = local_part
            .as_ref()
            .map(|local_part| local_part.with_suffix(provider_key(mailbox, b"suffix")));

        // A role name never goes to the provider as is.
        let first = match (&local_part, &suffixed) {
            (Some(local_part), Some(suffixed)) if local_part.is_reserved() => Some(suffixed),
            _ => local_part.as_ref(),
        };
        let created = self
            .provider
            .create_mailbox(&CreateMailbox {
                idempotency_key: mailbox.create_key,
                local_part: first.cloned(),
                display_name: display_name.clone(),
            })
            .await;

        match (created, suffixed) {
            (Err(ProviderError::AddressTaken), Some(suffixed)) => self
                .provider
                .create_mailbox(&CreateMailbox {
                    idempotency_key: provider_key(mailbox, b"create-suffixed"),
                    local_part: Some(suffixed),
                    display_name,
                })
                .await
                .map_err(provider_error),
            (created, _) => created.map_err(provider_error),
        }
    }

    /// The caller's mailbox address, created on first use.
    #[tracing::instrument(skip_all, err)]
    pub async fn address(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<MailboxAddress, AgentMailboxError> {
        let (_, provisioned) = self.ensure(agent).await?;
        Ok(MailboxAddress {
            address: provisioned.address,
            vendor_mode: self.vendor_mode,
        })
    }

    /// A page of the agent's messages, newest first.
    #[tracing::instrument(skip_all, fields(agent_mailbox.message_count), err)]
    pub async fn list_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        page: MessagePage,
    ) -> Result<MessageList, AgentMailboxError> {
        validate_page(&page)?;
        let (_, provisioned) = self.ensure(agent).await?;
        self.confined_list(&provisioned.id, &page).await
    }

    /// The agent's mailbox as it stands: never made here, so `None` until
    /// the agent first uses it.
    async fn existing(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ProvisionedMailbox>, AgentMailboxError> {
        let mailbox = self.repository.mailbox(agent).await.map_err(internal)?;
        Ok(mailbox
            .filter(|mailbox| mailbox.ready)
            .and_then(|mailbox| mailbox.provider))
    }

    /// The agent's mailbox address, or `None` when it has none yet. Read
    /// only, for the agent's team admins through team_agents, which checked
    /// who may see it; never makes a mailbox.
    #[tracing::instrument(skip_all, fields(agent_mailbox.exists), err)]
    pub async fn existing_address(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<MailboxAddress>, AgentMailboxError> {
        let existing = self.existing(agent).await?;
        tracing::Span::current().record("agent_mailbox.exists", existing.is_some());
        Ok(existing.map(|provisioned| MailboxAddress {
            address: provisioned.address,
            vendor_mode: self.vendor_mode,
        }))
    }

    /// A page of the agent's messages, newest first, or an empty page when
    /// it has no mailbox yet. Read only, like [`Self::existing_address`].
    #[tracing::instrument(skip_all, fields(agent_mailbox.message_count), err)]
    pub async fn existing_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        page: MessagePage,
    ) -> Result<MessageList, AgentMailboxError> {
        validate_page(&page)?;
        let Some(provisioned) = self.existing(agent).await? else {
            tracing::Span::current().record("agent_mailbox.message_count", 0);
            return Ok(MessageList {
                messages: Vec::new(),
                next_cursor: None,
            });
        };
        self.confined_list(&provisioned.id, &page).await
    }

    /// One of the agent's messages; `NotFound` when it has no mailbox yet.
    /// Read only, like [`Self::existing_address`].
    #[tracing::instrument(skip_all, err)]
    pub async fn existing_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> Result<OverseenMailMessage, AgentMailboxError> {
        let provisioned = self
            .existing(agent)
            .await?
            .ok_or(AgentMailboxError::NotFound)?;
        let found = self.confined_message(&provisioned.id, message).await?;
        Ok(OverseenMailMessage::from(found))
    }

    /// A page of a mailbox, keeping only what the provider says is in it.
    async fn confined_list(
        &self,
        mailbox: &ProviderMailboxId,
        page: &MessagePage,
    ) -> Result<MessageList, AgentMailboxError> {
        let mut list = self
            .provider
            .list_messages(mailbox, page)
            .await
            .map_err(provider_error)?;

        // A message from another mailbox here would be a provider fault, and
        // is never shown.
        let before = list.messages.len();
        list.messages.retain(|message| &message.mailbox == mailbox);
        if list.messages.len() != before {
            tracing::error!(
                dropped = before - list.messages.len(),
                "provider listed messages from another mailbox"
            );
        }
        tracing::Span::current().record("agent_mailbox.message_count", list.messages.len());
        Ok(list)
    }

    /// One of the agent's messages.
    #[tracing::instrument(skip_all, fields(agent_mailbox.text_from_html), err)]
    pub async fn read_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> Result<MailMessage, AgentMailboxError> {
        let (_, provisioned) = self.ensure(agent).await?;
        self.confined_message(&provisioned.id, message).await
    }

    /// Read a message and check the provider says it is in this mailbox.
    async fn confined_message(
        &self,
        mailbox: &ProviderMailboxId,
        message: &ProviderMessageId,
    ) -> Result<MailMessage, AgentMailboxError> {
        let found = self
            .provider
            .read_message(mailbox, message)
            .await
            .map_err(provider_error)?;
        if &found.mailbox != mailbox {
            tracing::error!("provider returned a message from another mailbox");
            return Err(AgentMailboxError::NotFound);
        }
        Ok(found.readable())
    }

    /// Send a new message from the agent's mailbox, or queue it when a cap is
    /// full. Safe to repeat with the same idempotency key: the provider sends
    /// a key once, and a retry while it is queued answers the same queued send.
    #[tracing::instrument(skip_all, fields(agent_mailbox.recipient_count = message.to.len() + message.cc.len()), err)]
    pub async fn send(
        &self,
        agent: &MacroUserIdStr<'_>,
        idempotency_key: Uuid,
        message: OutgoingMessage,
    ) -> Result<SendOutcome, AgentMailboxError> {
        validate_outgoing(&message)?;
        let (mailbox, provisioned) = self.ensure(agent).await?;
        let send_key = provider_key(&mailbox, format!("send {idempotency_key}").as_bytes());
        if let Some(record) = self
            .repository
            .send_by_key(agent, send_key)
            .await
            .map_err(internal)?
        {
            return answered(record);
        }

        let indexed = IndexedMessage {
            message_id: QueueEntry::queued_id(send_key),
            thread_id: None,
            direction: MessageDirection::Outbound,
            from: provisioned.address.clone(),
            to: message.to.clone(),
            cc: message.cc.clone(),
            subject: message.subject.clone(),
            preview: preview(&message.text_body),
            text_body: Some(message.text_body.clone()),
            at: Utc::now(),
            injection_risk: InjectionRisk::None,
            send_state: Some(SendState::Sent),
            send_at: None,
        };
        let sent = match self.count_send(agent, send_key).await? {
            Admission::Now => {
                self.provider
                    .send(&provisioned.id, &message, send_key)
                    .await
            }
            Admission::At(send_at) => {
                return self
                    .queue(agent, &provisioned.id, indexed, send_key, None, send_at)
                    .await;
            }
        };
        self.finish_send(agent, &provisioned.id, indexed, send_key, None, sent)
            .await
    }

    /// Reply to a message in the agent's mailbox, or queue the reply when a
    /// cap is full. Safe to repeat with the same idempotency key.
    #[tracing::instrument(skip_all, err)]
    pub async fn reply(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
        idempotency_key: Uuid,
        reply: ReplyMessage,
    ) -> Result<SendOutcome, AgentMailboxError> {
        validate_body(&reply.text_body)?;
        let (mailbox, provisioned) = self.ensure(agent).await?;

        // Confined before replying: an id from another mailbox is a
        // NotFound here, never a reply.
        let original = self.confined_message(&provisioned.id, message).await?;
        let send_key = provider_key(&mailbox, format!("reply {idempotency_key}").as_bytes());
        if let Some(record) = self
            .repository
            .send_by_key(agent, send_key)
            .await
            .map_err(internal)?
        {
            return answered(record);
        }

        let indexed = IndexedMessage {
            message_id: QueueEntry::queued_id(send_key),
            thread_id: original.thread_id,
            direction: MessageDirection::Outbound,
            from: provisioned.address.clone(),
            to: vec![original.from],
            cc: Vec::new(),
            subject: reply_subject(&original.subject),
            preview: preview(&reply.text_body),
            text_body: Some(reply.text_body.clone()),
            at: Utc::now(),
            injection_risk: InjectionRisk::None,
            send_state: Some(SendState::Sent),
            send_at: None,
        };
        let sent = match self.count_send(agent, send_key).await? {
            Admission::Now => {
                self.provider
                    .reply(&provisioned.id, message, &reply, send_key)
                    .await
            }
            Admission::At(send_at) => {
                return self
                    .queue(
                        agent,
                        &provisioned.id,
                        indexed,
                        send_key,
                        Some(message.clone()),
                        send_at,
                    )
                    .await;
            }
        };
        self.finish_send(
            agent,
            &provisioned.id,
            indexed,
            send_key,
            Some(message.clone()),
            sent,
        )
        .await
    }

    /// Index what the provider sent, as the agent sent it, or queue it when
    /// the provider's own hourly cap refused it. A failure to index fails the
    /// send; a retry with the same key gets the same message back and indexes
    /// it.
    async fn finish_send(
        &self,
        agent: &MacroUserIdStr<'_>,
        mailbox: &ProviderMailboxId,
        mut indexed: IndexedMessage,
        send_key: Uuid,
        reply_to: Option<ProviderMessageId>,
        sent: Result<SentMessage, ProviderError>,
    ) -> Result<SendOutcome, AgentMailboxError> {
        match sent {
            Ok(sent) => {
                indexed.message_id = sent.id.clone();
                indexed.thread_id = sent.thread_id.clone().or(indexed.thread_id);
                indexed.at = Utc::now();
                self.repository
                    .index_message(agent, mailbox, &indexed, Some(send_key))
                    .await
                    .map_err(internal)?;
                self.changes
                    .changed(agent, std::slice::from_ref(&indexed.message_id));
                Ok(SendOutcome::Sent(sent))
            }
            Err(ProviderError::SendLimit) => {
                let send_at = self.provider_retry_at(agent).await?;
                self.queue(agent, mailbox, indexed, send_key, reply_to, send_at)
                    .await
            }
            Err(error) => Err(provider_error(error)),
        }
    }

    /// Queue a send past a cap, to go out at `send_at`. Refused once the
    /// mailbox's queue is full; a send already made under the key is
    /// answered as it stands.
    async fn queue(
        &self,
        agent: &MacroUserIdStr<'_>,
        mailbox: &ProviderMailboxId,
        mut indexed: IndexedMessage,
        send_key: Uuid,
        reply_to: Option<ProviderMessageId>,
        send_at: DateTime<Utc>,
    ) -> Result<SendOutcome, AgentMailboxError> {
        indexed.message_id = QueueEntry::queued_id(send_key);
        indexed.send_state = Some(SendState::Queued);
        indexed.send_at = Some(send_at);
        let entry = QueueEntry {
            message: indexed,
            send_key,
            reply_to,
        };
        let record = self
            .repository
            .queue_send(agent, mailbox, &entry, MAX_QUEUED_SENDS)
            .await
            .map_err(internal)?
            .ok_or(AgentMailboxError::QueueFull)?;
        self.changes
            .changed(agent, std::slice::from_ref(&entry.message.message_id));
        answered(record)
    }

    /// When the provider's hourly cap fits a send again, as Macro counts the
    /// hour: when the oldest send counted in it leaves it. The send it
    /// refused was counted, so one is, unless Macro counted it over an hour
    /// ago; then the provider's window is unknown, and a whole one is waited.
    async fn provider_retry_at(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<DateTime<Utc>, AgentMailboxError> {
        let now = Utc::now();
        let caps = self
            .repository
            .send_caps(agent, SEND_LIMITS, MAX_QUEUED_SENDS, now)
            .await
            .map_err(internal)?;
        Ok(caps.hour.resets_at.unwrap_or_else(|| {
            tracing::warn!("the provider's hourly cap is full with no send counted in the hour");
            now + chrono::Duration::hours(1)
        }))
    }

    /// A page of the agent's mail from the index, newest first, after
    /// `after`; no provider call. An agent without a mailbox has none.
    #[tracing::instrument(skip_all, fields(agent_mailbox.message_count), err)]
    pub async fn indexed_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<&IndexCursor>,
    ) -> Result<IndexPage, AgentMailboxError> {
        let messages = self
            .repository
            .indexed_messages(agent, after, MAX_PAGE_SIZE)
            .await
            .map_err(internal)?;
        tracing::Span::current().record("agent_mailbox.message_count", messages.len());
        let next = (messages.len() == usize::from(MAX_PAGE_SIZE))
            .then(|| messages.last())
            .flatten()
            .map(|last| IndexCursor {
                at: last.at,
                message_id: last.message_id.clone(),
            });
        Ok(IndexPage { messages, next })
    }

    /// One of the agent's messages from the index, with its body. A message
    /// indexed without one (a walk lists no bodies) is read from the
    /// provider on its first open and its body stored, so later opens are
    /// local; a provider failure is an error, never a message without a body.
    #[tracing::instrument(skip_all, fields(agent_mailbox.body_fetched, agent_mailbox.text_from_html), err)]
    pub async fn indexed_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> Result<IndexedMessage, AgentMailboxError> {
        let found = self
            .repository
            .indexed_message(agent, message)
            .await
            .map_err(internal)?
            .ok_or(AgentMailboxError::NotFound)?;
        let fetch = found.text_body.is_none();
        tracing::Span::current().record("agent_mailbox.body_fetched", fetch);
        if !fetch {
            return Ok(found);
        }
        let provisioned = self
            .repository
            .mailbox(agent)
            .await
            .map_err(internal)?
            .and_then(|mailbox| mailbox.provider)
            .ok_or(AgentMailboxError::NotFound)?;
        let read = self.confined_message(&provisioned.id, message).await?;
        let body = read.text_body.unwrap_or_default();
        let filled = IndexedMessage {
            preview: preview(&body),
            text_body: Some(body),
            ..found
        };
        self.repository
            .index_message(agent, &provisioned.id, &filled, None)
            .await
            .map_err(internal)?;
        // Its preview is now the body's.
        self.changes
            .changed(agent, std::slice::from_ref(&filled.message_id));
        Ok(filled)
    }

    /// Walk the provider's listing of the next mailbox never walked into the
    /// index, for mail the webhook never recorded (mail from before the
    /// webhook existed, or delivered while email_service could not take it),
    /// then mark it walked so it is never walked again, even when the walk
    /// stopped at [`WALK_PAGES`]. Never wakes the agent. A failed walk is
    /// retried once its claim's lease ([`WALK_LEASE`]) runs out. An error is
    /// only a failed claim.
    ///
    /// A round with nothing due records no span; each walk has its own, with
    /// its outcome and counts.
    pub async fn walk_next(&self) -> Result<WalkRound, AgentMailboxError> {
        let Some(walk) = self
            .repository
            .claim_unwalked(WALK_LEASE)
            .await
            .map_err(internal)?
        else {
            return Ok(WalkRound::NothingDue);
        };
        let span = tracing::info_span!(
            "agent_mailbox.walk",
            provider.mailbox_id = %walk.mailbox.0,
            outcome = tracing::field::Empty,
            agent_mailbox.page_count = tracing::field::Empty,
            agent_mailbox.message_count = tracing::field::Empty,
        );
        let outcome = async {
            let outcome = self.walk(&walk).await.unwrap_or_else(|error| {
                tracing::warn!(error = ?error, "mailbox walk failed; retrying after its lease");
                WalkOutcome::Failed
            });
            tracing::Span::current().record("outcome", outcome.as_ref());
            outcome
        }
        .instrument(span)
        .await;
        Ok(WalkRound::Walked(outcome))
    }

    async fn walk(&self, walk: &MailboxWalk) -> Result<WalkOutcome, AgentMailboxError> {
        let span = tracing::Span::current();
        let mut cursor = None;
        let mut pages: u16 = 0;
        let mut message_count: usize = 0;
        let outcome = loop {
            let page = MessagePage {
                cursor,
                limit: Some(MAX_PAGE_SIZE),
            };
            let list = match self.provider.list_messages(&walk.mailbox, &page).await {
                Ok(list) => list,
                Err(ProviderError::NotFound) => {
                    tracing::error!("the provider has no such mailbox; marking it walked");
                    break WalkOutcome::MailboxGone;
                }
                Err(error) => return Err(provider_error(error)),
            };
            pages += 1;
            message_count += list.messages.len();
            self.index_listed(walk, &list.messages).await?;
            match list.next_cursor {
                None => break WalkOutcome::Walked,
                Some(_) if pages >= WALK_PAGES => {
                    tracing::warn!(
                        "mailbox walk stopped at its page limit; older mail stays out of the index"
                    );
                    break WalkOutcome::CutShort;
                }
                Some(next) => cursor = Some(next),
            }
        };
        span.record("agent_mailbox.page_count", pages);
        span.record("agent_mailbox.message_count", message_count);
        self.repository
            .record_walked(walk)
            .await
            .map_err(internal)?;
        Ok(outcome)
    }

    /// Index one page of the provider's listing of a mailbox. Refreshes the
    /// content of messages already indexed, never their wake. Messages from
    /// another mailbox are dropped and logged. The page's indexed messages
    /// are one change hint.
    async fn index_listed(
        &self,
        walk: &MailboxWalk,
        messages: &[MailMessage],
    ) -> Result<(), AgentMailboxError> {
        let mut indexed = Vec::with_capacity(messages.len());
        for message in messages {
            if message.mailbox != walk.mailbox {
                tracing::error!("provider listed a message from another mailbox");
                continue;
            }
            let at = message.created_at.unwrap_or_else(|| {
                tracing::warn!(
                    "provider listed a message with no creation time; indexing it as now"
                );
                Utc::now()
            });
            self.repository
                .index_message(
                    &walk.agent,
                    &walk.mailbox,
                    &IndexedMessage::from_read(message, at),
                    None,
                )
                .await
                .map_err(internal)?;
            indexed.push(message.id.clone());
        }
        if !indexed.is_empty() {
            self.changes.changed(&walk.agent, &indexed);
        }
        Ok(())
    }

    /// Count a send under its provider key, which names the operation too,
    /// so a send and a reply never share one count; or say when both caps
    /// fit it.
    async fn count_send(
        &self,
        agent: &MacroUserIdStr<'_>,
        send_key: Uuid,
    ) -> Result<Admission, AgentMailboxError> {
        let reservation = self
            .repository
            .reserve_send(agent, send_key, SEND_LIMITS, Utc::now())
            .await
            .map_err(internal)?;
        match reservation {
            SendReservation::Proceed => Ok(Admission::Now),
            SendReservation::LimitReached { retry_at } => Ok(Admission::At(retry_at)),
            SendReservation::KeyExpired => Err(AgentMailboxError::Invalid(
                "this idempotency key was first used over a day ago and may already have sent; check the sent mail before sending again with a new key"
                    .to_owned(),
            )),
        }
    }

    /// The agent's mail that the screen let wake it, recorded after the event
    /// `after`, oldest first: what the agent catches up on when its event
    /// stream was down. Exactly what `mail.received` carries or will carry,
    /// so catch-up never guesses from timestamps.
    #[tracing::instrument(skip_all, fields(agent_mailbox.arrival_count), err)]
    pub async fn wake_arrivals(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<Uuid>,
    ) -> Result<WakeArrivals, AgentMailboxError> {
        self.ensure(agent).await?;
        let arrivals = self
            .repository
            .wake_arrivals(agent, after, MAX_PAGE_SIZE)
            .await
            .map_err(internal)?;
        tracing::Span::current().record("agent_mailbox.arrival_count", arrivals.len());
        Ok(WakeArrivals { arrivals })
    }

    /// Every provider mailbox this environment records, with its agent.
    pub async fn recorded_mailboxes(
        &self,
    ) -> Result<Vec<(ProviderMailboxId, MacroUserIdStr<'static>)>, AgentMailboxError> {
        self.repository.recorded_mailboxes().await.map_err(internal)
    }

    /// Whether `agent` is a seated agent teammate, whose mailbox the
    /// reconciler would make again after a release.
    pub async fn seated(&self, agent: &MacroUserIdStr<'_>) -> Result<bool, AgentMailboxError> {
        Ok(self
            .directory
            .agent_name(agent)
            .await
            .map_err(internal)?
            .is_some())
    }

    /// Delete the agent's mailbox and its mail. Safe to repeat; an agent
    /// without a mailbox is done.
    ///
    /// The row is deleted only as it was read, so a create that records its
    /// provider mailbox in between makes this go round again and delete that
    /// too; a create that finds the row gone deletes what it made. The
    /// provider mailbox goes first, so a failure leaves the row for a retry.
    #[tracing::instrument(name = "agent_mailbox.release", skip_all, fields(agent_mailbox.had_mailbox), err)]
    pub async fn release(&self, agent: &MacroUserIdStr<'_>) -> Result<(), AgentMailboxError> {
        // Its failed attempts go with it, so a release never leaves a retry.
        self.repository
            .clear_provisioning(agent)
            .await
            .map_err(internal)?;
        // A row's provider mailbox is recorded at most once, so this settles
        // by the second round.
        for _ in 0..RELEASE_ROUNDS {
            let mailbox = self.repository.mailbox(agent).await.map_err(internal)?;
            tracing::Span::current().record("agent_mailbox.had_mailbox", mailbox.is_some());
            let Some(mailbox) = mailbox else {
                return Ok(());
            };

            let provider_mailbox = mailbox.provider.as_ref().map(|provisioned| &provisioned.id);
            if let Some(provider_mailbox) = provider_mailbox {
                self.provider
                    .delete_mailbox(provider_mailbox)
                    .await
                    .map_err(provider_error)?;
            }
            let deleted = self
                .repository
                .delete_unchanged(agent, mailbox.create_key, provider_mailbox)
                .await
                .map_err(internal)?;
            if deleted {
                return Ok(());
            }
        }
        Err(AgentMailboxError::Unavailable)
    }
}

/// The agent's name as its From display name, when it is safe to show.
fn display_name(name: &str) -> Option<String> {
    let name = name.trim();
    let allowed = |character: char| {
        character.is_alphabetic()
            || character.is_numeric()
            || character == ' '
            || DISPLAY_NAME_PUNCTUATION.contains(&character)
    };
    let usable = !name.is_empty()
        && name.chars().count() <= MAX_DISPLAY_NAME_CHARS
        && name.chars().all(allowed)
        && !names_a_reserved_role(name);
    usable.then(|| name.to_owned())
}

fn names_a_reserved_role(name: &str) -> bool {
    use unicode_normalization::UnicodeNormalization;
    // Compatibility forms first, so fullwidth and other variants of a
    // reserved word read as the word.
    let name: String = name.nfkc().collect();
    // Whole hyphenated words (`no-reply`) and each of their parts
    // (`Macro-Admin`).
    name.split(|character: char| !character.is_alphanumeric() && character != '-')
        .flat_map(|word| std::iter::once(word).chain(word.split('-')))
        .any(|word| RESERVED_DISPLAY_WORDS.contains(&word.to_lowercase().as_str()))
}

fn validate_page(page: &MessagePage) -> Result<(), AgentMailboxError> {
    if page
        .limit
        .is_some_and(|limit| limit == 0 || limit > MAX_PAGE_SIZE)
    {
        return Err(AgentMailboxError::Invalid(format!(
            "limit must be 1 to {MAX_PAGE_SIZE}"
        )));
    }
    Ok(())
}

/// The subject of a reply to `subject`: prefixed once with `Re: `.
fn reply_subject(subject: &str) -> String {
    let already = subject
        .get(..3)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("re:"));
    if already {
        subject.to_owned()
    } else {
        format!("Re: {subject}")
    }
}

fn validate_body(body: &str) -> Result<(), AgentMailboxError> {
    if body.trim().is_empty() {
        return Err(AgentMailboxError::Invalid("the body is empty".to_owned()));
    }
    if body.len() > MAX_BODY_BYTES {
        return Err(AgentMailboxError::Invalid(format!(
            "the body is over {MAX_BODY_BYTES} bytes"
        )));
    }
    Ok(())
}

fn validate_outgoing(message: &OutgoingMessage) -> Result<(), AgentMailboxError> {
    let recipients = message.to.len() + message.cc.len();
    if message.to.is_empty() || recipients > MAX_RECIPIENTS {
        return Err(AgentMailboxError::Invalid(format!(
            "a message needs 1 to {MAX_RECIPIENTS} recipients"
        )));
    }
    let every_address_valid = message
        .to
        .iter()
        .chain(&message.cc)
        .all(|address| email_validator::is_valid_email(address));
    if !every_address_valid {
        return Err(AgentMailboxError::Invalid(
            "a recipient is not an email address".to_owned(),
        ));
    }
    if message.subject.chars().count() > MAX_SUBJECT_CHARS || message.subject.contains(['\r', '\n'])
    {
        return Err(AgentMailboxError::Invalid(
            "the subject is too long or spans lines".to_owned(),
        ));
    }
    validate_body(&message.text_body)
}

/// The agent mailbox use cases, as the inbound adapters call them.
pub trait AgentMailboxUseCases: Send + Sync + 'static {
    /// See [`AgentMailboxService::address`].
    fn address(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<MailboxAddress, AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::list_messages`].
    fn list_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        page: MessagePage,
    ) -> impl Future<Output = Result<MessageList, AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::read_message`].
    fn read_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> impl Future<Output = Result<MailMessage, AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::existing_address`].
    fn existing_address(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<MailboxAddress>, AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::existing_messages`].
    fn existing_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        page: MessagePage,
    ) -> impl Future<Output = Result<MessageList, AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::existing_message`].
    fn existing_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> impl Future<Output = Result<OverseenMailMessage, AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::send`].
    fn send(
        &self,
        agent: &MacroUserIdStr<'_>,
        idempotency_key: Uuid,
        message: OutgoingMessage,
    ) -> impl Future<Output = Result<SendOutcome, AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::reply`].
    fn reply(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
        idempotency_key: Uuid,
        reply: ReplyMessage,
    ) -> impl Future<Output = Result<SendOutcome, AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::cancel_queued`].
    fn cancel_queued(
        &self,
        agent: &MacroUserIdStr<'_>,
        queued: &ProviderMessageId,
    ) -> impl Future<Output = Result<(), AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::expect`].
    fn expect(
        &self,
        agent: &MacroUserIdStr<'_>,
        from_domain: &str,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<MailExpectation, AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::send_caps`].
    fn send_caps(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<SendCaps, AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::provision`].
    fn provision(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<MailboxAddress, AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::setup`].
    fn setup(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<MailboxSetup, AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::release`].
    fn release(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::wake_arrivals`].
    fn wake_arrivals(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<Uuid>,
    ) -> impl Future<Output = Result<WakeArrivals, AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::indexed_messages`].
    fn indexed_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<&IndexCursor>,
    ) -> impl Future<Output = Result<IndexPage, AgentMailboxError>> + Send;
    /// See [`AgentMailboxService::indexed_message`].
    fn indexed_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> impl Future<Output = Result<IndexedMessage, AgentMailboxError>> + Send;
}

impl<Repository, Provider, Directory, Rollout, Changes> AgentMailboxUseCases
    for AgentMailboxService<Repository, Provider, Directory, Rollout, Changes>
where
    Repository: AgentMailboxRepository,
    Provider: MailProvider,
    Directory: AgentDirectory,
    Rollout: TeammatesRollout,
    Changes: MailChanges,
{
    fn address(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<MailboxAddress, AgentMailboxError>> + Send {
        AgentMailboxService::address(self, agent)
    }

    fn list_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        page: MessagePage,
    ) -> impl Future<Output = Result<MessageList, AgentMailboxError>> + Send {
        AgentMailboxService::list_messages(self, agent, page)
    }

    fn read_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> impl Future<Output = Result<MailMessage, AgentMailboxError>> + Send {
        AgentMailboxService::read_message(self, agent, message)
    }

    fn existing_address(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<MailboxAddress>, AgentMailboxError>> + Send {
        AgentMailboxService::existing_address(self, agent)
    }

    fn existing_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        page: MessagePage,
    ) -> impl Future<Output = Result<MessageList, AgentMailboxError>> + Send {
        AgentMailboxService::existing_messages(self, agent, page)
    }

    fn existing_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> impl Future<Output = Result<OverseenMailMessage, AgentMailboxError>> + Send {
        AgentMailboxService::existing_message(self, agent, message)
    }

    fn send(
        &self,
        agent: &MacroUserIdStr<'_>,
        idempotency_key: Uuid,
        message: OutgoingMessage,
    ) -> impl Future<Output = Result<SendOutcome, AgentMailboxError>> + Send {
        AgentMailboxService::send(self, agent, idempotency_key, message)
    }

    fn reply(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
        idempotency_key: Uuid,
        reply: ReplyMessage,
    ) -> impl Future<Output = Result<SendOutcome, AgentMailboxError>> + Send {
        AgentMailboxService::reply(self, agent, message, idempotency_key, reply)
    }

    fn cancel_queued(
        &self,
        agent: &MacroUserIdStr<'_>,
        queued: &ProviderMessageId,
    ) -> impl Future<Output = Result<(), AgentMailboxError>> + Send {
        AgentMailboxService::cancel_queued(self, agent, queued)
    }

    fn expect(
        &self,
        agent: &MacroUserIdStr<'_>,
        from_domain: &str,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<MailExpectation, AgentMailboxError>> + Send {
        AgentMailboxService::expect(self, agent, from_domain, until)
    }

    fn send_caps(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<SendCaps, AgentMailboxError>> + Send {
        AgentMailboxService::send_caps(self, agent)
    }

    fn provision(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<MailboxAddress, AgentMailboxError>> + Send {
        AgentMailboxService::provision(self, agent)
    }

    fn setup(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<MailboxSetup, AgentMailboxError>> + Send {
        AgentMailboxService::setup(self, agent)
    }

    fn release(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), AgentMailboxError>> + Send {
        AgentMailboxService::release(self, agent)
    }

    fn wake_arrivals(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<Uuid>,
    ) -> impl Future<Output = Result<WakeArrivals, AgentMailboxError>> + Send {
        AgentMailboxService::wake_arrivals(self, agent, after)
    }

    fn indexed_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<&IndexCursor>,
    ) -> impl Future<Output = Result<IndexPage, AgentMailboxError>> + Send {
        AgentMailboxService::indexed_messages(self, agent, after)
    }

    fn indexed_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> impl Future<Output = Result<IndexedMessage, AgentMailboxError>> + Send {
        AgentMailboxService::indexed_message(self, agent, message)
    }
}
