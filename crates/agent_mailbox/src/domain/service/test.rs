use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::*;
use crate::domain::models::{
    IndexRefreshClaim, InjectionRisk, MessageDirection, ProviderMailboxId,
};

/// A provider in memory: mailboxes by create key, addresses taken, and every
/// call it got.
#[derive(Default)]
struct FakeProvider {
    state: Mutex<ProviderState>,
}

#[derive(Default)]
struct ProviderState {
    created: HashMap<Uuid, ProvisionedMailbox>,
    taken: Vec<String>,
    deleted: Vec<ProviderMailboxId>,
    sends: Vec<Uuid>,
    messages: Vec<MailMessage>,
    /// Every page of messages asked for.
    lists: usize,
    fail_delete: bool,
    fail_guardrail: bool,
    /// The provider is down: lists and reads answer `Unavailable`.
    unavailable: bool,
}

impl FakeProvider {
    fn lock(&self) -> std::sync::MutexGuard<'_, ProviderState> {
        self.state.lock().unwrap()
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

    /// Pages by position; the cursor is where the next page starts.
    async fn list_messages(
        &self,
        _: &ProviderMailboxId,
        page: &MessagePage,
    ) -> Result<MessageList, ProviderError> {
        let mut state = self.lock();
        state.lists += 1;
        if state.unavailable {
            return Err(ProviderError::Unavailable);
        }
        let start: usize = page
            .cursor
            .as_deref()
            .map_or(0, |cursor| cursor.parse().unwrap());
        let end = (start + usize::from(page.limit.unwrap_or(20))).min(state.messages.len());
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
        if self.lock().unavailable {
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
        self.lock().sends.push(idempotency_key);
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
        self.lock().sends.push(idempotency_key);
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
    sends: HashMap<String, Vec<Uuid>>,
    indexed: Vec<(String, IndexedMessage)>,
    /// When each agent's index refresh was last claimed.
    refreshed_at: HashMap<String, DateTime<Utc>>,
    walked: HashSet<String>,
    fail_index_reads: bool,
}

/// The store is down.
#[derive(Debug, thiserror::Error)]
#[error("store down")]
struct StoreDown;

impl AgentMailboxRepository for FakeRepository {
    type Err = StoreDown;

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
        _: &ProviderMailboxId,
        message: &IndexedMessage,
    ) -> Result<(), Self::Err> {
        let mut state = self.state.lock().unwrap();
        state
            .indexed
            .retain(|(_, indexed)| indexed.message_id != message.message_id);
        state
            .indexed
            .push((agent.as_ref().to_owned(), message.clone()));
        Ok(())
    }

    async fn indexed_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        _: Option<&IndexCursor>,
        limit: u8,
    ) -> Result<Vec<IndexedMessage>, Self::Err> {
        let state = self.state.lock().unwrap();
        if state.fail_index_reads {
            return Err(StoreDown);
        }
        let mut messages: Vec<IndexedMessage> = state
            .indexed
            .iter()
            .filter(|(owner, _)| owner == agent.as_ref())
            .map(|(_, message)| IndexedMessage {
                text_body: None,
                ..message.clone()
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
        let state = self.state.lock().unwrap();
        if state.fail_index_reads {
            return Err(StoreDown);
        }
        Ok(state
            .indexed
            .iter()
            .find(|(owner, indexed)| owner == agent.as_ref() && &indexed.message_id == message)
            .map(|(_, indexed)| indexed.clone()))
    }

    async fn claim_index_refresh(
        &self,
        agent: &MacroUserIdStr<'_>,
        now: DateTime<Utc>,
        every: chrono::Duration,
    ) -> Result<Option<IndexRefreshClaim>, Self::Err> {
        let mut state = self.state.lock().unwrap();
        let provisioned = state
            .mailboxes
            .get(agent.as_ref())
            .filter(|mailbox| mailbox.ready)
            .and_then(|mailbox| mailbox.provider.clone());
        let Some(provisioned) = provisioned else {
            return Ok(None);
        };
        let due = state
            .refreshed_at
            .get(agent.as_ref())
            .is_none_or(|last| *last <= now - every);
        if !due {
            return Ok(None);
        }
        state.refreshed_at.insert(agent.as_ref().to_owned(), now);
        let depth = if state.walked.contains(agent.as_ref()) {
            IndexRefreshDepth::Latest
        } else {
            IndexRefreshDepth::Walk
        };
        Ok(Some(IndexRefreshClaim {
            mailbox: provisioned.id,
            depth,
        }))
    }

    async fn record_index_walked(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Self::Err> {
        self.state
            .lock()
            .unwrap()
            .walked
            .insert(agent.as_ref().to_owned());
        Ok(())
    }

    async fn reserve_send(
        &self,
        agent: &MacroUserIdStr<'_>,
        idempotency_key: Uuid,
        per_day: u32,
        now: DateTime<Utc>,
    ) -> Result<SendReservation, Self::Err> {
        let mut state = self.state.lock().unwrap();
        let sends = state.sends.entry(agent.as_ref().to_owned()).or_default();
        if sends.contains(&idempotency_key) {
            return Ok(SendReservation::Proceed);
        }
        if sends.len() >= usize::try_from(per_day).unwrap() {
            return Ok(SendReservation::LimitReached {
                retry_at: now + chrono::Duration::hours(24),
            });
        }
        sends.push(idempotency_key);
        Ok(SendReservation::Proceed)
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

type Service = AgentMailboxService<FakeRepository, FakeProvider, FakeDirectory, FakeRollout>;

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

    service.send(&ada, key, message()).await.unwrap();
    service.send(&ada, key, message()).await.unwrap();

    let sends = service.provider.lock().sends.clone();
    assert_eq!(sends.len(), 2);
    assert_eq!(sends[0], sends[1]);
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
async fn the_daily_cap_refuses_the_next_new_send() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    for key in 0..u128::from(SENDS_PER_DAY) {
        service
            .send(&ada, Uuid::from_u128(key), message())
            .await
            .unwrap();
    }

    let over = service.send(&ada, Uuid::from_u128(1000), message()).await;

    assert!(matches!(over, Err(AgentMailboxError::SendLimit { .. })));
    assert_eq!(
        service.provider.lock().sends.len(),
        usize::try_from(SENDS_PER_DAY).unwrap()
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
        created_at: None,
        injection_risk: InjectionRisk::None,
        headers: BTreeMap::new(),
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

/// The team admins' read-only views never make a mailbox or ask the
/// provider: an agent without one has no address, no mail, and nothing to
/// refresh.
#[tokio::test]
async fn the_read_only_views_never_make_a_mailbox() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");

    let address = service.existing_address(&ada).await.unwrap();
    let page = service.indexed_messages(&ada, None).await.unwrap();
    let message = service
        .indexed_message(&ada, &ProviderMessageId("msg-1".to_owned()))
        .await;
    let refresh = service.refresh_index(&ada).await.unwrap();

    assert_eq!(address, None);
    assert_eq!(
        page,
        IndexPage {
            messages: vec![],
            next: None
        }
    );
    assert!(matches!(message, Err(AgentMailboxError::NotFound)));
    assert_eq!(refresh, IndexRefresh::NotDue);
    assert!(service.provider.lock().created.is_empty());
    assert_eq!(service.provider.lock().lists, 0);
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
    assert_eq!(service.existing_address(&ada).await.unwrap(), Some(made));
}

/// Mail in Ada's provider mailbox, newest first, `count` of it, received a
/// minute apart.
fn provider_mail(count: usize) -> Vec<MailMessage> {
    let newest: DateTime<Utc> = "2026-12-01T12:00:00Z".parse().unwrap();
    (0..count)
        .map(|position| MailMessage {
            id: ProviderMessageId(format!("old-{position:03}")),
            mailbox: ProviderMailboxId("inbox-ada-lovelace".to_owned()),
            thread_id: None,
            direction: MessageDirection::Inbound,
            from: "grace@example.com".to_owned(),
            to: vec!["ada-lovelace@example.net".to_owned()],
            cc: vec![],
            subject: format!("Note {position}"),
            text_body: Some(format!("Body {position}")),
            created_at: Some(newest - chrono::Duration::minutes(i64::try_from(position).unwrap())),
            injection_risk: InjectionRisk::None,
            headers: BTreeMap::new(),
        })
        .collect()
}

/// Move the last refresh claim back by `by`, as if that much time passed.
fn age_refresh(service: &Service, agent: &MacroUserIdStr<'_>, by: chrono::Duration) {
    let mut state = service.repository.state.lock().unwrap();
    let last = state.refreshed_at.get_mut(agent.as_ref()).unwrap();
    *last -= by;
}

/// An empty index is an empty list, and the first refresh walks every page
/// the provider lists into it; later ones read only the newest page, and
/// none runs twice within the interval.
#[tokio::test]
async fn an_index_refresh_walks_the_mailbox_once_then_reads_the_newest_page_at_most_once_a_minute()
{
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    service.provider.lock().messages = provider_mail(120);

    let before = service.indexed_messages(&ada, None).await.unwrap();
    let walk = service.refresh_index(&ada).await.unwrap();
    let again = service.refresh_index(&ada).await.unwrap();
    let after_walk = service.indexed_messages(&ada, None).await.unwrap();
    age_refresh(&service, &ada, INDEX_REFRESH_EVERY);
    let latest = service.refresh_index(&ada).await.unwrap();

    assert!(before.messages.is_empty());
    assert_eq!(
        walk,
        IndexRefresh::Refreshed {
            depth: IndexRefreshDepth::Walk,
            pages: 3,
            message_count: 120,
        }
    );
    assert_eq!(again, IndexRefresh::NotDue);
    assert_eq!(after_walk.messages.len(), usize::from(MAX_PAGE_SIZE));
    assert_eq!(after_walk.messages[0].message_id.0, "old-000");
    assert_eq!(after_walk.messages[0].preview, "Body 0");
    assert_eq!(
        after_walk.next,
        Some(IndexCursor {
            at: after_walk.messages[49].at,
            message_id: ProviderMessageId("old-049".to_owned()),
        })
    );
    assert_eq!(
        latest,
        IndexRefresh::Refreshed {
            depth: IndexRefreshDepth::Latest,
            pages: 1,
            message_count: 50,
        }
    );
    // Three walk pages and one latest page; the refresh within the interval
    // asked nothing.
    assert_eq!(service.provider.lock().lists, 4);
    assert_eq!(service.repository.state.lock().unwrap().indexed.len(), 120);
}

/// A failed refresh fails without retrying before the interval is up, so a
/// provider outage is asked once a minute, and the walk runs again next time.
#[tokio::test]
async fn a_failed_refresh_waits_out_the_interval_and_walks_again() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    service.provider.lock().messages = provider_mail(3);
    service.provider.lock().unavailable = true;

    let failed = service.refresh_index(&ada).await;
    let soon_after = service.refresh_index(&ada).await.unwrap();
    service.provider.lock().unavailable = false;
    age_refresh(&service, &ada, INDEX_REFRESH_EVERY);
    let retried = service.refresh_index(&ada).await.unwrap();

    assert!(matches!(failed, Err(AgentMailboxError::Unavailable)));
    assert_eq!(soon_after, IndexRefresh::NotDue);
    assert_eq!(
        retried,
        IndexRefresh::Refreshed {
            depth: IndexRefreshDepth::Walk,
            pages: 1,
            message_count: 3,
        }
    );
}

/// The index is the only source of the team admins' mail: when it can't be
/// read, the read fails, never falling back to the provider.
#[tokio::test]
async fn an_index_read_failure_fails_the_read() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    service.provider.lock().messages = provider_mail(1);
    service.repository.state.lock().unwrap().fail_index_reads = true;

    let page = service.indexed_messages(&ada, None).await;
    let message = service
        .indexed_message(&ada, &ProviderMessageId("old-000".to_owned()))
        .await;

    assert!(matches!(page, Err(AgentMailboxError::Internal(_))));
    assert!(matches!(message, Err(AgentMailboxError::Internal(_))));
    assert_eq!(service.provider.lock().lists, 0);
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
        created_at: None,
        injection_risk: InjectionRisk::None,
        headers: BTreeMap::new(),
    });

    let sent = service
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
        .unwrap();
    let replied = service
        .reply(
            &ada,
            &ProviderMessageId("msg-1".to_owned()),
            Uuid::from_u128(2),
            ReplyMessage {
                text_body: "Yes".to_owned(),
            },
        )
        .await
        .unwrap();
    let page = service.indexed_messages(&ada, None).await.unwrap();
    let opened = service.indexed_message(&ada, &sent.id).await.unwrap();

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
async fn a_backfill_indexes_only_the_agents_own_mail() {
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
        created_at: Some("2026-11-01T09:00:00Z".parse().unwrap()),
        injection_risk: InjectionRisk::Low,
        headers: BTreeMap::new(),
    };

    service
        .backfill(
            &ada,
            &[
                listed("old-1", "inbox-ada-lovelace"),
                listed("stray-1", "inbox-someone-else"),
            ],
        )
        .await
        .unwrap();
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
        }]
    );
    assert!(matches!(stray, Err(AgentMailboxError::NotFound)));
}

