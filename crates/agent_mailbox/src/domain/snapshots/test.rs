use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use super::*;
use crate::domain::models::{InjectionRisk, MessageDirection, ProviderMailboxId};

const ADA: &str = "macro|ada-1@agents.macro.invalid";
const GRACE: &str = "macro|grace@example.com";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn channel() -> Uuid {
    Uuid::from_u128(7)
}

/// Ada's mailbox: one message, `m-1`.
struct FakeMail {
    message: MailMessage,
}

impl OwnMail for FakeMail {
    async fn read_own_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> Result<MailMessage, AgentMailboxError> {
        if agent.as_ref() == ADA && message == &self.message.id {
            Ok(self.message.clone())
        } else {
            Err(AgentMailboxError::NotFound)
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("fake storage failed")]
struct FakeError;

/// Snapshots in memory, unique by agent, message and channel.
#[derive(Default)]
struct FakeSnapshots {
    rows: Mutex<HashMap<MailSnapshotId, MailSnapshot>>,
}

impl MailSnapshotRepository for FakeSnapshots {
    type Err = FakeError;

    async fn store(&self, snapshot: &MailSnapshot) -> Result<StoredSnapshot, FakeError> {
        let mut rows = self.rows.lock().unwrap();
        let existing = rows.values().find(|row| {
            row.agent_user_id == snapshot.agent_user_id
                && row.message_id == snapshot.message_id
                && row.channel_id == snapshot.channel_id
        });
        if let Some(existing) = existing {
            return Ok(StoredSnapshot::Existing(existing.snapshot_id));
        }
        rows.insert(snapshot.snapshot_id, snapshot.clone());
        Ok(StoredSnapshot::Created(snapshot.snapshot_id))
    }

    async fn snapshot(&self, id: MailSnapshotId) -> Result<Option<MailSnapshot>, FakeError> {
        Ok(self.rows.lock().unwrap().get(&id).cloned())
    }
}

/// Channel 7 holds Ada and Grace.
struct FakeChannels;

impl ChannelParticipants for FakeChannels {
    type Err = FakeError;

    async fn is_participant(
        &self,
        channel_id: Uuid,
        user: &MacroUserIdStr<'_>,
    ) -> Result<bool, FakeError> {
        Ok(channel_id == channel() && [ADA, GRACE].contains(&user.as_ref()))
    }
}

fn message(text_body: &str) -> MailMessage {
    MailMessage {
        id: ProviderMessageId("m-1".to_owned()),
        mailbox: ProviderMailboxId("inbox-ada".to_owned()),
        thread_id: Some("thread-1".to_owned()),
        direction: MessageDirection::Inbound,
        from: "sender@example.com".to_owned(),
        to: vec!["ada@agents.example.com".to_owned()],
        cc: vec!["copied@example.com".to_owned()],
        subject: "Quarterly numbers".to_owned(),
        text_body: Some(text_body.to_owned()),
        created_at: Some("2026-12-03T09:00:00Z".parse().unwrap()),
        injection_risk: InjectionRisk::None,
        headers: BTreeMap::new(),
        attachment_count: 2,
        html_body: None,
    }
}

fn service(message: MailMessage) -> MailSnapshots<FakeMail, FakeSnapshots, FakeChannels> {
    MailSnapshots::new(FakeMail { message }, FakeSnapshots::default(), FakeChannels)
}

#[tokio::test]
async fn a_snapshot_keeps_the_header_fields_and_an_excerpt_of_the_body() {
    let snapshots = service(message("Hi Ada,\n\n  the numbers\tare in.\r\n"));

    let stored = snapshots
        .take(&user(ADA), &ProviderMessageId("m-1".to_owned()), channel())
        .await
        .unwrap();

    let StoredSnapshot::Created(id) = stored else {
        panic!("expected a new snapshot, got {stored:?}");
    };
    let snapshot = snapshots.read(&user(GRACE), id).await.unwrap();
    assert_eq!(snapshot.agent_user_id.as_ref(), ADA);
    assert_eq!(snapshot.channel_id, channel());
    assert_eq!(snapshot.message_id.0, "m-1");
    assert_eq!(snapshot.subject, "Quarterly numbers");
    assert_eq!(snapshot.from, "sender@example.com");
    assert_eq!(snapshot.to, vec!["ada@agents.example.com".to_owned()]);
    assert_eq!(snapshot.date, Some("2026-12-03T09:00:00Z".parse().unwrap()));
    assert_eq!(snapshot.excerpt, "Hi Ada, the numbers are in.");
    assert_eq!(snapshot.attachment_count, 2);
}

#[tokio::test]
async fn the_excerpt_stops_at_280_characters_without_splitting_one() {
    // 279 ASCII letters then multi-byte characters: byte 280 falls inside
    // the second `é`, character 280 is the first.
    let body = format!("{}ééé", "a".repeat(279));
    let snapshots = service(message(&body));

    let id = snapshots
        .take(&user(ADA), &ProviderMessageId("m-1".to_owned()), channel())
        .await
        .unwrap()
        .id();

    let snapshot = snapshots.read(&user(ADA), id).await.unwrap();
    assert_eq!(snapshot.excerpt.chars().count(), 280);
    assert_eq!(snapshot.excerpt, format!("{}é", "a".repeat(279)));
}

#[tokio::test]
async fn every_header_field_is_capped() {
    let mut long = message("body");
    long.subject = "s".repeat(400);
    long.from = format!("{}@example.com", "f".repeat(400));
    long.to = (0..30).map(|n| format!("{n}{}", "t".repeat(400))).collect();
    let snapshots = service(long);

    let id = snapshots
        .take(&user(ADA), &ProviderMessageId("m-1".to_owned()), channel())
        .await
        .unwrap()
        .id();

    let snapshot = snapshots.read(&user(ADA), id).await.unwrap();
    assert_eq!(snapshot.subject, "s".repeat(300));
    assert_eq!(snapshot.from, "f".repeat(320));
    assert_eq!(snapshot.to.len(), 20);
    assert_eq!(snapshot.to[0], format!("0{}", "t".repeat(319)));
}

#[tokio::test]
async fn taking_the_same_snapshot_again_answers_the_first() {
    let snapshots = service(message("body"));
    let message_id = ProviderMessageId("m-1".to_owned());

    let first = snapshots
        .take(&user(ADA), &message_id, channel())
        .await
        .unwrap();
    let second = snapshots
        .take(&user(ADA), &message_id, channel())
        .await
        .unwrap();

    assert!(matches!(first, StoredSnapshot::Created(_)));
    assert_eq!(second, StoredSnapshot::Existing(first.id()));
    assert_eq!(snapshots.snapshots.rows.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_message_outside_the_agents_mailbox_is_not_found() {
    let snapshots = service(message("body"));

    let error = snapshots
        .take(
            &user(ADA),
            &ProviderMessageId("someone-elses".to_owned()),
            channel(),
        )
        .await
        .unwrap_err();

    assert!(matches!(error, AgentMailboxError::NotFound), "{error:?}");
    assert!(snapshots.snapshots.rows.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_channel_the_agent_is_not_in_is_refused() {
    let snapshots = service(message("body"));

    let error = snapshots
        .take(
            &user(ADA),
            &ProviderMessageId("m-1".to_owned()),
            Uuid::from_u128(8),
        )
        .await
        .unwrap_err();

    assert!(
        matches!(error, AgentMailboxError::NotInChannel),
        "{error:?}"
    );
    assert!(snapshots.snapshots.rows.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_viewer_outside_the_channel_finds_nothing() {
    let snapshots = service(message("body"));
    let id = snapshots
        .take(&user(ADA), &ProviderMessageId("m-1".to_owned()), channel())
        .await
        .unwrap()
        .id();

    let error = snapshots
        .read(&user("macro|eve@example.com"), id)
        .await
        .unwrap_err();

    assert!(matches!(error, AgentMailboxError::NotFound), "{error:?}");
}
