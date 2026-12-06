use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::*;
use crate::domain::models::ProviderMailbox;
use crate::domain::models::{
    CancelQueued, DueSend, InjectionRisk, MailboxSetup, MessageDirection, ProviderMailboxId,
    ProvisionFailure, QueueUse, QueuedMessage, QueuedSend, Reconciled, SendFailure,
};
use crate::domain::ports::MailboxInventory;

mod queued;

/// A provider in memory: mailboxes by create key, addresses taken, and every
/// call it got.
#[derive(Default)]
pub(crate) struct FakeProvider {
    state: Mutex<ProviderState>,
}

#[derive(Default)]
struct ProviderState {
    created: HashMap<Uuid, ProvisionedMailbox>,
    taken: Vec<String>,
    deleted: Vec<ProviderMailboxId>,
    sends: Vec<Uuid>,
    messages: Vec<MailMessage>,
    fail_delete: bool,
    fail_guardrail: bool,
    fail_reads: bool,
    /// The account's mailbox cap is full: every create is refused.
    mailbox_limit: bool,
    /// Lists this many messages a page; all of them when `None`.
    page_size: Option<usize>,
    /// Lists no mailbox: as if it were deleted at the provider.
    mailboxes_gone: bool,
    fail_lists: bool,
    /// Each send or reply takes the next of these, and fails with it, while any are left.
    send_errors: VecDeque<ProviderError>,
    /// Every mailbox the account holds, as an inventory lists them.
    inventory: Vec<ProviderMailbox>,
}

impl FakeProvider {
    fn lock(&self) -> std::sync::MutexGuard<'_, ProviderState> {
        self.state.lock().unwrap()
    }

    /// A provider whose account holds `inventory`.
    pub(crate) fn holding(inventory: Vec<ProviderMailbox>) -> Self {
        let provider = Self::default();
        provider.lock().inventory = inventory;
        provider
    }

    /// The mailboxes deleted so far.
    pub(crate) fn deleted(&self) -> Vec<ProviderMailboxId> {
        self.lock().deleted.clone()
    }
}

impl MailboxInventory for FakeProvider {
    async fn mailboxes(&self) -> Result<Vec<ProviderMailbox>, ProviderError> {
        Ok(self.lock().inventory.clone())
    }
}

impl MailProvider for FakeProvider {
    async fn create_mailbox(
        &self,
        request: &CreateMailbox,
    ) -> Result<ProvisionedMailbox, ProviderError> {
        let mut state = self.lock();
        if let Some(created) = state.created.get(&request.idempotency_key) {
            return Ok(created.clone());
        }
        if state.mailbox_limit {
            return Err(ProviderError::MailboxLimit);
        }
        let local_part = request.local_part.as_ref().unwrap().as_str().to_owned();
        if state.taken.contains(&local_part) {
            return Err(ProviderError::AddressTaken);
        }
        state.taken.push(local_part.clone());
        let created = ProvisionedMailbox {
            id: ProviderMailboxId(format!("inbox-{local_part}")),
            address: format!("{local_part}@example.net"),
        };
        state
            .created
            .insert(request.idempotency_key, created.clone());
        Ok(created)
    }

    async fn limit_sends_per_hour(
        &self,
        _: &ProviderMailboxId,
        _: u32,
    ) -> Result<(), ProviderError> {
        if self.lock().fail_guardrail {
            return Err(ProviderError::Unavailable);
        }
        Ok(())
    }

    async fn delete_mailbox(&self, mailbox: &ProviderMailboxId) -> Result<(), ProviderError> {
        let mut state = self.lock();
        if state.fail_delete {
            return Err(ProviderError::Unavailable);
        }
        state.deleted.push(mailbox.clone());
        Ok(())
    }

    async fn list_messages(
        &self,
        _: &ProviderMailboxId,
        page: &MessagePage,
    ) -> Result<MessageList, ProviderError> {
        let state = self.lock();
        if state.mailboxes_gone {
            return Err(ProviderError::NotFound);
        }
        if state.fail_lists {
            return Err(ProviderError::Unavailable);
        }
        let Some(page_size) = state.page_size else {
            return Ok(MessageList {
                messages: state.messages.clone(),
                next_cursor: None,
            });
        };
        let start: usize = page
            .cursor
            .as_deref()
            .map_or(0, |cursor| cursor.parse().unwrap());
        let end = (start + page_size).min(state.messages.len());
        Ok(MessageList {
            messages: state.messages[start..end].to_vec(),
            next_cursor: (end < state.messages.len()).then(|| end.to_string()),
        })
    }

    async fn read_message(
        &self,
        _: &ProviderMailboxId,
        message: &ProviderMessageId,
    ) -> Result<MailMessage, ProviderError> {
        if self.lock().fail_reads {
            return Err(ProviderError::Unavailable);
        }
        self.lock()
            .messages
            .iter()
            .find(|found| &found.id == message)
            .cloned()
            .ok_or(ProviderError::NotFound)
    }

    async fn send(
        &self,
        _: &ProviderMailboxId,
        _: &OutgoingMessage,
        idempotency_key: Uuid,
    ) -> Result<SentMessage, ProviderError> {
        let mut state = self.lock();
        if let Some(error) = state.send_errors.pop_front() {
            return Err(error);
        }
        state.sends.push(idempotency_key);
        Ok(SentMessage {
            id: ProviderMessageId(format!("sent-{idempotency_key}")),
            thread_id: None,
        })
    }

    async fn reply(
        &self,
        _: &ProviderMailboxId,
        _: &ProviderMessageId,
        _: &ReplyMessage,
        idempotency_key: Uuid,
    ) -> Result<SentMessage, ProviderError> {
        let mut state = self.lock();
        if let Some(error) = state.send_errors.pop_front() {
            return Err(error);
        }
        state.sends.push(idempotency_key);
        Ok(SentMessage {
            id: ProviderMessageId(format!("sent-{idempotency_key}")),
            thread_id: None,
        })
    }
}

/// Mailbox rows and send counts in memory.
#[derive(Default)]
struct FakeRepository {
    state: Mutex<RepositoryState>,
}

#[derive(Default)]
struct RepositoryState {
    mailboxes: HashMap<String, AgentMailbox>,
    sends: HashMap<String, Vec<(Uuid, DateTime<Utc>)>>,
    indexed: Vec<Stored>,
    walked: Vec<String>,
    /// Failed attempts to make a mailbox, by agent.
    attempts: HashMap<String, crate::domain::models::ProvisionAttempt>,
    /// Agents claimed for an attempt and not settled since.
    claimed: Vec<String>,
    /// Seated agent teammates, as the reconciler sees them.
    seated: Vec<String>,
    /// Mail each agent expects.
    expectations: HashMap<String, Vec<crate::domain::expectations::MailExpectation>>,
}

/// One row of the mailbox index.
#[derive(Clone)]
struct Stored {
    owner: String,
    mailbox: ProviderMailboxId,
    message: IndexedMessage,
    send_key: Option<Uuid>,
    reply_to: Option<ProviderMessageId>,
    attempts: u32,
    failure: Option<SendFailure>,
}

