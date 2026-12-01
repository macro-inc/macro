//! One folder: SELECT, plan (`onOpen`), the plan's FETCHes, repairs and the
//! checkpoint of the counters the work started from.
use super::*;
use crate::domain::folder_health::{FolderStatus, PhantomFolder};
use crate::domain::sync_core::{FolderPlan, FullScanReason, ScanKind, ScanProgress};

fn phantom_status(status: Option<&MailboxStatus>) -> FolderStatus {
    status.map_or_else(Default::default, |status| FolderStatus {
        uid_validity: status.uid_validity,
        uid_next: status.uid_next,
        messages: status.messages,
    })
}

/// The last UID a scan of `status` covers: SELECT's UIDNEXT - 1, or every UID when
/// the server omitted UIDNEXT (deviation: upstream walks sequence numbers).
pub(super) fn scan_end(status: &MailboxStatus) -> u32 {
    status
        .uid_next
        .map_or(u32::MAX, |next| next.saturating_sub(1))
}

impl Engine {
    #[tracing::instrument(skip_all, name = "imap.sync.folder", fields(
        folder_id = %selected.folder_id,
        folder.decision = tracing::field::Empty,
        folder.reason = tracing::field::Empty,
        folder.rows_fetched = tracing::field::Empty,
        folder.fresh = tracing::field::Empty,
        folder.changed = tracing::field::Empty,
        folder.vanished = tracing::field::Empty,
        folder.relinked = tracing::field::Empty,
        folder.unreadable = tracing::field::Empty,
        folder.pending = tracing::field::Empty,
        folder.windows = tracing::field::Empty,
        folder.overflows = tracing::field::Empty,
        folder.outcome = tracing::field::Empty,
    ), err)]
    pub(super) async fn sync_folder(
        &self,
        account: &mut Account,
        reader: &mut dyn FolderReader,
        caps: &sync_core::ServerCaps,
        selected: SelectedFolder,
        budget: &mut WorkBudget,
        now: DateTime<Utc>,
    ) -> Result<PassOutcome, Error> {
        let span = tracing::Span::current();
        let mut counts = FolderCounts::default();
        let result = self
            .run_folder(account, reader, caps, &selected, budget, &mut counts, now)
            .await;
        counts.record(&span);
        if let Ok(outcome) = &result {
            span.record(
                "folder.outcome",
                match outcome {
                    PassOutcome::Complete => "complete",
                    PassOutcome::Yielded => "yielded",
                },
            );
        }
        result
    }

    #[expect(clippy::too_many_arguments, reason = "the folder pass context")]
    async fn run_folder(
        &self,
        account: &mut Account,
        reader: &mut dyn FolderReader,
        caps: &sync_core::ServerCaps,
        selected: &SelectedFolder,
        budget: &mut WorkBudget,
        counts: &mut FolderCounts,
        now: DateTime<Utc>,
    ) -> Result<PassOutcome, Error> {
        let span = tracing::Span::current();
        let mut folder = account
            .state
            .folders
            .get(&selected.folder_id)
            .cloned()
            .ok_or(Error::NotFound)?;
        let now_ms = now.timestamp_millis();
        let marker = folder.phantom.clone();
        if marker
            .as_ref()
            .is_some_and(|phantom| phantom.skip(phantom_status(selected.status.as_ref()), now_ms))
        {
            span.record("folder.decision", "phantom");
            return Ok(PassOutcome::Complete);
        }
        // A former label feed listed as its own mailbox scans only once its projected
        // rows, keyed like this mailbox's UIDs, are gone.
        if folder.progress.rebuilding {
            if self.repository.retiring(account, &folder.folder.id).await? {
                span.record("folder.decision", "skip");
                span.record("folder.reason", "retiring_projection");
                return Ok(PassOutcome::Yielded);
            }
            folder.progress.rebuilding = false;
        }
        // Rotation: persist the attempt before SELECT, so a folder whose SELECT keeps
        // failing or timing out goes after the others next pass.
        folder.progress.last_pass_at = Some(now);
        self.save_folder(account, folder.clone()).await?;
        let Some(observed) = reader.select(&selected.path).await? else {
            folder.phantom = Some(PhantomFolder::failed(
                marker.as_ref(),
                phantom_status(selected.status.as_ref()),
                now_ms,
            ));
            span.record("folder.decision", "phantom");
            account.state.mark_notification_pending();
            self.save_folder(account, folder).await?;
            return Ok(PassOutcome::Complete);
        };
        if folder.phantom.take().is_some() {
            self.save_folder(account, folder.clone()).await?;
        }
        let Some(epoch) = observed.uid_validity else {
            // Without a valid UIDVALIDITY no UID can be keyed (`tools.js:2508`); the
            // folder is skipped this pass rather than failing the others.
            span.record("folder.decision", "skip");
            span.record("folder.reason", "no_uidvalidity");
            return Ok(PassOutcome::Complete);
        };
        let stored = stored_status(&folder);
        let mut plan = sync_core::plan(&stored, &observed, caps, now);
        span.record("folder.decision", plan.decision());
        if let FolderPlan::Rebuild { .. } = plan {
            folder.uid_validity = epoch;
            account.state.mark_notification_pending();
            folder.messages = None;
            folder.uid_next = None;
            folder.highest_modseq = None;
            folder.last_full_sync = None;
            folder.full_sync_due = None;
            folder.progress = SyncProgress {
                last_pass_at: Some(now),
                ..SyncProgress::default()
            };
            self.repository.reset_folder(account, &folder).await?;
            folder.journal.clear();
            // Identity matching reads epochs from here: the old rows are replaced.
            account
                .state
                .folders
                .insert(folder.folder.id.clone(), folder.clone());
            plan = FolderPlan::FullScan {
                reason: FullScanReason::FirstSync,
            };
        }
        folder.uid_validity = epoch;
        self.follow_feed_epoch(account, &folder).await?;
        let key = FolderKey {
            folder_id: folder.folder.id.clone(),
            uid_validity: epoch,
        };
        let outcome = match plan {
            FolderPlan::Skip(reason) => {
                span.record("folder.reason", reason.as_ref());
                PassOutcome::Complete
            }
            FolderPlan::NewOnly { from_uid } => {
                let start = ScanProgress {
                    after: from_uid.saturating_sub(1),
                    started: observed,
                    kind: ScanKind::NewOnly,
                    window_end: None,
                };
                self.run_scan(
                    account,
                    reader,
                    &mut folder,
                    &key,
                    start,
                    budget,
                    counts,
                    now,
                )
                .await?
            }
            FolderPlan::ChangedSince { modseq } => {
                let outcome = self
                    .changed_since(
                        account,
                        reader,
                        &mut folder,
                        &key,
                        &observed,
                        modseq,
                        budget,
                        counts,
                        now,
                    )
                    .await?;
                if outcome == PassOutcome::Complete {
                    self.checkpoint_counters(&mut folder, &observed);
                }
                outcome
            }
            FolderPlan::FullScan { reason } => {
                span.record("folder.reason", reason.as_ref());
                // Any full scan pays an owed rescan; a new incomplete window owes another.
                folder.progress.rescan_required = false;
                let start = ScanProgress {
                    after: 0,
                    started: observed,
                    kind: ScanKind::Full,
                    window_end: None,
                };
                self.run_scan(
                    account,
                    reader,
                    &mut folder,
                    &key,
                    start,
                    budget,
                    counts,
                    now,
                )
                .await?
            }
            FolderPlan::Resume(scan) => {
                span.record("folder.reason", scan.kind.as_str());
                match scan.kind {
                    ScanKind::Full | ScanKind::NewOnly => {
                        self.run_scan(
                            account,
                            reader,
                            &mut folder,
                            &key,
                            scan,
                            budget,
                            counts,
                            now,
                        )
                        .await?
                    }
                    ScanKind::ChangedSince { modseq } => {
                        self.changed_windows(
                            account,
                            reader,
                            &mut folder,
                            &key,
                            scan,
                            modseq,
                            budget,
                            counts,
                            now,
                        )
                        .await?
                    }
                }
            }
            FolderPlan::Rebuild { .. } => return Err(Error::Invalid),
        };
        let repaired = self
            .repair(account, reader, &mut folder, &key, budget, counts, now)
            .await?;
        if outcome == PassOutcome::Complete && !matches!(plan, FolderPlan::Skip(_)) {
            self.repository.checkpoint(account, &folder).await?;
        } else {
            self.save_folder(account, folder.clone()).await?;
        }
        folder.journal.clear();
        account
            .state
            .folders
            .insert(folder.folder.id.clone(), folder);
        Ok(
            if outcome == PassOutcome::Yielded || repaired == PassOutcome::Yielded {
                PassOutcome::Yielded
            } else {
                PassOutcome::Complete
            },
        )
    }

    /// Run or continue UID windows from `start`, recording the position with every
    /// window from the first, so a budget cut resumes as the same plan. On completion
    /// the counters it started from are checkpointed; a full scan also restarts the
    /// timer.
    #[expect(clippy::too_many_arguments, reason = "the folder pass context")]
    async fn run_scan(
        &self,
        account: &mut Account,
        reader: &mut dyn FolderReader,
        folder: &mut FolderState,
        key: &FolderKey,
        start: ScanProgress,
        budget: &mut WorkBudget,
        counts: &mut FolderCounts,
        now: DateTime<Utc>,
    ) -> Result<PassOutcome, Error> {
        folder.progress.scan = Some(start);
        let outcome = self
            .scan_windows(account, reader, folder, key, start, budget, counts, now)
            .await?;
        if outcome == PassOutcome::Complete {
            self.checkpoint_counters(folder, &start.started);
            folder.progress.scan = None;
            if start.kind == ScanKind::Full {
                folder.last_full_sync = Some(now);
                folder.full_sync_due = Some(sync_core::full_sync_due(now, jitter_unit()));
            }
        }
        Ok(outcome)
    }

    /// Checkpoint SELECT's counters, never later ones: what changed during the pass
    /// is detected again by the next one.
    pub(super) fn checkpoint_counters(&self, folder: &mut FolderState, observed: &MailboxStatus) {
        folder.uid_next = observed.uid_next;
        folder.messages = Some(observed.messages);
        folder.highest_modseq = observed.highest_modseq;
        folder.folder.total_items = Some(observed.messages);
    }

    /// Persist folder metadata and progress without touching its counters.
    pub(super) async fn save_folder(
        &self,
        account: &mut Account,
        folder: FolderState,
    ) -> Result<(), Error> {
        let id = folder.folder.id.clone();
        self.repository
            .apply(
                account,
                PageCommit {
                    folders: vec![folder.clone()],
                    ..PageCommit::default()
                },
                Utc::now(),
            )
            .await?;
        account.state.folders.insert(id, folder);
        Ok(())
    }

    /// Refetch rows a reply left incomplete: pending headers and stale flags when
    /// `repair_due` is due, unreadable headers when `unreadable_due` is. Rows are read
    /// with a continuing UID key, so rows that stay unreadable never hide later ones.
    /// Runs on any plan, so an equal HIGHESTMODSEQ cannot strand them (deviation:
    /// upstream has no such rows).
    #[expect(clippy::too_many_arguments, reason = "the folder pass context")]
    async fn repair(
        &self,
        account: &mut Account,
        reader: &mut dyn FolderReader,
        folder: &mut FolderState,
        key: &FolderKey,
        budget: &mut WorkBudget,
        counts: &mut FolderCounts,
        now: DateTime<Utc>,
    ) -> Result<PassOutcome, Error> {
        let soon = folder.progress.repair_due.is_some_and(|due| due <= now);
        let unreadable = folder.progress.unreadable_due.is_some_and(|due| due <= now);
        if !soon && !unreadable {
            return Ok(PassOutcome::Complete);
        }
        // Continue where the last round stopped, so a budget-sized prefix of rows that
        // stay owed cannot hold the rest back.
        let mut after = folder.progress.repair_after.unwrap_or(0);
        loop {
            if budget.exhausted(reader) {
                // The due times stay due and the cursor is stored with the folder.
                folder.progress.repair_after = Some(after);
                return Ok(PassOutcome::Yielded);
            }
            let rows = self
                .repository
                .read_repairs(
                    account,
                    key,
                    after,
                    u32::try_from(sync_core::HEADER_BATCH_MAX).unwrap_or(u32::MAX),
                    unreadable,
                )
                .await?;
            let Some(last) = rows.last() else {
                break;
            };
            let batch_start = after;
            after = last.uid;
            budget.spend_window();
            let stale = rows
                .iter()
                .filter(|row| row.reason.is_none())
                .map(|row| row.uid)
                .collect::<Vec<_>>();
            let headers = rows
                .iter()
                .filter(|row| row.reason.is_some())
                .map(|row| row.uid)
                .collect::<Vec<_>>();
            if !stale.is_empty()
                && self
                    .refresh_flags(account, reader, folder, key, &stale, budget, counts, now)
                    .await?
                    == PassOutcome::Yielded
            {
                folder.progress.repair_after = Some(batch_start);
                return Ok(PassOutcome::Yielded);
            }
            if !headers.is_empty()
                && self
                    .fetch_headers(account, reader, folder, key, &headers, budget, counts, now)
                    .await?
                    == PassOutcome::Yielded
            {
                folder.progress.repair_after = Some(batch_start);
                return Ok(PassOutcome::Yielded);
            }
        }
        // The round reached the end: the next one starts again from the first UID.
        folder.progress.repair_after = None;
        // Still owed after a full round: pending and stale rows the server keeps
        // answering incompletely wait a poll interval, unreadable headers
        // `UNREADABLE_RETRY`.
        let owed = self.repository.owed_repairs(account, key).await?;
        folder.progress.repair_due = owed.soon.then_some(now + sync_core::FOLDER_POLL_INTERVAL);
        if unreadable || !owed.unreadable {
            folder.progress.unreadable_due =
                owed.unreadable.then_some(now + sync_core::UNREADABLE_RETRY);
        }
        Ok(PassOutcome::Complete)
    }
}
