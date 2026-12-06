use super::*;
use crate::domain::mailbox::{
    AFTER_PROVIDER_ATTEMPTS, AFTER_PROVIDER_RETRY_DELAY, DatabaseFailure,
};
use crate::domain::models::error::LOCK_NOT_AVAILABLE;
use email_api_client::domain::models::{
    MailFolderCatalog, MailboxChangePage, MailboxMessage, MailboxState, MessageWriteReceipt,
    RoundStart, StreamToken,
};
use std::sync::{Arc, Mutex};

#[test]
fn restoring_junk_chooses_drafts_for_drafts_and_inbox_for_received_mail() {
    let folders: Vec<_> = [("drafts", FolderRole::Drafts), ("inbox", FolderRole::Inbox)]
        .into_iter()
        .map(|(id, role)| MailFolder {
            sync_enabled: true,
            id: ProviderId::try_from(id.to_string()).unwrap(),
            parent_id: None,
            name: id.into(),
            role,
            has_children: false,
            total_items: None,
        })
        .collect();
    for (is_draft, destination) in [(true, "drafts"), (false, "inbox")] {
        let current = MailboxOrganization {
            state: MailboxState {
                is_draft,
                in_junk: true,
                ..Default::default()
            },
            folder_id: None,
            tags: vec![],
            version: None,
            is_sent: false,
        };
        assert_eq!(
            provider_action(&MailboxAction::Junk(false), &current, &folders).unwrap(),
            Some(MessageAction::MoveToFolder(
                ProviderId::try_from(destination.to_string()).unwrap()
            ))
        );
    }
}

#[test]
fn restoring_a_conversation_leaves_its_drafts_in_drafts() {
    let folders = vec![MailFolder {
        sync_enabled: true,
        id: ProviderId::try_from("inbox".to_string()).unwrap(),
        parent_id: None,
        name: "inbox".into(),
        role: FolderRole::Inbox,
        has_children: false,
        total_items: None,
    }];
    let organization = |is_draft| MailboxOrganization {
        state: MailboxState {
            is_draft,
            ..Default::default()
        },
        folder_id: None,
        tags: vec![],
        version: None,
        is_sent: false,
    };
    assert_eq!(
        provider_action(
            &MailboxAction::Archived(false),
            &organization(true),
            &folders
        )
        .unwrap(),
        None
    );
    assert_eq!(
        provider_action(
            &MailboxAction::Archived(false),
            &organization(false),
            &folders
        )
        .unwrap(),
        Some(MessageAction::MoveToFolder(folders[0].id.clone()))
    );
}

#[derive(Clone, Default)]
struct Harness(Arc<Mutex<State>>);
#[derive(Default)]
struct State {
    claimed: bool,
    claim_progress: bool,
    generation: Option<i64>,
    applies: u32,
    confirmations: u32,
    /// The flag state each confirmation recorded.
    confirmed_flagged: Option<bool>,
    /// The owner takes the flag off at the provider as soon as Macro's
    /// write lands, before anything reads it back.
    owner_unflags_after_write: bool,
    /// Reads after the write that fail, as when the connection drops.
    failing_reads_after_write: u32,
    /// Reads after the write that still answer the version it replaced.
    stale_reads_after_write: u32,
    /// Reads after the write that don't find the message.
    missing_reads_after_write: u32,
    failures: u32,
    /// Write-version records that time out on a busy mailbox.
    locked_records: u32,
    record_attempts: u32,
    recorded: Option<(String, String)>,
    released: Option<u32>,
}

fn mailbox() -> MailboxKey {
    MailboxKey {
        link_id: Uuid::nil(),
        sync_generation: 1,
        grant_generation: 1,
    }
}