impl FakeRepository {
    fn lock(&self) -> std::sync::MutexGuard<'_, RepositoryState> {
        self.state.lock().unwrap()
    }

    /// Time passes: every counted send and every queued send's due time
    /// moves `by` into the past.
    fn rewind(&self, by: chrono::Duration) {
        let mut state = self.lock();
        for sends in state.sends.values_mut() {
            for (_, counted_at) in sends.iter_mut() {
                *counted_at -= by;
            }
        }
        for stored in &mut state.indexed {
            if let Some(send_at) = &mut stored.message.send_at {
                *send_at -= by;
            }
        }
    }

    /// The queued, sending and failed sends of the index.
    fn unsent(&self) -> Vec<Stored> {
        self.lock()
            .indexed
            .iter()
            .filter(|stored| stored.message.send_state != Some(SendState::Sent))
            .filter(|stored| stored.message.direction == MessageDirection::Outbound)
            .cloned()
            .collect()
    }
}

fn record_of(stored: &Stored) -> SendRecord {
    match stored.message.send_state.unwrap() {
        SendState::Sent => SendRecord::Outcome(SendOutcome::Sent(SentMessage {
            id: stored.message.message_id.clone(),
            thread_id: stored.message.thread_id.clone(),
        })),
        SendState::Queued | SendState::Sending => {
            SendRecord::Outcome(SendOutcome::Queued(QueuedSend {
                id: stored.message.message_id.clone(),
                send_at: stored.message.send_at.unwrap(),
            }))
        }
        SendState::Failed => SendRecord::Failed,
    }
}

/// When a window holding `counted` (oldest first) fits one more of `limit`.
fn fits_again_at(
    counted: &[DateTime<Utc>],
    limit: u32,
    window: chrono::Duration,
) -> Option<DateTime<Utc>> {
    let limit = usize::try_from(limit).unwrap();
    let leaving = counted.len().checked_sub(limit)?;
    Some(counted[leaving] + window)
}

/// An agent's counted sends in the day and the hour before `now`, oldest first.
fn windows(
    sends: &[(Uuid, DateTime<Utc>)],
    now: DateTime<Utc>,
) -> (Vec<DateTime<Utc>>, Vec<DateTime<Utc>>) {
    let mut day: Vec<DateTime<Utc>> = sends
        .iter()
        .map(|(_, counted_at)| *counted_at)
        .filter(|counted_at| *counted_at > now - chrono::Duration::hours(24))
        .collect();
    day.sort();
    let hour = day
        .iter()
        .copied()
        .filter(|counted_at| *counted_at > now - chrono::Duration::hours(1))
        .collect();
    (day, hour)
}

impl AgentMailboxRepository for FakeRepository {
    type Err = std::convert::Infallible;

    async fn reserve(
        &self,
        agent: &MacroUserIdStr<'_>,
        create_key: Uuid,
    ) -> Result<AgentMailbox, Self::Err> {
        let mut state = self.state.lock().unwrap();
        let mailbox = state
            .mailboxes
            .entry(agent.as_ref().to_owned())
            .or_insert_with(|| AgentMailbox {
                agent: agent.clone().into_owned(),
                create_key,
                provider: None,
                ready: false,
            });
        Ok(mailbox.clone())
    }

    async fn record_created(
        &self,
        agent: &MacroUserIdStr<'_>,
        create_key: Uuid,
        mailbox: &ProvisionedMailbox,
    ) -> Result<bool, Self::Err> {
        let mut state = self.state.lock().unwrap();
        match state.mailboxes.get_mut(agent.as_ref()) {
            Some(row) if row.create_key == create_key => {
                row.provider = Some(mailbox.clone());
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    async fn mark_ready(
        &self,
        agent: &MacroUserIdStr<'_>,
        create_key: Uuid,
    ) -> Result<bool, Self::Err> {
        let mut state = self.state.lock().unwrap();
        match state.mailboxes.get_mut(agent.as_ref()) {
            Some(row) if row.create_key == create_key && row.provider.is_some() => {
                row.ready = true;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    async fn mailbox(&self, agent: &MacroUserIdStr<'_>) -> Result<Option<AgentMailbox>, Self::Err> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .mailboxes
            .get(agent.as_ref())
            .cloned())
    }

    async fn delete_unchanged(
        &self,
        agent: &MacroUserIdStr<'_>,
        create_key: Uuid,
        provider_mailbox: Option<&ProviderMailboxId>,
    ) -> Result<bool, Self::Err> {
        let mut state = self.state.lock().unwrap();
        let unchanged = state.mailboxes.get(agent.as_ref()).is_some_and(|row| {
            row.create_key == create_key
                && row.provider.as_ref().map(|provisioned| &provisioned.id) == provider_mailbox
        });
        if unchanged {
            state.mailboxes.remove(agent.as_ref());
            state.sends.remove(agent.as_ref());
        }
        Ok(unchanged)
    }

    async fn claim_unwalked(&self, _: chrono::Duration) -> Result<Option<MailboxWalk>, Self::Err> {
        let state = self.state.lock().unwrap();
        let mut due: Vec<&AgentMailbox> = state
            .mailboxes
            .values()
            .filter(|mailbox| {
                mailbox.ready && !state.walked.contains(&mailbox.agent.as_ref().to_owned())
            })
            .collect();
        due.sort_by_key(|mailbox| mailbox.agent.as_ref().to_owned());
        Ok(due.first().and_then(|mailbox| {
            Some(MailboxWalk {
                agent: mailbox.agent.clone(),
                mailbox: mailbox.provider.as_ref()?.id.clone(),
            })
        }))
    }

    async fn record_walked(&self, walk: &MailboxWalk) -> Result<(), Self::Err> {
        self.state
            .lock()
            .unwrap()
            .walked
            .push(walk.agent.as_ref().to_owned());
        Ok(())
    }

    async fn wake_arrivals(
        &self,
        _: &MacroUserIdStr<'_>,
        _: Option<Uuid>,
        _: u8,
    ) -> Result<Vec<crate::domain::models::WakeArrival>, Self::Err> {
        Ok(Vec::new())
    }

    async fn index_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        mailbox: &ProviderMailboxId,
        message: &IndexedMessage,
        send_key: Option<Uuid>,
    ) -> Result<(), Self::Err> {
        let mut state = self.state.lock().unwrap();
        state
            .indexed
            .retain(|stored| stored.message.message_id != message.message_id);
        state.indexed.push(Stored {
            owner: agent.as_ref().to_owned(),
            mailbox: mailbox.clone(),
            message: message.clone(),
            send_key,
            reply_to: None,
            attempts: 0,
            failure: None,
        });
        Ok(())
    }

    async fn indexed_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        _: Option<&IndexCursor>,
        limit: u8,
    ) -> Result<Vec<IndexedMessage>, Self::Err> {
        let state = self.state.lock().unwrap();
        let mut messages: Vec<IndexedMessage> = state
            .indexed
            .iter()
            .filter(|stored| stored.owner == agent.as_ref())
            .map(|stored| IndexedMessage {
                text_body: None,
                ..stored.message.clone()
            })
            .collect();
        messages.sort_by(|a, b| (b.at, &b.message_id.0).cmp(&(a.at, &a.message_id.0)));
        messages.truncate(usize::from(limit));
        Ok(messages)
    }

    async fn indexed_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> Result<Option<IndexedMessage>, Self::Err> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .indexed
            .iter()
            .find(|stored| stored.owner == agent.as_ref() && &stored.message.message_id == message)
            .map(|stored| stored.message.clone()))
    }

    async fn claim_provisioning(
        &self,
        limit: u8,
        _: chrono::Duration,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        // Seated agents come from the directory the test seats them in.
        let mut state = self.state.lock().unwrap();
        let now = Utc::now();
        let due: Vec<String> = state
            .seated
            .iter()
            .filter(|agent| {
                !state
                    .mailboxes
                    .get(*agent)
                    .is_some_and(|mailbox| mailbox.ready)
            })
            .filter(|agent| {
                state
                    .attempts
                    .get(*agent)
                    .is_none_or(|attempt| attempt.retry_at <= now)
            })
            .filter(|agent| !state.claimed.contains(agent))
            .take(usize::from(limit))
            .cloned()
            .collect();
        state.claimed.extend(due.iter().cloned());
        Ok(due.iter().map(|agent| user(agent)).collect())
    }

    async fn record_provision_failure(
        &self,
        agent: &MacroUserIdStr<'_>,
        failure: ProvisionFailure,
    ) -> Result<(), Self::Err> {
        let mut state = self.state.lock().unwrap();
        state.claimed.retain(|claimed| claimed != agent.as_ref());
        let attempts = state
            .attempts
            .get(agent.as_ref())
            .map_or(1, |attempt| attempt.attempts + 1);
        state.attempts.insert(
            agent.as_ref().to_owned(),
            crate::domain::models::ProvisionAttempt {
                failure,
                attempts,
                retry_at: Utc::now() + chrono::Duration::seconds(30),
            },
        );
        Ok(())
    }

    async fn clear_provisioning(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Self::Err> {
        let mut state = self.state.lock().unwrap();
        state.claimed.retain(|claimed| claimed != agent.as_ref());
        state.attempts.remove(agent.as_ref());
        Ok(())
    }

    async fn provision_attempt(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<crate::domain::models::ProvisionAttempt>, Self::Err> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .attempts
            .get(agent.as_ref())
            .copied())
    }

    async fn unseated(&self, limit: u8) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        let state = self.state.lock().unwrap();
        Ok(state
            .mailboxes
            .keys()
            .filter(|agent| !state.seated.contains(*agent))
            .take(usize::from(limit))
            .map(|agent| user(agent))
            .collect())
    }

