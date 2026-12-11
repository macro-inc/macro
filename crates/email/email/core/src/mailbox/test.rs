use super::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;
use tokio::sync::Mutex;

/// Long enough for any of these operations to finish, short of forever.
const NEVER: Duration = Duration::from_secs(600);

fn lock_timeout() -> MailboxError {
    MailboxError::database(DatabaseFailure::Sqlstate(
        crate::models::error::LOCK_NOT_AVAILABLE.into(),
    ))
}

/// The renewal comes due while the operation's open transaction holds the
/// row the renewal updates, as a message's ingest holds its queue row.
#[tokio::test(start_paused = true)]
async fn a_renewal_waiting_on_the_operations_row_lets_the_operation_finish() {
    let queue_row = Mutex::new(());
    let renewals = AtomicU32::new(0);
    let operation = async {
        let _locked = queue_row.lock().await;
        tokio::time::sleep(Duration::from_secs(45)).await;
        Ok("imported")
    };

    let result = tokio::time::timeout(
        NEVER,
        maintain_lease(operation, || async {
            let _waits = queue_row.lock().await;
            renewals.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }),
    )
    .await;

    assert!(matches!(result, Ok(Ok("imported"))), "{result:?}");
    // The renewal that waited on the row ran once the operation released it.
    assert_eq!(renewals.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn a_renewal_that_times_out_on_a_lock_is_tried_at_the_next_tick() {
    let renewals = AtomicU32::new(0);
    let operation = async {
        tokio::time::sleep(Duration::from_secs(75)).await;
        Ok("imported")
    };

    let result = maintain_lease(operation, || {
        let renewal = renewals.fetch_add(1, Ordering::SeqCst);
        async move {
            if renewal == 0 {
                Err(lock_timeout())
            } else {
                Ok(())
            }
        }
    })
    .await;

    assert!(matches!(result, Ok("imported")), "{result:?}");
    assert_eq!(renewals.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn a_lost_lease_still_cancels_the_operation() {
    let operation = async {
        tokio::time::sleep(Duration::from_secs(45)).await;
        Ok("imported")
    };

    let result = maintain_lease(operation, || async { Err(MailboxError::Stale) }).await;

    assert!(matches!(result, Err(MailboxError::Stale)), "{result:?}");
}

/// The last row of an import, which Graph answers 404 for. Settling it as
/// absent and completing it each hold its queue row longer than a renewal
/// interval, as the completion that queued the whole mailbox's attachment
/// rechecks did; a renewal of its lease waits on that row.
#[derive(Default)]
struct LastImportRow {
    queue_row: Mutex<()>,
    claimed: AtomicBool,
    completed: AtomicBool,
    released: AtomicBool,
}

impl LastImportRow {
    fn lease() -> MessageLease {
        MessageLease {
            mailbox: MailboxKey {
                link_id: Uuid::nil(),
                sync_generation: 1,
                grant_generation: 1,
            },
            provider_id: ProviderId::new("last-import-row").expect("valid provider id"),
            revision: 1,
            lease_id: Uuid::nil(),
            is_import: true,
            attempts: 1,
            unfinished_claims: 0,
            notification: None,
            from_notification: false,
            claim: claim::MessageClaim::Import,
        }
    }

    /// Holds the queue row as an open transaction would.
    async fn hold_row(&self) {
        let _locked = self.queue_row.lock().await;
        tokio::time::sleep(Duration::from_secs(45)).await;
    }
}

impl MailboxSyncRepository for Arc<LastImportRow> {
    async fn renew(&self, lease: SyncLease<'_>) -> Result<(), MailboxError> {
        assert!(matches!(lease, SyncLease::Message(_)));
        let _waits = self.queue_row.lock().await;
        if self.completed.load(Ordering::SeqCst) {
            // Completion deleted the leased row.
            return Err(MailboxError::Stale);
        }
        Ok(())
    }
    async fn claim_catalog(&self, _: Uuid) -> Result<SyncClaim<CatalogLease>, MailboxError> {
        unreachable!("a message read claims no catalog")
    }
    async fn commit_catalog(
        &self,
        _: &CatalogLease,
        _: &[MailFolder],
        _: Option<&[ProviderId]>,
    ) -> Result<Option<ImportCompleted>, MailboxError> {
        unreachable!("a message read commits no catalog")
    }
    async fn release_catalog(&self, _: &CatalogLease, _: SyncRetry) -> Result<(), MailboxError> {
        unreachable!("a message read releases no catalog")
    }
    async fn mark_no_mailbox(&self, _: &CatalogLease) -> Result<u32, MailboxError> {
        unreachable!("a message read marks no mailbox")
    }
    async fn claim_stream(
        &self,
        _: Uuid,
        _: StreamClaim,
    ) -> Result<SyncClaim<StreamLease>, MailboxError> {
        unreachable!("a message read claims no stream")
    }
    async fn commit_page(
        &self,
        _: &StreamLease,
        _: &MailboxChangePage,
        _: PollSchedule,
    ) -> Result<CommittedPage, MailboxError> {
        unreachable!("a message read commits no page")
    }
    async fn reset_stream(&self, _: &StreamLease) -> Result<(), MailboxError> {
        unreachable!("a message read resets no stream")
    }
    async fn open_live_pass(&self, _: &StreamLease) -> Result<(), MailboxError> {
        unreachable!("a message read opens no live pass")
    }
    async fn restart_live_pass(&self, _: &StreamLease) -> Result<(), MailboxError> {
        unreachable!("a message read restarts no live pass")
    }
    async fn release_stream(&self, _: &StreamLease, _: SyncRetry) -> Result<(), MailboxError> {
        unreachable!("a message read releases no stream")
    }
    async fn pace_import(&self, _: &StreamLease, _: u32, _: u32) -> Result<bool, MailboxError> {
        unreachable!("a message read paces no import")
    }
    async fn claim_message(&self, _: Uuid) -> Result<SyncClaim<MessageLease>, MailboxError> {
        if self.claimed.swap(true, Ordering::SeqCst) {
            return Ok(SyncClaim::Idle);
        }
        Ok(SyncClaim::Acquired(LastImportRow::lease()))
    }
    async fn folders(&self, _: MailboxKey) -> Result<Vec<MailFolder>, MailboxError> {
        Ok(Vec::new())
    }
    async fn recoverable_folders(&self, _: MailboxKey) -> Result<Vec<ProviderId>, MailboxError> {
        unreachable!("Graph answers 404 for the row")
    }
    async fn wake_catalog(&self, _: MailboxKey) -> Result<(), MailboxError> {
        unreachable!("Graph answers 404 for the row")
    }
    async fn import_round_started(
        &self,
        _: MailboxKey,
        _: &ProviderId,
    ) -> Result<Option<chrono::DateTime<chrono::Utc>>, MailboxError> {
        unreachable!("Graph answers 404 for the row")
    }
    async fn complete_message(
        &self,
        _: &MessageLease,
    ) -> Result<Option<ImportCompleted>, MailboxError> {
        self.hold_row().await;
        self.completed.store(true, Ordering::SeqCst);
        Ok(None)
    }
    async fn release_message(&self, _: &MessageLease, _: MessageRetry) -> Result<(), MailboxError> {
        self.released.store(true, Ordering::SeqCst);
        Ok(())
    }
}

impl MailboxIngest for Arc<LastImportRow> {
    async fn sender_blocked(&self, _: MailboxKey, _: &str) -> Result<bool, MailboxError> {
        Ok(false)
    }
    async fn ingest_blocked(
        &self,
        _: &MessageLease,
        _: MailboxMessage,
        _: BlockedSenderDestination,
    ) -> Result<(), MailboxError> {
        unreachable!("Graph answers 404 for the row")
    }
    async fn ingest(&self, _: &MessageLease, _: MailboxMessage) -> Result<(), MailboxError> {
        unreachable!("Graph answers 404 for the row")
    }
    async fn absent(&self, _: &MessageLease) -> Result<(), MailboxError> {
        self.hold_row().await;
        Ok(())
    }
    async fn stored(&self, _: &MessageLease) -> Result<bool, MailboxError> {
        unreachable!("the row is import work, not a notified message")
    }
}

/// Answers every message read with Graph's 404.
struct GoneFromGraph;

impl MailboxGateway for Arc<GoneFromGraph> {
    async fn folders(&self, _: MailboxKey) -> Result<MailFolderCatalog, EmailApiError> {
        unreachable!("a message read lists no folders")
    }
    async fn changes(
        &self,
        _: MailboxKey,
        _: &ProviderId,
        _: Option<&StreamToken>,
        _: RoundStart,
    ) -> Result<MailboxChangePage, EmailApiError> {
        unreachable!("a message read reads no folder page")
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

#[tokio::test(start_paused = true)]
async fn the_last_import_row_completes_when_settling_it_outlasts_a_renewal() {
    let row = Arc::new(LastImportRow::default());
    let graph = Arc::new(GoneFromGraph);
    let service = MailboxSyncService::new(row.clone(), graph.clone(), graph, row.clone());

    let result = tokio::time::timeout(NEVER, service.reconcile_once()).await;

    assert!(matches!(result, Ok(Ok(true))), "{result:?}");
    assert!(row.completed.load(Ordering::SeqCst));
    assert!(!row.released.load(Ordering::SeqCst));
}
