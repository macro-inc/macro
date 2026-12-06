//! What a pass writes and announces: saves, revisions, notifications and journal.
use super::fake_server::{FakeMessage, FakeServer};
use super::*;
use crate::domain::inbound::{ImapDrafts, ImapMailbox};
use crate::domain::sync_core::ServerCaps;

/// A plain server with an INBOX of `count` numbered messages.
pub(crate) fn inbox(count: u32) -> Arc<FakeServer> {
    inbox_with(ServerCaps::default(), count)
}

pub(crate) fn inbox_with(caps: ServerCaps, count: u32) -> Arc<FakeServer> {
    let server = FakeServer::new(caps).folder("inbox", "INBOX", FolderRole::Inbox);
    server.with(|s| {
        for n in 1..=count {
            s.append("INBOX", FakeMessage::numbered(n));
        }
    });
    server
}

/// An index holding one INBOX message, built directly for tests about reads and leases.
pub(crate) fn indexed_inbox(header: &[u8], size: u32) -> AccountState {
    let received = Utc.timestamp_opt(1_700_000_000, 0).unwrap();
    let mut folder = FolderState::new(
        Folder {
            sync_enabled: true,
            id: "inbox".into(),
            parent_id: None,
            name: "INBOX".into(),
            role: FolderRole::Inbox,
            has_children: false,
            total_items: Some(1),
        },
        "INBOX".into(),
    );
    folder.uid_validity = UidValidity::new(1);
    folder.uid_next = Some(UidNext::new(2).unwrap());
    folder.messages = Some(1);
    folder.sequence = 1;
    let id = "m:indexed".to_owned();
    folder.journal.push(Change {
        sequence: 1,
        id: MessageId::from(id.as_str()),
        removed: false,
    });
    let mut state = AccountState::default();
    state.locations.push(Location::new(
        "inbox".into(),
        UidValidity::new(1).unwrap(),
        Uid::new(1).unwrap(),
        MessageId::from(id.as_str()),
        MessageFingerprint::new(header, received, size),
    ));
    state.messages.insert(
        MessageId::from(id.as_str()),
        Message {
            id: MessageId::from(id.as_str()),
            thread_id: "t:indexed".into(),
            folder_id: "inbox".into(),
            flags: Vec::new(),
            tags: Vec::new(),
            version: super::super::sync::organization_version("inbox", &[], None).unwrap(),
            mime_base64: STANDARD.encode(header),
            source_complete: false,
            classification: None,
            received_at: received,
            size,
            is_sent: false,
            draft_correlation: None,
        },
    );
    state.folders.insert("inbox".into(), folder);
    state
}

pub(super) struct Fixture {
    pub(super) engine: Engine,
    pub(super) repository: Arc<MemoryRepository>,
    pub(super) server: Arc<FakeServer>,
    notifier: Arc<RecordingNotifier>,
    pub(super) binding: Binding,
}
pub(super) fn fixture(server: Arc<FakeServer>) -> Fixture {
    let repository = Arc::new(MemoryRepository::default());
    let notifier = Arc::new(RecordingNotifier::default());
    let engine = Engine::new_for_test(
        crate::domain::service::VerificationScopeKey::derive("synthetic-test-auth-key").unwrap(),
        repository.clone(),
        Arc::new(TestCipher),
        Arc::new(server.clone()),
        tokio_util::task::TaskTracker::new(),
        tokio_util::sync::CancellationToken::new(),
    )
    .with_notifier(notifier.clone());
    Fixture {
        engine,
        repository,
        server,
        notifier,
        binding: Binding {
            link_id: Uuid::now_v7(),
            sync_generation: SyncGeneration::new(1),
            grant_generation: GrantGeneration::new(1),
        },
    }
}

impl Fixture {
    async fn sync(&self) {
        self.engine
            .sync_now(self.binding, SyncScope::All)
            .await
            .unwrap();
    }
    fn revision(&self) -> i64 {
        self.repository.revision.load(Ordering::Acquire)
    }
}