    async fn recorded_mailboxes(
        &self,
    ) -> Result<Vec<(ProviderMailboxId, MacroUserIdStr<'static>)>, Self::Err> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .mailboxes
            .iter()
            .filter_map(|(agent, mailbox)| {
                Some((mailbox.provider.as_ref()?.id.clone(), user(agent)))
            })
            .collect())
    }

    async fn reserve_send(
        &self,
        agent: &MacroUserIdStr<'_>,
        idempotency_key: Uuid,
        limits: SendLimits,
        now: DateTime<Utc>,
    ) -> Result<SendReservation, Self::Err> {
        let mut state = self.state.lock().unwrap();
        let sends = state.sends.entry(agent.as_ref().to_owned()).or_default();
        if sends.iter().any(|(key, _)| *key == idempotency_key) {
            return Ok(SendReservation::Proceed);
        }
        let (day, hour) = windows(sends, now);
        let retry_at = [
            fits_again_at(&hour, limits.per_hour, chrono::Duration::hours(1)),
            fits_again_at(&day, limits.per_day, chrono::Duration::hours(24)),
        ]
        .into_iter()
        .flatten()
        .max();
        if let Some(retry_at) = retry_at {
            return Ok(SendReservation::LimitReached { retry_at });
        }
        sends.push((idempotency_key, now));
        Ok(SendReservation::Proceed)
    }

    async fn send_by_key(
        &self,
        agent: &MacroUserIdStr<'_>,
        send_key: Uuid,
    ) -> Result<Option<SendRecord>, Self::Err> {
        Ok(self
            .lock()
            .indexed
            .iter()
            .find(|stored| stored.owner == agent.as_ref() && stored.send_key == Some(send_key))
            .map(record_of))
    }

    async fn queue_send(
        &self,
        agent: &MacroUserIdStr<'_>,
        mailbox: &ProviderMailboxId,
        entry: &QueueEntry,
        queue_limit: u32,
    ) -> Result<Option<SendRecord>, Self::Err> {
        let mut state = self.lock();
        let mine = |stored: &&Stored| stored.owner == agent.as_ref();
        if let Some(existing) = state
            .indexed
            .iter()
            .filter(mine)
            .find(|stored| stored.send_key == Some(entry.send_key))
        {
            return Ok(Some(record_of(existing)));
        }
        let queued = state
            .indexed
            .iter()
            .filter(mine)
            .filter(|stored| {
                matches!(
                    stored.message.send_state,
                    Some(SendState::Queued | SendState::Sending)
                )
            })
            .count();
        if queued >= usize::try_from(queue_limit).unwrap() {
            return Ok(None);
        }
        let stored = Stored {
            owner: agent.as_ref().to_owned(),
            mailbox: mailbox.clone(),
            message: entry.message.clone(),
            send_key: Some(entry.send_key),
            reply_to: entry.reply_to.clone(),
            attempts: 0,
            failure: None,
        };
        let record = record_of(&stored);
        state.indexed.push(stored);
        Ok(Some(record))
    }

    async fn claim_due_sends(
        &self,
        limit: u16,
        lease: chrono::Duration,
    ) -> Result<Vec<DueSend>, Self::Err> {
        let now = Utc::now();
        let mut state = self.lock();
        let mut claimed = Vec::new();
        for stored in &mut state.indexed {
            let due = matches!(
                stored.message.send_state,
                Some(SendState::Queued | SendState::Sending)
            ) && stored.message.send_at.is_some_and(|send_at| send_at <= now);
            if !due || claimed.len() == usize::from(limit) {
                continue;
            }
            stored.message.send_state = Some(SendState::Sending);
            stored.message.send_at = Some(now + lease);
            let text_body = stored.message.text_body.clone().unwrap();
            let message = match &stored.reply_to {
                Some(reply_to) => QueuedMessage::Reply {
                    message: reply_to.clone(),
                    reply: ReplyMessage { text_body },
                },
                None => QueuedMessage::New(OutgoingMessage {
                    to: stored.message.to.clone(),
                    cc: stored.message.cc.clone(),
                    subject: stored.message.subject.clone(),
                    text_body,
                }),
            };
            claimed.push(DueSend {
                agent: user(&stored.owner),
                mailbox: stored.mailbox.clone(),
                id: stored.message.message_id.clone(),
                send_key: stored.send_key.unwrap(),
                attempts: stored.attempts,
                message,
            });
        }
        Ok(claimed)
    }

    async fn mark_queued_sent(
        &self,
        due: &DueSend,
        sent: &SentMessage,
        sent_at: DateTime<Utc>,
    ) -> Result<bool, Self::Err> {
        let mut state = self.lock();
        let Some(stored) = state.indexed.iter_mut().find(|stored| {
            stored.message.message_id == due.id
                && stored.message.send_state == Some(SendState::Sending)
        }) else {
            return Ok(false);
        };
        stored.message.message_id = sent.id.clone();
        stored.message.at = sent_at;
        stored.message.send_state = Some(SendState::Sent);
        stored.message.send_at = None;
        Ok(true)
    }

    async fn reschedule_queued(
        &self,
        due: &DueSend,
        send_at: DateTime<Utc>,
        attempts: u32,
    ) -> Result<(), Self::Err> {
        let mut state = self.lock();
        let stored = state
            .indexed
            .iter_mut()
            .find(|stored| stored.message.message_id == due.id)
            .unwrap();
        stored.message.send_state = Some(SendState::Queued);
        stored.message.send_at = Some(send_at);
        stored.attempts = attempts;
        Ok(())
    }

    async fn fail_queued(&self, due: &DueSend, failure: SendFailure) -> Result<(), Self::Err> {
        let mut state = self.lock();
        let stored = state
            .indexed
            .iter_mut()
            .find(|stored| stored.message.message_id == due.id)
            .unwrap();
        stored.message.send_state = Some(SendState::Failed);
        stored.message.send_at = None;
        stored.failure = Some(failure);
        Ok(())
    }

    async fn cancel_queued(
        &self,
        agent: &MacroUserIdStr<'_>,
        queued: &ProviderMessageId,
    ) -> Result<CancelQueued, Self::Err> {
        let mut state = self.lock();
        let found = state.indexed.iter().position(|stored| {
            stored.owner == agent.as_ref() && &stored.message.message_id == queued
        });
        let Some(found) = found else {
            return Ok(CancelQueued::NotQueued);
        };
        match state.indexed[found].message.send_state {
            Some(SendState::Queued) => {
                state.indexed.remove(found);
                Ok(CancelQueued::Cancelled)
            }
            Some(SendState::Sending) => Ok(CancelQueued::InProgress),
            Some(SendState::Sent | SendState::Failed) | None => Ok(CancelQueued::NotQueued),
        }
    }

    async fn expect_mail(
        &self,
        agent: &MacroUserIdStr<'_>,
        expectation: &crate::domain::expectations::MailExpectation,
        max_open: u32,
    ) -> Result<Option<DateTime<Utc>>, Self::Err> {
        let mut state = self.lock();
        let held = state
            .expectations
            .entry(agent.as_ref().to_owned())
            .or_default();
        let now = Utc::now();
        held.retain(|open| open.until > now);
        let others = held
            .iter()
            .filter(|open| open.from_domain != expectation.from_domain)
            .count();
        if others >= usize::try_from(max_open).unwrap() {
            return Ok(None);
        }
        match held
            .iter_mut()
            .find(|open| open.from_domain == expectation.from_domain)
        {
            Some(open) => {
                open.until = open.until.max(expectation.until);
                Ok(Some(open.until))
            }
            None => {
                held.push(expectation.clone());
                Ok(Some(expectation.until))
            }
        }
    }

    async fn send_caps(
        &self,
        agent: &MacroUserIdStr<'_>,
        limits: SendLimits,
        queue_limit: u32,
        now: DateTime<Utc>,
    ) -> Result<SendCaps, Self::Err> {
        let state = self.lock();
        let sends = state.sends.get(agent.as_ref()).cloned().unwrap_or_default();
        let (day, hour) = windows(&sends, now);
        let queued = state
            .indexed
            .iter()
            .filter(|stored| {
                stored.owner == agent.as_ref()
                    && matches!(
                        stored.message.send_state,
                        Some(SendState::Queued | SendState::Sending)
                    )
            })
            .count();
        Ok(SendCaps {
            hour: crate::domain::models::CapUse {
                used: u32::try_from(hour.len()).unwrap(),
                limit: limits.per_hour,
                resets_at: hour.first().map(|at| *at + chrono::Duration::hours(1)),
            },
            day: crate::domain::models::CapUse {
                used: u32::try_from(day.len()).unwrap(),
                limit: limits.per_day,
                resets_at: day.first().map(|at| *at + chrono::Duration::hours(24)),
            },
            queued: QueueUse {
                count: u32::try_from(queued).unwrap(),
                limit: queue_limit,
            },
        })
    }
}