#[tokio::test]
async fn a_backfilled_message_gets_its_body_from_the_provider_on_first_open_and_keeps_it() {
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
        created_at: Some("2026-11-01T09:00:00Z".parse().unwrap()),
        injection_risk: InjectionRisk::Low,
        headers: BTreeMap::new(),
    };
    service
        .backfill(&ada, std::slice::from_ref(&listed))
        .await
        .unwrap();
    service.provider.lock().messages.push(MailMessage {
        text_body: Some("\nThe body, read on open\nMore".to_owned()),
        ..listed
    });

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
    service
        .backfill(
            &ada,
            &[MailMessage {
                id: ProviderMessageId("old-1".to_owned()),
                mailbox: ProviderMailboxId("inbox-ada-lovelace".to_owned()),
                thread_id: None,
                direction: MessageDirection::Inbound,
                from: "grace@example.com".to_owned(),
                to: vec![],
                cc: vec![],
                subject: "Old news".to_owned(),
                text_body: None,
                created_at: Some("2026-11-01T09:00:00Z".parse().unwrap()),
                injection_risk: InjectionRisk::Low,
                headers: BTreeMap::new(),
            }],
        )
        .await
        .unwrap();
    service.provider.lock().unavailable = true;

    let opened = service
        .indexed_message(&ada, &ProviderMessageId("old-1".to_owned()))
        .await;

    assert!(matches!(opened, Err(AgentMailboxError::Unavailable)));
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