impl MailboxCommandRepository for Harness {
    async fn claim_command(
        &self,
        lease_id: Uuid,
    ) -> Result<super::SyncClaim<CommandLease>, MailboxError> {
        if std::mem::take(&mut self.0.lock().unwrap().claim_progress) {
            return Ok(super::SyncClaim::Progress);
        }
        let mut state = self.0.lock().unwrap();
        if std::mem::replace(&mut state.claimed, true) {
            return Ok(super::SyncClaim::Idle);
        }
        let mut mailbox = mailbox();
        if let Some(generation) = state.generation {
            mailbox.sync_generation = generation;
            mailbox.grant_generation = generation;
        }
        Ok(super::SyncClaim::Acquired(CommandLease {
            id: Uuid::now_v7(),
            lease_id,
            mailbox,
            action: MailboxAction::Flagged(true),
            attempts: 1,
        }))
    }
    async fn renew_command(&self, _: &CommandLease) -> Result<(), MailboxError> {
        Ok(())
    }
    async fn command_context(&self, _: &CommandLease) -> Result<CommandContext, MailboxError> {
        // A confirmed target is no longer pending.
        let confirmed = self.0.lock().unwrap().confirmations > 0;
        Ok(CommandContext {
            authorized: true,
            target: (!confirmed).then(|| CommandTarget {
                message_id: Uuid::nil(),
                provider_id: Some(ProviderId::try_from("draft".to_string()).unwrap()),
                pending: PendingMailboxState::default(),
                awaiting_draft: false,
                retired: false,
            }),
            folders: vec![],
            has_errors: false,
        })
    }
    async fn defer_for_draft(&self, _: &CommandLease) -> Result<(), MailboxError> {
        Ok(())
    }
    async fn record_write_version(
        &self,
        _: &CommandLease,
        _: &CommandTarget,
        previous: &str,
        current: &str,
    ) -> Result<(), MailboxError> {
        let mut s = self.0.lock().unwrap();
        s.record_attempts += 1;
        if s.locked_records > 0 {
            s.locked_records -= 1;
            return Err(MailboxError::database(DatabaseFailure::Sqlstate(
                LOCK_NOT_AVAILABLE.into(),
            )));
        }
        s.recorded = Some((previous.into(), current.into()));
        Ok(())
    }
    async fn confirm_target(
        &self,
        _: &CommandLease,
        _: &CommandTarget,
        snapshot: Option<&MailboxOrganization>,
    ) -> Result<(), MailboxError> {
        let mut s = self.0.lock().unwrap();
        s.confirmations += 1;
        s.confirmed_flagged = snapshot.map(|snapshot| snapshot.state.is_flagged);
        Ok(())
    }
    async fn fail_target(
        &self,
        _: &CommandLease,
        _: &CommandTarget,
        _: bool,
    ) -> Result<(), MailboxError> {
        self.0.lock().unwrap().failures += 1;
        Ok(())
    }
    async fn release_command(&self, _: &CommandLease, seconds: u32) -> Result<(), MailboxError> {
        self.0.lock().unwrap().released = Some(seconds);
        Ok(())
    }
    async fn finish_command(
        &self,
        _: &CommandLease,
        _: CommandCompletion,
    ) -> Result<(), MailboxError> {
        Ok(())
    }
}

#[tokio::test]
async fn a_reclaimed_command_confirms_an_applied_write_after_reconnect() {
    let harness = Harness::default();
    // The connection drops after the write, before it is read back.
    harness.0.lock().unwrap().failing_reads_after_write = 1;
    let service = MailboxCommandService::new(harness.clone(), harness.clone());
    service.execute_once().await.unwrap_err();
    {
        let mut state = harness.0.lock().unwrap();
        assert_eq!(state.applies, 1);
        assert_eq!(state.confirmations, 0);
        state.claimed = false;
        state.generation = Some(2);
    }
    service.execute_once().await.unwrap();
    let state = harness.0.lock().unwrap();
    assert_eq!(state.applies, 1);
    assert_eq!(state.confirmations, 1);
    assert_eq!(state.confirmed_flagged, Some(true));
}

/// The owner takes a flag off in Outlook right after Macro's write set it.
/// If the command only read the message on its next attempt, it would find
/// the flag off, take that for a write that never landed, and flag the
/// message again over the owner's change.
#[tokio::test]
async fn a_change_the_owner_makes_right_after_the_write_is_kept() {
    let harness = Harness::default();
    harness.0.lock().unwrap().owner_unflags_after_write = true;
    let service = MailboxCommandService::new(harness.clone(), harness.clone());
    service.execute_once().await.unwrap();
    harness.0.lock().unwrap().claimed = false;
    service.execute_once().await.unwrap();
    let state = harness.0.lock().unwrap();
    assert_eq!(
        state.applies, 1,
        "the command wrote over the owner's change"
    );
    assert_eq!(state.confirmations, 1);
    assert_eq!(state.confirmed_flagged, Some(false));
}

/// A read back that still shows the version the write replaced can't tell
/// whether the write landed: the next attempt reads again, finds the write
/// and confirms it without writing twice.
#[tokio::test]
async fn a_read_back_from_before_the_write_leaves_it_to_the_next_attempt() {
    let harness = Harness::default();
    harness.0.lock().unwrap().stale_reads_after_write = 1;
    let service = MailboxCommandService::new(harness.clone(), harness.clone());
    service.execute_once().await.unwrap();
    {
        let mut state = harness.0.lock().unwrap();
        assert_eq!(state.confirmations, 0);
        assert_eq!(state.released, Some(0));
        state.claimed = false;
    }
    service.execute_once().await.unwrap();
    let state = harness.0.lock().unwrap();
    assert_eq!(state.applies, 1);
    assert_eq!(state.confirmations, 1);
    assert_eq!(state.confirmed_flagged, Some(true));
}

/// A read back that doesn't find the message takes the command's usual
/// path for a missing message: retried a few seconds later, not failed,
/// and the retry confirms the write without making it again.
#[tokio::test]
async fn a_message_missing_at_the_read_back_is_retried_not_failed() {
    let harness = Harness::default();
    harness.0.lock().unwrap().missing_reads_after_write = 1;
    let service = MailboxCommandService::new(harness.clone(), harness.clone());
    service.execute_once().await.unwrap();
    {
        let mut state = harness.0.lock().unwrap();
        assert_eq!(state.applies, 1);
        assert_eq!(state.confirmations, 0);
        assert_eq!(state.failures, 0);
        assert_eq!(state.released, Some(5));
        state.claimed = false;
    }
    service.execute_once().await.unwrap();
    let state = harness.0.lock().unwrap();
    assert_eq!(state.applies, 1);
    assert_eq!(state.confirmations, 1);
    assert_eq!(state.failures, 0);
    assert_eq!(state.confirmed_flagged, Some(true));
}