/// Agents by account id and name.
struct FakeDirectory(HashMap<String, String>);

impl AgentDirectory for FakeDirectory {
    type Err = std::convert::Infallible;

    async fn agent_name(&self, user: &MacroUserIdStr<'_>) -> Result<Option<String>, Self::Err> {
        Ok(self.0.get(user.as_ref()).cloned())
    }
}

/// Agent teammates on or off for every agent.
struct FakeRollout(bool);

impl TeammatesRollout for FakeRollout {
    async fn enabled(&self, _agent: &MacroUserIdStr<'_>) -> bool {
        self.0
    }
}

/// Every change hint, as the agent and its message ids.
#[derive(Default)]
struct FakeChanges(Mutex<Vec<(String, Vec<String>)>>);

impl MailChanges for FakeChanges {
    fn changed(&self, agent: &MacroUserIdStr<'_>, messages: &[ProviderMessageId]) {
        self.0.lock().unwrap().push((
            agent.as_ref().to_owned(),
            messages.iter().map(|message| message.0.clone()).collect(),
        ));
    }
}

impl FakeChanges {
    /// The hints so far, forgotten once read.
    fn take(&self) -> Vec<(String, Vec<String>)> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

type Service =
    AgentMailboxService<FakeRepository, FakeProvider, FakeDirectory, FakeRollout, FakeChanges>;

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn service() -> Service {
    service_with(FakeRollout(true))
}

fn service_with(rollout: FakeRollout) -> Service {
    AgentMailboxService::new(
        FakeRepository::default(),
        FakeProvider::default(),
        FakeDirectory(HashMap::from([
            (
                "macro|ada@agents.macro.invalid".to_owned(),
                "Ada Lovelace".to_owned(),
            ),
            (
                "macro|ben@agents.macro.invalid".to_owned(),
                "Ada Lovelace".to_owned(),
            ),
            (
                "macro|root@agents.macro.invalid".to_owned(),
                "Root".to_owned(),
            ),
        ])),
        rollout,
        FakeChanges::default(),
        VendorMode::Fake,
    )
}

fn message() -> OutgoingMessage {
    OutgoingMessage {
        to: vec!["someone@example.com".to_owned()],
        cc: vec![],
        subject: "Hello".to_owned(),
        text_body: "Body".to_owned(),
    }
}

#[tokio::test]
async fn an_agent_gets_a_mailbox_named_after_it_on_first_use_and_keeps_it() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");

    let first = service.address(&ada).await.unwrap();
    let second = service.address(&ada).await.unwrap();

    assert_eq!(
        first,
        MailboxAddress {
            address: "ada-lovelace@example.net".to_owned(),
            vendor_mode: VendorMode::Fake,
        }
    );
    assert_eq!(second, first);
    assert_eq!(service.provider.lock().created.len(), 1);
}

