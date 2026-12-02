use std::collections::HashMap;
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::*;
use crate::domain::models::{MessageDirection, ProviderMailboxId};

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
    fail_delete: bool,
    fail_guardrail: bool,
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

    async fn list_messages(
        &self,
        _: &ProviderMailboxId,
        _: &MessagePage,
    ) -> Result<MessageList, ProviderError> {
        Ok(MessageList {
            messages: self.lock().messages.clone(),
            next_cursor: None,
        })
    }

    async fn read_message(
        &self,
        _: &ProviderMailboxId,
        message: &ProviderMessageId,
    ) -> Result<MailMessage, ProviderError> {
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
            created_at: None,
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
            created_at: None,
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