#[tokio::test]
async fn unchanged_sync_does_not_save_or_notify() {
    let f = fixture(inbox(2));
    f.sync().await;
    let revision = f.revision();
    f.sync().await;
    assert_eq!(f.revision(), revision);
    assert_eq!(f.notifier.0.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn an_unreadable_sent_copy_does_not_fail_sync_or_hide_its_changes() {
    let f = fixture(inbox(1));
    let id = accepted_pending_copy(&f, Uuid::from_u128(1), true).await;

    f.sync().await;

    let state = f.repository.state.lock().unwrap();
    assert_eq!(state.messages.len(), 1);
    let pending = &state.drafts[&id];
    assert_eq!(pending.submission, Some(SubmissionOutcome::Accepted));
    assert!(pending.sent_copy_pending);
    assert_eq!(f.notifier.0.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_mailbox_without_a_sent_folder_retires_the_frozen_submission() {
    let f = fixture(inbox(1));
    f.server
        .with(|s| s.sent_copy = Some(SentCopy::NoSentFolder));
    let id = accepted_pending_copy(&f, Uuid::from_u128(1), false).await;

    f.sync().await;
    let revision = f.revision();
    {
        let state = f.repository.state.lock().unwrap();
        let draft = &state.drafts[&id];
        assert_eq!(draft.submission, Some(SubmissionOutcome::Accepted));
        assert!(!draft.sent_copy_pending);
        assert!(draft.frozen_content.is_none());
        assert_eq!(
            draft.input.content,
            serde_json::json!({"message_id": "synthetic-copy@example.net"})
        );
    }
    f.sync().await;
    assert_eq!(f.revision(), revision);
}

#[tokio::test]
async fn a_broken_sent_copy_cannot_keep_later_drafts_from_reconciling() {
    let f = fixture(inbox(1));
    let broken = accepted_pending_copy(&f, Uuid::from_u128(1), true).await;
    let later = accepted_pending_copy(&f, Uuid::from_u128(2), false).await;

    f.sync().await;
    f.sync().await;

    let state = f.repository.state.lock().unwrap();
    assert!(state.drafts[&broken].sent_copy_pending);
    assert!(state.drafts[&later].sent_copy_attempted);
}

#[tokio::test]
async fn the_sent_copy_of_a_macro_send_takes_the_draft_id() {
    let f = fixture(inbox(0).folder("sent", "Sent", FolderRole::Sent));
    let id = accepted_pending_copy(&f, Uuid::from_u128(1), false).await;
    f.server.with(|s| {
        let mut copy = FakeMessage::numbered(1);
        copy.header =
            b"Message-ID: <synthetic-copy@example.net>\r\nSubject: Synthetic message\r\n\r\n"
                .to_vec();
        s.append("Sent", copy);
    });
    f.sync().await;
    let state = f.repository.state.lock().unwrap();
    assert!(
        state
            .locations
            .iter()
            .any(|l| l.folder_id == FolderId::from("sent") && l.message_id == id)
    );
    assert!(!state.drafts[&id].sent_copy_pending);
    assert!(state.messages[&id].is_sent);
}

#[tokio::test]
async fn an_editable_draft_reusing_a_sent_message_id_stays_unsent() {
    let f = fixture(inbox(0).folder("sent", "Sent", FolderRole::Sent));
    let id = accepted_pending_copy(&f, Uuid::from_u128(2), false).await;
    {
        let mut state = f.repository.state.lock().unwrap();
        let draft = state.drafts.get_mut(&id).unwrap();
        draft.draft.is_draft = true;
        draft.submission = None;
        draft.sent_copy_pending = false;
        draft.frozen_content = None;
    }
    f.server.with(|s| {
        let mut copy = FakeMessage::numbered(1);
        copy.header =
            b"Message-ID: <synthetic-copy@example.net>\r\nSubject: Synthetic message\r\n\r\n"
                .to_vec();
        s.append("Sent", copy);
    });
    f.sync().await;
    let state = f.repository.state.lock().unwrap();
    assert_eq!(state.drafts[&id].submission, None);
    assert!(state.drafts[&id].draft.is_draft);
    assert!(
        !state
            .locations
            .iter()
            .any(|l| l.folder_id == FolderId::from("sent") && l.message_id == id),
        "the Sent copy must not take an editable draft's id"
    );
}

async fn accepted_pending_copy(f: &Fixture, correlation: Uuid, corrupt: bool) -> MessageId {
    let draft: Draft = f
        .engine
        .create_draft(
            f.binding,
            OperationClass::Interactive,
            DraftInput {
                correlation,
                revision: 1,
                reply_to: None,
                content: serde_json::json!({
                    "message_id": "synthetic-copy@example.net",
                    "message": {
                        "link_id": f.binding.link_id,
                        "subject": "Synthetic message",
                        "to": [{"email": "recipient@example.net"}],
                        "body_text": "Synthetic body",
                    },
                    "from": {"email": "owner@example.net"},
                }),
            },
        )
        .await
        .unwrap();
    let mut state = f.repository.state.lock().unwrap();
    let pending = state.drafts.get_mut(&draft.id).unwrap();
    pending.draft.is_draft = false;
    pending.submission = Some(SubmissionOutcome::Accepted);
    pending.sent_copy_pending = true;
    pending.frozen_content = Some(if corrupt {
        serde_json::json!(null)
    } else {
        pending.input.content.clone()
    });
    draft.id
}

#[tokio::test]
async fn a_counter_only_change_is_checkpointed_without_notification() {
    let f = fixture(inbox(2));
    f.sync().await;
    // An arrival and its expunge: UIDNEXT moved, nothing visible changed.
    f.server.with(|s| {
        let uid = s.append("INBOX", FakeMessage::numbered(3));
        s.expunge("INBOX", uid);
    });
    f.sync().await;
    assert_eq!(
        f.repository.state.lock().unwrap().folders["inbox"].uid_next,
        UidNext::new(4)
    );
    assert_eq!(f.notifier.0.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn failed_hint_survives_quiet_sync_without_a_new_revision() {
    let f = fixture(inbox(2));
    f.notifier.1.store(1, Ordering::Release);
    f.sync().await;
    let revision = f.revision();
    let pending_since = f
        .repository
        .state
        .lock()
        .unwrap()
        .notification_pending_since;
    f.sync().await;
    assert_eq!(f.revision(), revision);
    {
        let state = f.repository.state.lock().unwrap();
        assert!(state.notification_pending);
        assert_eq!(state.notification_pending_since, pending_since);
    }
    let mut age = 0;
    let mut acked = None;
    f.engine
        .flush_host_hint_once(f.binding, Uuid::now_v7(), 3, &mut age, &mut acked)
        .await
        .unwrap();
    assert!(!f.repository.state.lock().unwrap().notification_pending);
    assert_eq!(f.notifier.0.lock().unwrap()[0].revision, Some(revision));
}

#[tokio::test(start_paused = true)]
async fn quiet_sync_does_not_bypass_a_pending_hints_retry_backoff() {
    let f = fixture(inbox(2));
    f.notifier.1.store(3, Ordering::Release);
    f.sync().await;
    let revision = f.revision();
    let stopped = tokio_util::sync::CancellationToken::new();
    let changed = Arc::new(tokio::sync::Notify::new());
    let retries = f
        .engine
        .retry_host_hints(f.binding, Uuid::now_v7(), &stopped, &changed);
    tokio::pin!(retries);
    assert!(futures::poll!(&mut retries).is_pending());
    assert_eq!(f.notifier.1.load(Ordering::Acquire), 1);
    f.sync().await;
    assert_eq!(
        f.notifier.1.load(Ordering::Acquire),
        1,
        "quiet Sync must leave the retry delay intact"
    );
    assert_eq!(f.revision(), revision);
    tokio::time::advance(std::time::Duration::from_secs(5)).await;
    assert!(futures::poll!(&mut retries).is_pending());
    assert_eq!(f.notifier.1.load(Ordering::Acquire), 0);
    tokio::time::advance(std::time::Duration::from_secs(10)).await;
    assert!(futures::poll!(&mut retries).is_pending());
    assert_eq!(f.notifier.0.lock().unwrap().len(), 1);
    assert!(!f.repository.state.lock().unwrap().notification_pending);
    stopped.cancel();
    retries.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_fenced_hint_ack_retries_while_the_owner_still_holds_the_account() {
    let f = fixture(inbox(2));
    // The callback fails during the sync, so the hint stays pending.
    f.notifier.1.store(1, Ordering::Release);
    f.sync().await;
    assert!(f.repository.state.lock().unwrap().notification_pending);
    f.repository.fenced_health_saves.store(1, Ordering::Release);
    let stopped = tokio_util::sync::CancellationToken::new();
    let changed = Arc::new(tokio::sync::Notify::new());
    let retries = f
        .engine
        .retry_host_hints(f.binding, Uuid::now_v7(), &stopped, &changed);
    tokio::pin!(retries);
    assert!(
        futures::poll!(&mut retries).is_pending(),
        "a fenced ACK must not end the account's hint worker"
    );
    assert!(f.repository.state.lock().unwrap().notification_pending);
    tokio::time::advance(std::time::Duration::from_secs(5)).await;
    assert!(futures::poll!(&mut retries).is_pending());
    assert!(!f.repository.state.lock().unwrap().notification_pending);
    stopped.cancel();
    retries.await.unwrap();
}

#[tokio::test]
async fn an_idle_hint_check_does_not_renew_the_account_owner() {
    let f = fixture(FakeServer::new(ServerCaps::default()));
    let mut age = 0;
    let mut acked = None;
    f.engine
        .flush_host_hint_once(f.binding, Uuid::now_v7(), 1, &mut age, &mut acked)
        .await
        .unwrap();
    assert_eq!(f.repository.owner_claims.load(Ordering::Acquire), 0);
    assert!(f.notifier.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn health_recovery_notifies_even_when_the_mailbox_is_unchanged() {
    let f = fixture(inbox(2));
    f.sync().await;
    f.repository.state.lock().unwrap().unreadable_messages = 3;
    let revision = f.revision();
    f.sync().await;
    // The health save and the hint acknowledgement.
    assert_eq!(f.revision(), revision + 2);
    assert_eq!(f.notifier.0.lock().unwrap().len(), 2);
    assert_eq!(f.repository.state.lock().unwrap().unreadable_messages, 0);
}

#[tokio::test]
async fn folder_rename_epoch_reset_and_removal_notify_without_messages() {
    let f = fixture(inbox(0));
    f.sync().await;
    f.server.with(|s| s.rename("INBOX", "Renamed"));
    f.sync().await;
    f.server.with(|s| {
        s.append("INBOX", FakeMessage::numbered(1));
        s.recreate("INBOX");
    });
    f.sync().await;
    f.server.with(|s| s.delete_folder("INBOX"));
    f.sync().await;
    assert_eq!(f.notifier.0.lock().unwrap().len(), 4);
    assert!(f.repository.state.lock().unwrap().folders.is_empty());
}

#[tokio::test]
async fn flag_change_advances_the_journal_once() {
    let condstore = ServerCaps {
        condstore: true,
        ..ServerCaps::default()
    };
    let f = fixture(inbox_with(condstore, 1));
    f.sync().await;
    f.server.with(|s| s.set_flags("INBOX", 1, &["\\Seen"]));
    f.sync().await;
    let revision = f.revision();
    f.sync().await;
    assert_eq!(f.revision(), revision);
    assert_eq!(
        f.repository.state.lock().unwrap().folders["inbox"].sequence,
        2
    );
    assert_eq!(f.notifier.0.lock().unwrap().len(), 2);
}