#[tokio::test]
async fn a_taken_address_gets_a_suffix_and_a_role_name_never_goes_out_as_is() {
    let service = service();

    service
        .address(&user("macro|ada@agents.macro.invalid"))
        .await
        .unwrap();
    let ben = service
        .address(&user("macro|ben@agents.macro.invalid"))
        .await
        .unwrap();
    let root = service
        .address(&user("macro|root@agents.macro.invalid"))
        .await
        .unwrap();

    assert!(
        lazy_regex::regex_is_match!(r"\Aada-lovelace-[0-9a-f]{6}@example\.net\z", &ben.address),
        "{}",
        ben.address
    );
    assert!(
        lazy_regex::regex_is_match!(r"\Aroot-[0-9a-f]{6}@example\.net\z", &root.address),
        "{}",
        root.address
    );
}

#[tokio::test]
async fn only_an_agent_account_gets_a_mailbox() {
    let service = service();

    let human = service.address(&user("macro|person@example.com")).await;

    assert!(matches!(human, Err(AgentMailboxError::NotAnAgent)));
    assert!(service.provider.lock().created.is_empty());
}

#[tokio::test]
async fn an_agent_whose_teammates_rollout_is_off_gets_no_mailbox() {
    let service = service_with(FakeRollout(false));
    let ada = user("macro|ada@agents.macro.invalid");

    assert!(matches!(
        service.address(&ada).await,
        Err(AgentMailboxError::NotAnAgent)
    ));
    assert!(matches!(
        service.send(&ada, Uuid::from_u128(1), message()).await,
        Err(AgentMailboxError::NotAnAgent)
    ));
    assert!(service.provider.lock().created.is_empty());
}

#[tokio::test]
async fn a_retried_send_counts_once_and_reuses_the_provider_key() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    let key = Uuid::from_u128(1);

    let first = service.send(&ada, key, message()).await.unwrap();
    let retried = service.send(&ada, key, message()).await.unwrap();

    let sends = service.provider.lock().sends.clone();
    assert_eq!(retried, first, "a retry answers the send already made");
    assert_eq!(sends.len(), 1);
    assert_ne!(
        sends[0], key,
        "the caller's key never reaches the provider raw"
    );
    assert_eq!(
        service.repository.state.lock().unwrap().sends[ada.as_ref()].len(),
        1
    );
}

#[tokio::test]
async fn a_reply_to_a_message_from_another_mailbox_is_not_found() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    service.provider.lock().messages.push(MailMessage {
        id: ProviderMessageId("msg-1".to_owned()),
        mailbox: ProviderMailboxId("inbox-someone-else".to_owned()),
        thread_id: None,
        direction: MessageDirection::Inbound,
        from: "x@example.com".to_owned(),
        to: vec![],
        cc: vec![],
        subject: "Hi".to_owned(),
        text_body: Some("Hi".to_owned()),
        html_body: None,
        created_at: None,
        injection_risk: InjectionRisk::None,
        headers: BTreeMap::new(),
        attachment_count: 0,
    });

    let listed = service
        .list_messages(&ada, MessagePage::default())
        .await
        .unwrap();
    let reply = service
        .reply(
            &ada,
            &ProviderMessageId("msg-1".to_owned()),
            Uuid::from_u128(1),
            ReplyMessage {
                text_body: "Hello".to_owned(),
            },
        )
        .await;

    assert!(listed.messages.is_empty());
    assert!(matches!(reply, Err(AgentMailboxError::NotFound)));
    assert!(service.provider.lock().sends.is_empty());
}

/// The team admins' read-only views never make a mailbox, and once the agent
/// has one they see only what is in it.
#[tokio::test]
async fn the_read_only_views_never_make_a_mailbox() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    let message_id = ProviderMessageId("msg-1".to_owned());

    let address = service.existing_address(&ada).await.unwrap();
    let page = service
        .existing_messages(&ada, MessagePage::default())
        .await
        .unwrap();
    let message = service.existing_message(&ada, &message_id).await;

    assert_eq!(address, None);
    assert!(page.messages.is_empty());
    assert!(matches!(message, Err(AgentMailboxError::NotFound)));
    assert!(service.provider.lock().created.is_empty());
    assert!(
        service
            .repository
            .state
            .lock()
            .unwrap()
            .mailboxes
            .is_empty()
    );

    let made = service.address(&ada).await.unwrap();
    service.provider.lock().messages.extend([
        MailMessage {
            id: message_id.clone(),
            mailbox: ProviderMailboxId("inbox-ada-lovelace".to_owned()),
            thread_id: None,
            direction: MessageDirection::Inbound,
            from: "x@example.com".to_owned(),
            to: vec![],
            cc: vec![],
            subject: "Hi".to_owned(),
            text_body: Some("Hi".to_owned()),
            html_body: None,
            created_at: None,
            injection_risk: InjectionRisk::None,
            headers: BTreeMap::new(),
            attachment_count: 0,
        },
        MailMessage {
            id: ProviderMessageId("msg-2".to_owned()),
            mailbox: ProviderMailboxId("inbox-someone-else".to_owned()),
            thread_id: None,
            direction: MessageDirection::Inbound,
            from: "x@example.com".to_owned(),
            to: vec![],
            cc: vec![],
            subject: "Not Ada's".to_owned(),
            text_body: None,
            html_body: None,
            created_at: None,
            injection_risk: InjectionRisk::None,
            headers: BTreeMap::new(),
            attachment_count: 0,
        },
    ]);

    assert_eq!(service.existing_address(&ada).await.unwrap(), Some(made));
    let page = service
        .existing_messages(&ada, MessagePage::default())
        .await
        .unwrap();
    assert_eq!(page.messages.len(), 1);
    assert_eq!(page.messages[0].id, message_id);
    assert!(matches!(
        service
            .existing_message(&ada, &ProviderMessageId("msg-2".to_owned()))
            .await,
        Err(AgentMailboxError::NotFound)
    ));
}