impl MailboxGateway for Harness {
    async fn folders(&self, _: MailboxKey) -> Result<MailFolderCatalog, EmailApiError> {
        Ok(MailFolderCatalog::Folders(vec![]))
    }
    async fn changes(
        &self,
        _: MailboxKey,
        _: &ProviderId,
        _: Option<&StreamToken>,
        _: RoundStart,
    ) -> Result<MailboxChangePage, EmailApiError> {
        Err(EmailApiError::NotFound)
    }
    async fn message(
        &self,
        _: MailboxKey,
        _: &ProviderId,
        _: &[MailFolder],
    ) -> Result<Option<MailboxMessage>, EmailApiError> {
        Ok(None)
    }
    async fn admitted_requests(&self, _: MailboxKey) -> Option<u64> {
        None
    }
}

/// A draft the command flags: `v1` until the write, `v2` after it, or `v3`
/// once its owner has taken the flag off again.
impl MailboxCommandGateway for Harness {
    async fn organization(
        &self,
        _: MailboxKey,
        _: &ProviderId,
        _: &[MailFolder],
    ) -> Result<Option<MailboxOrganization>, EmailApiError> {
        let mut s = self.0.lock().unwrap();
        let written = s.applies > 0;
        if written && s.failing_reads_after_write > 0 {
            s.failing_reads_after_write -= 1;
            return Err(EmailApiError::Transient {
                message: "connection closed".into(),
            });
        }
        if written && s.missing_reads_after_write > 0 {
            s.missing_reads_after_write -= 1;
            return Ok(None);
        }
        let stale = written && s.stale_reads_after_write > 0;
        if stale {
            s.stale_reads_after_write -= 1;
        }
        let (flagged, version) = match (written && !stale, s.owner_unflags_after_write) {
            (false, _) => (false, "v1"),
            (true, false) => (true, "v2"),
            (true, true) => (false, "v3"),
        };
        Ok(Some(MailboxOrganization {
            state: MailboxState {
                is_draft: true,
                is_flagged: flagged,
                ..Default::default()
            },
            folder_id: None,
            tags: vec![],
            version: Some(version.into()),
            is_sent: false,
        }))
    }
    async fn apply(
        &self,
        _: MailboxKey,
        message: &ProviderId,
        _: &MessageAction,
        _: Option<&str>,
    ) -> Result<MessageWriteReceipt, EmailApiError> {
        self.0.lock().unwrap().applies += 1;
        Ok(MessageWriteReceipt {
            id: message.clone(),
            version: Some("v2".into()),
        })
    }
}

#[tokio::test(start_paused = true)]
async fn an_organization_write_records_the_draft_baseline_once_its_mailbox_frees() {
    let h = Harness::default();
    h.0.lock().unwrap().locked_records = 2;
    let started = tokio::time::Instant::now();
    assert!(
        MailboxCommandService::new(h.clone(), h.clone())
            .execute_once()
            .await
            .unwrap()
    );
    assert_eq!(started.elapsed(), 2 * AFTER_PROVIDER_RETRY_DELAY);
    let s = h.0.lock().unwrap();
    assert_eq!(s.applies, 1);
    assert_eq!(s.recorded, Some(("v1".into(), "v2".into())));
    assert_eq!(s.released, Some(0));
}

#[tokio::test(start_paused = true)]
async fn a_write_version_that_stays_locked_gives_up_inside_the_lease() {
    let h = Harness::default();
    h.0.lock().unwrap().locked_records = u32::MAX;
    let started = tokio::time::Instant::now();
    let error = MailboxCommandService::new(h.clone(), h.clone())
        .execute_once()
        .await
        .unwrap_err();
    assert!(error.is_lock_timeout(), "{error:?}");
    assert!(started.elapsed() < std::time::Duration::from_secs(180));
    let s = h.0.lock().unwrap();
    assert_eq!(s.record_attempts, AFTER_PROVIDER_ATTEMPTS);
    assert_eq!(s.applies, 1);
    assert_eq!(s.recorded, None);
    assert_eq!(s.released, Some(30));
}

#[tokio::test]
async fn maintained_command_claim_is_progress_without_provider_work() {
    let h = Harness::default();
    h.0.lock().unwrap().claim_progress = true;
    assert!(
        MailboxCommandService::new(h.clone(), h.clone())
            .execute_once()
            .await
            .unwrap()
    );
    let state = h.0.lock().unwrap();
    assert_eq!(state.applies, 0);
    assert!(!state.claimed);
    assert!(state.released.is_none());
}