#[tokio::test]
async fn sent_mail_and_a_reply_are_indexed_as_sent_and_listed_newest_first() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    service.provider.lock().messages.push(MailMessage {
        id: ProviderMessageId("msg-1".to_owned()),
        mailbox: ProviderMailboxId("inbox-ada-lovelace".to_owned()),
        thread_id: Some("thread-1".to_owned()),
        direction: MessageDirection::Inbound,
        from: "grace@example.com".to_owned(),
        to: vec!["ada-lovelace@example.net".to_owned()],
        cc: vec![],
        subject: "Lunch?".to_owned(),
        text_body: Some("Lunch?".to_owned()),
        html_body: None,
        created_at: None,
        injection_risk: InjectionRisk::None,
        headers: BTreeMap::new(),
        attachment_count: 0,
    });

    let SendOutcome::Sent(sent) = service
        .send(
            &ada,
            Uuid::from_u128(1),
            OutgoingMessage {
                to: vec!["someone@example.com".to_owned()],
                cc: vec!["copy@example.com".to_owned()],
                subject: "Hello".to_owned(),
                text_body: "\n  First line of the body  \nSecond line".to_owned(),
            },
        )
        .await
        .unwrap()
    else {
        panic!("not sent");
    };
    let SendOutcome::Sent(replied) = service
        .reply(
            &ada,
            &ProviderMessageId("msg-1".to_owned()),
            Uuid::from_u128(2),
            ReplyMessage {
                text_body: "Yes".to_owned(),
            },
        )
        .await
        .unwrap()
    else {
        panic!("not sent");
    };
    let page = service.indexed_messages(&ada, None).await.unwrap();
    let opened = service.indexed_message(&ada, &sent.id).await.unwrap();

    assert_eq!(
        service.changes.take(),
        vec![
            (ada.as_ref().to_owned(), vec![sent.id.0.clone()]),
            (ada.as_ref().to_owned(), vec![replied.id.0.clone()]),
        ],
        "each send is one hint; opening a message with its body is none"
    );

    let listed: Vec<_> = page
        .messages
        .iter()
        .map(|message| {
            (
                message.message_id.0.as_str(),
                message.direction,
                message.from.as_str(),
                message.to.clone(),
                message.cc.clone(),
                message.subject.as_str(),
                message.preview.as_str(),
                message.thread_id.as_deref(),
                message.text_body.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        vec![
            (
                replied.id.0.as_str(),
                MessageDirection::Outbound,
                "ada-lovelace@example.net",
                vec!["grace@example.com".to_owned()],
                vec![],
                "Re: Lunch?",
                "Yes",
                Some("thread-1"),
                None,
            ),
            (
                sent.id.0.as_str(),
                MessageDirection::Outbound,
                "ada-lovelace@example.net",
                vec!["someone@example.com".to_owned()],
                vec!["copy@example.com".to_owned()],
                "Hello",
                "First line of the body",
                None,
                None,
            ),
        ]
    );
    assert_eq!(page.next, None);
    assert_eq!(
        opened.text_body.as_deref(),
        Some("\n  First line of the body  \nSecond line")
    );
}

#[tokio::test]
async fn a_mailbox_is_walked_once_and_indexes_only_its_own_mail() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    let listed = |id: &str, mailbox: &str| MailMessage {
        id: ProviderMessageId(id.to_owned()),
        mailbox: ProviderMailboxId(mailbox.to_owned()),
        thread_id: None,
        direction: MessageDirection::Inbound,
        from: "grace@example.com".to_owned(),
        to: vec!["ada-lovelace@example.net".to_owned()],
        cc: vec![],
        subject: "Old news".to_owned(),
        text_body: Some("From before the webhook".to_owned()),
        html_body: None,
        created_at: Some("2026-11-01T09:00:00Z".parse().unwrap()),
        injection_risk: InjectionRisk::Low,
        headers: BTreeMap::new(),
        attachment_count: 0,
    };

    service.provider.lock().messages = vec![
        listed("old-1", "inbox-ada-lovelace"),
        listed("stray-1", "inbox-someone-else"),
    ];

    let walked = service.walk_next().await.unwrap();
    let again = service.walk_next().await.unwrap();
    let page = service.indexed_messages(&ada, None).await.unwrap();
    let stray = service
        .indexed_message(&ada, &ProviderMessageId("stray-1".to_owned()))
        .await;

    assert_eq!(
        page.messages,
        vec![IndexedMessage {
            message_id: ProviderMessageId("old-1".to_owned()),
            thread_id: None,
            direction: MessageDirection::Inbound,
            from: "grace@example.com".to_owned(),
            to: vec!["ada-lovelace@example.net".to_owned()],
            cc: vec![],
            subject: "Old news".to_owned(),
            preview: "From before the webhook".to_owned(),
            text_body: None,
            at: "2026-11-01T09:00:00Z".parse().unwrap(),
            injection_risk: InjectionRisk::Low,
            send_state: None,
            send_at: None,
        }]
    );
    assert!(matches!(stray, Err(AgentMailboxError::NotFound)));
    assert_eq!(
        service.changes.take(),
        vec![(ada.as_ref().to_owned(), vec!["old-1".to_owned()])],
        "a page of the walk is one hint, without the stray"
    );
    assert_eq!(walked, WalkRound::Walked(WalkOutcome::Walked));
    assert_eq!(
        again,
        WalkRound::NothingDue,
        "a walked mailbox is not walked again"
    );
}

#[tokio::test]
async fn a_walked_message_gets_its_body_from_the_provider_on_first_open_and_keeps_it() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    let listed = MailMessage {
        id: ProviderMessageId("old-1".to_owned()),
        mailbox: ProviderMailboxId("inbox-ada-lovelace".to_owned()),
        thread_id: None,
        direction: MessageDirection::Inbound,
        from: "grace@example.com".to_owned(),
        to: vec!["ada-lovelace@example.net".to_owned()],
        cc: vec![],
        subject: "Old news".to_owned(),
        text_body: None,
        html_body: None,
        created_at: Some("2026-11-01T09:00:00Z".parse().unwrap()),
        injection_risk: InjectionRisk::Low,
        headers: BTreeMap::new(),
        attachment_count: 0,
    };
    service.provider.lock().messages.push(listed.clone());
    service.walk_next().await.unwrap();
    service.provider.lock().messages = vec![MailMessage {
        text_body: Some("\nThe body, read on open\nMore".to_owned()),
        ..listed
    }];

    let first = service
        .indexed_message(&ada, &ProviderMessageId("old-1".to_owned()))
        .await
        .unwrap();
    service.provider.lock().messages.clear();
    let second = service
        .indexed_message(&ada, &ProviderMessageId("old-1".to_owned()))
        .await
        .unwrap();

    assert_eq!(
        first.text_body.as_deref(),
        Some("\nThe body, read on open\nMore")
    );
    assert_eq!(first.preview, "The body, read on open");
    assert_eq!(second, first, "the second open is local");
}

#[tokio::test]
async fn opening_a_body_less_message_while_the_provider_is_down_is_unavailable() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    service.provider.lock().messages = vec![MailMessage {
        id: ProviderMessageId("old-1".to_owned()),
        mailbox: ProviderMailboxId("inbox-ada-lovelace".to_owned()),
        thread_id: None,
        direction: MessageDirection::Inbound,
        from: "grace@example.com".to_owned(),
        to: vec![],
        cc: vec![],
        subject: "Old news".to_owned(),
        text_body: None,
        html_body: None,
        created_at: Some("2026-11-01T09:00:00Z".parse().unwrap()),
        injection_risk: InjectionRisk::Low,
        headers: BTreeMap::new(),
        attachment_count: 0,
    }];
    service.walk_next().await.unwrap();
    service.provider.lock().fail_reads = true;

    let opened = service
        .indexed_message(&ada, &ProviderMessageId("old-1".to_owned()))
        .await;

    assert!(matches!(opened, Err(AgentMailboxError::Unavailable)));
}

fn old_mail(count: usize) -> Vec<MailMessage> {
    (0..count)
        .map(|number| MailMessage {
            id: ProviderMessageId(format!("old-{number}")),
            mailbox: ProviderMailboxId("inbox-ada-lovelace".to_owned()),
            thread_id: None,
            direction: MessageDirection::Inbound,
            from: "grace@example.com".to_owned(),
            to: vec![],
            cc: vec![],
            subject: "Old news".to_owned(),
            text_body: None,
            html_body: None,
            created_at: Some("2026-11-01T09:00:00Z".parse().unwrap()),
            injection_risk: InjectionRisk::None,
            headers: BTreeMap::new(),
            attachment_count: 0,
        })
        .collect()
}

async fn indexed_count(service: &Service, agent: &MacroUserIdStr<'_>) -> usize {
    service
        .repository
        .state
        .lock()
        .unwrap()
        .indexed
        .iter()
        .filter(|stored| stored.owner == agent.as_ref())
        .count()
}

#[tokio::test]
async fn a_walk_reads_every_page_of_the_listing() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    {
        let mut provider = service.provider.lock();
        provider.messages = old_mail(5);
        provider.page_size = Some(2);
    }

    let walked = service.walk_next().await.unwrap();

    assert_eq!(walked, WalkRound::Walked(WalkOutcome::Walked));
    assert_eq!(indexed_count(&service, &ada).await, 5);
}

#[tokio::test]
async fn a_walk_stops_at_its_page_limit_and_still_marks_the_mailbox_walked() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    {
        let mut provider = service.provider.lock();
        provider.messages = old_mail(usize::from(WALK_PAGES) + 1);
        provider.page_size = Some(1);
    }

    let walked = service.walk_next().await.unwrap();
    let again = service.walk_next().await.unwrap();

    assert_eq!(walked, WalkRound::Walked(WalkOutcome::CutShort));
    assert_eq!(indexed_count(&service, &ada).await, usize::from(WALK_PAGES));
    assert_eq!(again, WalkRound::NothingDue);
}

#[tokio::test]
async fn a_mailbox_gone_at_the_provider_is_marked_walked() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    service.provider.lock().mailboxes_gone = true;

    let gone = service.walk_next().await.unwrap();
    let again = service.walk_next().await.unwrap();

    assert_eq!(gone, WalkRound::Walked(WalkOutcome::MailboxGone));
    assert_eq!(again, WalkRound::NothingDue);
}

#[tokio::test]
async fn a_failed_walk_leaves_the_mailbox_to_walk_again() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    service.provider.lock().fail_lists = true;

    let failed = service.walk_next().await.unwrap();
    service.provider.lock().fail_lists = false;
    let retried = service.walk_next().await.unwrap();

    assert_eq!(failed, WalkRound::Walked(WalkOutcome::Failed));
    assert_eq!(retried, WalkRound::Walked(WalkOutcome::Walked));
}

#[test]
fn a_reply_subject_is_prefixed_once() {
    assert_eq!(reply_subject("Lunch?"), "Re: Lunch?");
    assert_eq!(reply_subject("RE: Lunch?"), "RE: Lunch?");
    assert_eq!(reply_subject(""), "Re: ");
}

#[tokio::test]
async fn release_deletes_the_provider_mailbox_then_the_row_and_a_new_one_is_fresh() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    let first_key = service.repository.state.lock().unwrap().mailboxes[ada.as_ref()].create_key;

    service.release(&ada).await.unwrap();
    service.release(&ada).await.unwrap();
    service.provider.lock().taken.clear();
    service.address(&ada).await.unwrap();

    assert_eq!(
        service.provider.lock().deleted,
        vec![ProviderMailboxId("inbox-ada-lovelace".to_owned())]
    );
    let second_key = service.repository.state.lock().unwrap().mailboxes[ada.as_ref()].create_key;
    assert_ne!(first_key, second_key);
}

#[tokio::test]
async fn a_failed_provider_delete_keeps_the_row_for_a_retry() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    service.provider.lock().fail_delete = true;

    let failed = service.release(&ada).await;
    service.provider.lock().fail_delete = false;
    service.release(&ada).await.unwrap();

    assert!(matches!(failed, Err(AgentMailboxError::Unavailable)));
    assert_eq!(service.provider.lock().deleted.len(), 1);
    assert!(
        service
            .repository
            .state
            .lock()
            .unwrap()
            .mailboxes
            .is_empty()
    );
}

#[tokio::test]
async fn a_mailbox_whose_cap_failed_is_finished_by_the_next_call_or_deleted_by_a_release() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    let ben = user("macro|ben@agents.macro.invalid");
    service.provider.lock().fail_guardrail = true;

    let ada_failed = service.address(&ada).await;
    let ben_failed = service.address(&ben).await;
    service.provider.lock().fail_guardrail = false;
    let ada_retried = service.address(&ada).await.unwrap();
    service.release(&ben).await.unwrap();

    assert!(matches!(ada_failed, Err(AgentMailboxError::Unavailable)));
    assert!(matches!(ben_failed, Err(AgentMailboxError::Unavailable)));
    assert_eq!(ada_retried.address, "ada-lovelace@example.net");
    assert_eq!(service.provider.lock().created.len(), 2);
    assert_eq!(service.provider.lock().deleted.len(), 1);
}

#[test]
fn a_display_name_is_shown_only_when_it_is_safe() {
    assert_eq!(
        display_name("Ada Lovelace"),
        Some("Ada Lovelace".to_owned())
    );
    assert_eq!(display_name("Macro Support"), None);
    assert_eq!(display_name("Ada-Admin"), None);
    assert_eq!(
        display_name("Ada-Lovelace"),
        Some("Ada-Lovelace".to_owned())
    );
    assert_eq!(display_name("ＡＤＭＩＮ"), None);
    assert_eq!(display_name("Ada <ada@example.com>"), None);
}

fn seat(service: &Service, agent: &str) {
    service
        .repository
        .state
        .lock()
        .unwrap()
        .seated
        .push(agent.to_owned());
}

#[tokio::test]
async fn the_reconciler_makes_a_seated_agents_mailbox_and_its_setup_is_ready() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    seat(&service, ada.as_ref());

    let pending = service.setup(&ada).await.unwrap();
    let round = service.reconcile().await.unwrap();
    let again = service.reconcile().await.unwrap();
    let ready = service.setup(&ada).await.unwrap();

    assert_eq!(pending, MailboxSetup::Pending);
    assert_eq!(
        round,
        Reconciled {
            provisioned: 1,
            ..Reconciled::default()
        }
    );
    assert_eq!(again, Reconciled::default(), "a made mailbox is left alone");
    assert_eq!(
        ready,
        MailboxSetup::Ready {
            address: "ada-lovelace@example.net".to_owned()
        }
    );
}

#[tokio::test]
async fn a_full_mailbox_cap_is_shown_and_retried_until_a_slot_frees() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    seat(&service, ada.as_ref());
    service.provider.lock().mailbox_limit = true;

    let invited = service.provision(&ada).await;
    let not_due = service.reconcile().await.unwrap();
    let failed = service.setup(&ada).await.unwrap();
    service.provider.lock().mailbox_limit = false;
    service
        .repository
        .state
        .lock()
        .unwrap()
        .attempts
        .get_mut(ada.as_ref())
        .unwrap()
        .retry_at = Utc::now();
    let retried = service.reconcile().await.unwrap();

    assert!(matches!(invited, Err(AgentMailboxError::MailboxLimit)));
    assert_eq!(not_due, Reconciled::default(), "the retry waits its turn");
    let MailboxSetup::Failed {
        reason, attempts, ..
    } = failed
    else {
        panic!("not shown as failed: {failed:?}");
    };
    assert_eq!((reason, attempts), (ProvisionFailure::MailboxLimit, 1));
    assert_eq!(retried.provisioned, 1);
    assert!(matches!(
        service.setup(&ada).await.unwrap(),
        MailboxSetup::Ready { .. }
    ));
}

#[tokio::test]
async fn the_reconciler_releases_the_mailbox_of_an_agent_no_longer_seated() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();

    let round = service.reconcile().await.unwrap();

    assert_eq!(
        round,
        Reconciled {
            released: 1,
            ..Reconciled::default()
        }
    );
    assert_eq!(
        service.provider.lock().deleted,
        vec![ProviderMailboxId("inbox-ada-lovelace".to_owned())]
    );
    assert!(
        service
            .repository
            .state
            .lock()
            .unwrap()
            .mailboxes
            .is_empty()
    );
}

#[tokio::test]
async fn a_failed_release_is_retried_by_the_next_round() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    service.provider.lock().fail_delete = true;

    let failed = service.reconcile().await.unwrap();
    service.provider.lock().fail_delete = false;
    let retried = service.reconcile().await.unwrap();

    assert_eq!(failed.release_failed, 1);
    assert_eq!(retried.released, 1);
}

#[tokio::test]
async fn an_expectation_is_cut_to_an_hour_never_shortened_and_capped() {
    use crate::domain::expectations::{MAX_EXPECTATION, MAX_OPEN_EXPECTATIONS};
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    let now = Utc::now();

    let far = service
        .expect(&ada, "www.Example.com", now + chrono::Duration::days(2))
        .await
        .unwrap();
    let shorter = service
        .expect(&ada, "example.com", now + chrono::Duration::minutes(5))
        .await
        .unwrap();
    let past = service
        .expect(&ada, "example.com", now - chrono::Duration::minutes(1))
        .await;
    let not_a_domain = service
        .expect(&ada, "localhost", now + chrono::Duration::minutes(5))
        .await;
    for index in 1..MAX_OPEN_EXPECTATIONS {
        service
            .expect(
                &ada,
                &format!("site-{index}.example.org"),
                now + chrono::Duration::minutes(5),
            )
            .await
            .unwrap();
    }
    let one_too_many = service
        .expect(
            &ada,
            "one-more.example.org",
            now + chrono::Duration::minutes(5),
        )
        .await;
    let human = service
        .expect(
            &user("macro|person@example.com"),
            "example.com",
            now + chrono::Duration::minutes(5),
        )
        .await;

    assert_eq!(far.from_domain.as_str(), "example.com");
    assert!(far.until <= Utc::now() + MAX_EXPECTATION);
    assert!(far.until > now + MAX_EXPECTATION - chrono::Duration::minutes(1));
    assert_eq!(shorter.until, far.until, "a repeat never shortens the wait");
    assert!(matches!(past, Err(AgentMailboxError::Invalid(_))));
    assert!(matches!(not_a_domain, Err(AgentMailboxError::Invalid(_))));
    assert!(matches!(
        one_too_many,
        Err(AgentMailboxError::TooManyExpectations)
    ));
    assert!(matches!(human, Err(AgentMailboxError::NotAnAgent)));
}

/// Sign-up verification mail is often sent as HTML only, its text part
/// missing or empty: the agent reads its HTML's text, code included, and
/// never the HTML.
#[tokio::test]
async fn an_html_only_verification_mail_reads_as_text_with_its_code() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    service.provider.lock().messages.push(MailMessage {
        id: ProviderMessageId("verify-1".to_owned()),
        mailbox: ProviderMailboxId("inbox-ada-lovelace".to_owned()),
        thread_id: None,
        direction: MessageDirection::Inbound,
        from: "noreply@example.com".to_owned(),
        to: vec!["ada-lovelace@example.net".to_owned()],
        cc: vec![],
        subject: "Your verification code".to_owned(),
        // Shaped like a real sign-up verification email: the provider gives
        // its text part as empty, and its HTML centers nested tables with
        // the code in a paragraph of its own.
        text_body: Some(String::new()),
        html_body: Some(include_str!("test/verification_mail.html").to_owned()),
        created_at: Some("2026-12-04T09:00:00Z".parse().unwrap()),
        injection_risk: InjectionRisk::None,
        headers: BTreeMap::new(),
        attachment_count: 0,
    });

    let read = service
        .read_message(&ada, &ProviderMessageId("verify-1".to_owned()))
        .await
        .unwrap();

    let text = read.text_body.unwrap();
    assert!(
        text.contains("Enter this temporary verification code"),
        "{text}"
    );
    assert!(text.lines().any(|line| line.trim() == "482913"), "{text}");
    assert!(!text.contains('<'), "no markup reaches the agent: {text}");
}

/// A text part is kept as it is, even when the mail has HTML too.
#[tokio::test]
async fn a_mail_with_a_text_part_reads_as_that_text() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    service.provider.lock().messages.push(MailMessage {
        id: ProviderMessageId("both-1".to_owned()),
        mailbox: ProviderMailboxId("inbox-ada-lovelace".to_owned()),
        thread_id: None,
        direction: MessageDirection::Inbound,
        from: "grace@example.com".to_owned(),
        to: vec!["ada-lovelace@example.net".to_owned()],
        cc: vec![],
        subject: "Lunch".to_owned(),
        text_body: Some("Lunch at noon?".to_owned()),
        html_body: Some("<p>Lunch at <b>noon</b>?</p>".to_owned()),
        created_at: None,
        injection_risk: InjectionRisk::None,
        headers: BTreeMap::new(),
        attachment_count: 0,
    });

    let read = service
        .read_message(&ada, &ProviderMessageId("both-1".to_owned()))
        .await
        .unwrap();

    assert_eq!(read.text_body.as_deref(), Some("Lunch at noon?"));
}

/// A walked HTML-only message opens with its HTML's text.
#[tokio::test]
async fn a_walked_html_only_message_opens_with_its_text() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    let listed = MailMessage {
        id: ProviderMessageId("old-html".to_owned()),
        mailbox: ProviderMailboxId("inbox-ada-lovelace".to_owned()),
        thread_id: None,
        direction: MessageDirection::Inbound,
        from: "noreply@example.com".to_owned(),
        to: vec!["ada-lovelace@example.net".to_owned()],
        cc: vec![],
        subject: "Your code".to_owned(),
        text_body: None,
        html_body: None,
        created_at: Some("2026-11-01T09:00:00Z".parse().unwrap()),
        injection_risk: InjectionRisk::None,
        headers: BTreeMap::new(),
        attachment_count: 0,
    };
    service.provider.lock().messages.push(listed.clone());
    service.walk_next().await.unwrap();
    service.provider.lock().messages = vec![MailMessage {
        html_body: Some("<p>Your code is <b>771204</b></p>".to_owned()),
        ..listed
    }];

    let opened = service
        .indexed_message(&ada, &ProviderMessageId("old-html".to_owned()))
        .await
        .unwrap();

    assert_eq!(opened.text_body.as_deref(), Some("Your code is **771204**"));
    assert_eq!(opened.preview, "Your code is **771204**");
}
