//! The synchronization driver. Decisions live in `sync_core`; these modules move data
//! between the two ports and keep every pass bounded:
//!
//! - this file: one pass over a scope (STATUS precheck, ordering, budgets, health);
//! - `catalog`: folder metadata, removals and Gmail feed epochs;
//! - `maintenance`: bounded, fenced retirement and expiry, run before folder work;
//! - `folder`: one folder's plan, checkpoint and repairs;
//! - `scan`: UID windows (full scans and new mail) and the CHANGEDSINCE stream;
//! - `headers`: header FETCHes for pending UIDs in bounded sub-batches;
//! - `arrivals`, `departures`, `changes`: what one page does to the index;
//! - `gmail_feeds`: label feed projection and backfill;
//! - `page_write`: the per-page write set, its journal entries and wake intent.
use super::*;
use crate::domain::sync_core::{
    self, MailboxStatus, Precheck, StoredStatus,
    identity::{CandidateState, Locator},
};

mod arrivals;
mod catalog;
mod changes;
mod departures;
mod folder;
mod gmail_feeds;
mod headers;
mod maintenance;
mod page_write;
mod scan;

use page_write::PageWrite;

/// Wall-clock work one pass may do before yielding the rest to the next round.
pub(crate) const PASS_WORK_BUDGET: std::time::Duration =
    SYNC_ROUND_BUDGET.saturating_sub(std::time::Duration::from_secs(60));

/// Session transfer allowance kept for the work after a yield: the logout and the
/// next folder's SELECT. Bounded work starts only with more left than this.
const TRANSFER_RESERVE: usize = 16 * 1024 * 1024;

/// Work budgets of one pass. Defaults are the production constants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SyncLimits {
    /// UID windows (or CHANGEDSINCE chunks, header batches and repair batches) one
    /// folder may spend per pass.
    pub(crate) folder_window_budget: u32,
    /// Exact-UID FETCH attempts (header batches, their halves, presence and flag
    /// refetches) one folder may issue per pass.
    pub(crate) exact_attempt_budget: u32,
    /// All Mail rows one Gmail feed backfill batch projects.
    pub(crate) backfill_batch: u32,
    /// Backfill batches per pass across all feeds.
    pub(crate) backfill_batches_per_pass: u32,
    /// Wall-clock work one pass may do; every read's absolute deadline.
    pub(crate) pass_work_budget: std::time::Duration,
}
impl Default for SyncLimits {
    fn default() -> Self {
        Self {
            folder_window_budget: sync_core::FOLDER_WINDOW_BUDGET,
            exact_attempt_budget: 4 * sync_core::FOLDER_WINDOW_BUDGET,
            backfill_batch: 500,
            backfill_batches_per_pass: sync_core::FOLDER_WINDOW_BUDGET,
            pass_work_budget: PASS_WORK_BUDGET,
        }
    }
}

/// What the STATUS phase found.
pub(super) struct Prechecked {
    selected: Vec<SelectedFolder>,
    outcome: PassOutcome,
    /// A STATUS failed: the session is replaced before any SELECT.
    broken: bool,
}

/// Longest one STATUS may take before the folder counts as failed for the pass.
const STATUS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// Whether a pass finished its scope or yielded work to the next round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PassOutcome {
    /// Every selected folder finished.
    Complete,
    /// A budget ran out; the actor runs another round at once.
    Yielded,
}

/// Work one folder may do in this pass.
pub(super) struct WorkBudget {
    deadline: tokio::time::Instant,
    windows_left: u32,
    exact_left: u32,
}

impl WorkBudget {
    fn for_folder(deadline: tokio::time::Instant, limits: &SyncLimits) -> Self {
        Self {
            deadline,
            windows_left: limits.folder_window_budget,
            exact_left: limits.exact_attempt_budget,
        }
    }
    /// Charge one exact-UID FETCH attempt.
    fn spend_exact(&mut self) {
        self.exact_left = self.exact_left.saturating_sub(1);
    }
    /// Whether one more exact-UID FETCH attempt may start: attempts and time left,
    /// and room in the session allowance for its worst-case response plus the reserve.
    /// A header attempt also leaves one attempt for the presence check of UIDs its
    /// reply may omit, so an omission is classified rather than refetched forever.
    fn can_fetch_exact(&self, reader: &dyn FolderReader, headers: bool) -> bool {
        self.exact_left > u32::from(headers)
            && tokio::time::Instant::now() < self.deadline
            && self.room(reader, headers)
    }
    /// Room in the session allowance for one worst-case response plus the reserve.
    fn room(&self, reader: &dyn FolderReader, headers: bool) -> bool {
        reader.transfer_left()
            >= reader
                .response_limit(headers)
                .saturating_add(TRANSFER_RESERVE)
    }
    /// After a chunk of an exact FETCH: whether the FETCH may go on. Another queued
    /// attempt (a half, a lone UID's metadata, the next sub-batch) needs time, an
    /// attempt and transfer room, and is charged here, before its command; a FETCH
    /// with nothing queued always goes on, so a completed reply is always classified.
    fn grant_next(&mut self, reader: &dyn FolderReader, rows: &FetchedRows, headers: bool) -> bool {
        if !rows.attempt_done || !rows.more_attempts {
            return true;
        }
        if !self.can_fetch_exact(reader, headers) {
            return false;
        }
        self.spend_exact();
        true
    }
    /// Charge one bounded unit of work, also one that was abandoned and retried.
    fn spend_window(&mut self) {
        self.windows_left = self.windows_left.saturating_sub(1);
    }
    /// Out of windows, time, or session transfer headroom.
    fn exhausted(&self, reader: &dyn FolderReader) -> bool {
        self.windows_left == 0 || self.out_of_time(reader)
    }
    /// Out of time or session transfer headroom: the work a paid window still owes
    /// (its header batches) stops only here.
    fn out_of_time(&self, reader: &dyn FolderReader) -> bool {
        tokio::time::Instant::now() >= self.deadline || reader.transfer_left() < TRANSFER_RESERVE
    }
}

/// Counts recorded on a folder span, also when the folder fails part-way.
/// `rows_fetched` counts FETCH rows received from the server, including header
/// replies; the others count UIDs the index changed.
#[derive(Default)]
pub(super) struct FolderCounts {
    rows_fetched: u32,
    fresh: u32,
    changed: u32,
    vanished: u32,
    relinked: u32,
    unreadable: u32,
    pending: u32,
    windows: u32,
    overflows: u32,
}

impl FolderCounts {
    fn record(&self, span: &tracing::Span) {
        span.record("folder.rows_fetched", self.rows_fetched);
        span.record("folder.fresh", self.fresh);
        span.record("folder.changed", self.changed);
        span.record("folder.vanished", self.vanished);
        span.record("folder.relinked", self.relinked);
        span.record("folder.unreadable", self.unreadable);
        span.record("folder.pending", self.pending);
        span.record("folder.windows", self.windows);
        span.record("folder.overflows", self.overflows);
    }
    fn fetched(&mut self, rows: usize) {
        self.rows_fetched = self
            .rows_fetched
            .saturating_add(u32::try_from(rows).unwrap_or(u32::MAX));
    }
}

fn stored_status(folder: &FolderState) -> StoredStatus {
    StoredStatus {
        status: folder.messages.map(|messages| MailboxStatus {
            uid_validity: folder.uid_validity,
            uid_next: folder.uid_next,
            messages,
            highest_modseq: folder.highest_modseq,
        }),
        last_full_sync: folder.last_full_sync,
        full_sync_due: folder.full_sync_due,
        scan: folder.progress.scan,
        rescan_required: folder.progress.rescan_required,
        repair_due: folder.progress.repair_due,
        unreadable_due: folder.progress.unreadable_due,
    }
}

/// Whether the STATUS counters already show an expunge; such folders run first in
/// a pass so that a move's source vanishes before its destination arrives.
fn shows_deletion(stored: &StoredStatus, status: &MailboxStatus) -> bool {
    stored.status.is_some_and(|previous| {
        i64::from(status.uid_next.map_or(0, UidNext::get))
            - i64::from(previous.uid_next.map_or(0, UidNext::get))
            != i64::from(status.messages) - i64::from(previous.messages)
    })
}

fn jitter_unit() -> f64 {
    f64::from(u16::try_from(Uuid::now_v7().as_u128() % 10_000).unwrap_or(0)) / 10_000.0
}

fn locator(location: &Location) -> Locator {
    Locator {
        folder_id: location.folder_id.clone(),
        uid_validity: location.uid_validity,
        uid: location.uid,
    }
}

/// How a stored location takes part in identity matching. A live row of a replaced
/// epoch or a removed folder is already gone on the server; maintenance retires it
/// later, and until then it counts as vanished now.
fn candidate_state(
    location: &Location,
    folders: &BTreeMap<FolderId, FolderState>,
    now: DateTime<Utc>,
) -> CandidateState {
    if let Some(since) = location.vanished_at {
        return CandidateState::PendingVanish { since };
    }
    if location.uid.is_none() {
        return CandidateState::MovePlaceholder {
            reserved_at: location.fresh_since.unwrap_or(now),
        };
    }
    let current = folders
        .get(&location.folder_id)
        .is_some_and(|folder| folder.uid_validity == location.uid_validity);
    if current {
        CandidateState::Live {
            fresh_since: location.fresh_since,
        }
    } else {
        CandidateState::PendingVanish { since: now }
    }
}

/// A folder whose STATUS asks for a SELECT.
pub(super) struct SelectedFolder {
    folder_id: FolderId,
    path: String,
    status: Option<MailboxStatus>,
    shows_deletion: bool,
    last_pass_at: Option<DateTime<Utc>>,
}

/// A folder not attempted for this long goes ahead of deletion-showing folders, so
/// one that keeps failing or timing out cannot hold the others back.
const STARVATION_AGE: chrono::Duration = chrono::Duration::minutes(10);

impl SelectedFolder {
    /// Pass order: starved folders, then deletion-showing ones (a move's source
    /// vanishes before its destination arrives), then the least recently attempted.
    fn order(&self, now: DateTime<Utc>) -> (u8, Option<DateTime<Utc>>) {
        let starved = self
            .last_pass_at
            .is_none_or(|attempted| attempted + STARVATION_AGE <= now);
        let class = if starved && self.last_pass_at.is_some() {
            0
        } else if self.shows_deletion {
            1
        } else {
            2
        };
        (class, self.last_pass_at)
    }
}

impl Engine {
    /// One synchronization pass over `scope`, deciding each folder like EmailEngine's
    /// `syncOnce` (`mailbox.js:892`) and `onOpen` (`mailbox.js:2215`), within
    /// `PASS_WORK_BUDGET` and each folder's window budget.
    #[tracing::instrument(skip_all, name = "imap.sync.pass", fields(
        link_id = %account.binding.link_id,
        sync.scope = scope.as_ref(),
        sync.folders_checked = tracing::field::Empty,
        sync.folders_selected = tracing::field::Empty,
        sync.retired = tracing::field::Empty,
        sync.expired = tracing::field::Empty,
        sync.unreadable = tracing::field::Empty,
        sync.outcome = tracing::field::Empty,
    ), err)]
    pub(super) async fn sync_pass(
        &self,
        account: &mut Account,
        scope: &SyncScope,
        now: DateTime<Utc>,
    ) -> Result<PassOutcome, Error> {
        let deadline = tokio::time::Instant::now() + self.sync_limits.pass_work_budget;
        // Due cleanup needs only the index: it runs even when login or LIST fail.
        let mut outcome = self.maintain(account, now, deadline).await?;
        let credentials = self
            .cipher
            .decrypt(
                account.binding.link_id,
                &account.user_id,
                &account.ciphertext,
            )
            .await?;
        let mut preferences = match &self.settings {
            Some(settings) => settings.preferences(account.binding).await?,
            None => crate::domain::account_settings::FolderPreferences::default(),
        };
        let mut reader = self.transport.open_folders(&credentials).await?;
        reader.set_deadline(deadline);
        let result = async {
            let span = tracing::Span::current();
            let catalog = reader.catalog(&preferences).await?;
            preferences.retain_listed(catalog.iter().map(|entry| entry.folder.id.as_str()));
            self.merge_catalog(account, &catalog).await?;
            let caps = reader.caps();
            let checked = self
                .precheck_folders(account, reader.as_mut(), &catalog, scope, deadline, now)
                .await?;
            if checked.outcome == PassOutcome::Yielded {
                outcome = PassOutcome::Yielded;
            }
            if checked.broken {
                reader = self.transport.open_folders(&credentials).await?;
                reader.set_deadline(deadline);
            }
            let mut selected = checked.selected;
            selected.sort_by_key(|entry| entry.order(now));
            for entry in selected {
                if tokio::time::Instant::now() >= deadline {
                    outcome = PassOutcome::Yielded;
                    break;
                }
                let mut budget = WorkBudget::for_folder(deadline, &self.sync_limits);
                if self
                    .sync_folder(account, reader.as_mut(), &caps, entry, &mut budget, now)
                    .await?
                    == PassOutcome::Yielded
                {
                    outcome = PassOutcome::Yielded;
                }
            }
            if self.backfill_feeds(account, deadline, now).await? == PassOutcome::Yielded {
                outcome = PassOutcome::Yielded;
            }
            // Again after folder work: rows a reset or removal replaced this pass are
            // retired before readers see two incarnations.
            if self.maintain(account, now, deadline).await? == PassOutcome::Yielded {
                outcome = PassOutcome::Yielded;
            }
            let unreadable = self.repository.unreadable_count(account).await?;
            span.record("sync.unreadable", unreadable);
            if account.state.unreadable_messages != unreadable {
                account.state.unreadable_messages = unreadable;
                account.state.mark_notification_pending();
                self.repository.save_health(account).await?;
            }
            span.record(
                "sync.outcome",
                match outcome {
                    PassOutcome::Complete => "complete",
                    PassOutcome::Yielded => "yielded",
                },
            );
            Ok(outcome)
        }
        .await;
        match result {
            Ok(outcome) => {
                // The pass is saved. Some servers close without answering LOGOUT;
                // that must not turn a completed pass into a failed round.
                if let Err(error) = reader.logout().await {
                    tracing::debug!(
                        ?error,
                        "IMAP peer ended the session before LOGOUT completed"
                    );
                }
                Ok(outcome)
            }
            Err(error) => Err(error),
        }
    }

    /// STATUS each scanned folder in scope (`syncOnce`); a folder whose counters
    /// and owed work allow it is skipped without a SELECT, on its own span.
    async fn precheck_folders(
        &self,
        account: &mut Account,
        reader: &mut dyn FolderReader,
        catalog: &[CatalogFolder],
        scope: &SyncScope,
        deadline: tokio::time::Instant,
        now: DateTime<Utc>,
    ) -> Result<Prechecked, Error> {
        let span = tracing::Span::current();
        let mut physical = catalog
            .iter()
            .filter(|entry| entry.physical && scope.includes(entry.folder.id.as_str()))
            .collect::<Vec<_>>();
        // STATUS the least recently checked first: every completed attempt, successful
        // or not, advances the folder's STATUS cursor, so a slow prefix rotates too; one
        // the slice cut off keeps its place and goes first.
        physical.sort_by_key(|entry| {
            account
                .state
                .folders
                .get(&entry.folder.id)
                .and_then(|folder| folder.progress.status_checked_at)
        });
        // The STATUS phase takes at most half of what the pass has left, so SELECT and
        // FETCH always have the rest; folders it did not reach go first next pass.
        let started = tokio::time::Instant::now();
        let status_deadline = started + deadline.saturating_duration_since(started) / 2;
        let mut selected = Vec::new();
        let mut checked = Vec::new();
        let mut outcome = PassOutcome::Complete;
        let mut broken = false;
        for entry in &physical {
            if tokio::time::Instant::now() >= status_deadline {
                outcome = PassOutcome::Yielded;
                break;
            }
            // The first STATUS of the phase has its full 30 seconds (within the pass),
            // so a folder a slice cut off last time is not cut again; later ones get
            // what the slice has left.
            let limit_end = if checked.is_empty() {
                deadline
            } else {
                status_deadline
            };
            let left = limit_end.saturating_duration_since(tokio::time::Instant::now());
            let limit = left.min(STATUS_TIMEOUT);
            let attempt = tokio::time::timeout(limit, reader.status(&entry.path)).await;
            // Cut off by the slice or the pass rather than its own limit: the folder
            // keeps its place, so it goes first next pass. A real failure rotates.
            if attempt.is_err() && limit < STATUS_TIMEOUT {
                tracing::warn!(folder_id = %entry.folder.id, "IMAP STATUS cut off by the pass slice");
                outcome = PassOutcome::Yielded;
                broken = true;
                break;
            }
            let mut folder = account
                .state
                .folders
                .get(&entry.folder.id)
                .cloned()
                .ok_or(Error::NotFound)?;
            folder.progress.status_checked_at = Some(now);
            account
                .state
                .folders
                .insert(entry.folder.id.clone(), folder.clone());
            checked.push(folder);
            let status = match attempt {
                Ok(Ok(status)) => status,
                failed => {
                    // Stop here: the session is not trusted after a failed command.
                    // Folders already checked still run on a fresh session.
                    let error = match failed {
                        Ok(Err(error)) => error,
                        _ => Error::ConnectionTimedOut,
                    };
                    tracing::warn!(error = ?error, folder_id = %entry.folder.id, "IMAP STATUS failed");
                    outcome = PassOutcome::Yielded;
                    broken = true;
                    break;
                }
            };
            let folder = account
                .state
                .folders
                .get(&entry.folder.id)
                .ok_or(Error::NotFound)?;
            let stored = stored_status(folder);
            let precheck = match &status {
                Some(status) => sync_core::precheck(&stored, status, now, false),
                None => Precheck::Select,
            };
            if precheck == Precheck::Unchanged {
                tracing::info_span!(
                    "imap.sync.folder",
                    folder_id = %entry.folder.id,
                    folder.decision = "skip",
                    folder.reason = "status_unchanged",
                )
                .in_scope(|| {});
                continue;
            }
            selected.push(SelectedFolder {
                folder_id: entry.folder.id.clone(),
                path: entry.path.clone(),
                shows_deletion: status
                    .as_ref()
                    .is_some_and(|status| shows_deletion(&stored, status)),
                status,
                last_pass_at: folder.progress.last_pass_at,
            });
        }
        // A phase that reached every folder needs no rotation, so a quiet pass writes
        // nothing; a cut or failed one stores the cursors it advanced, in one write.
        if outcome == PassOutcome::Yielded && !checked.is_empty() {
            self.repository
                .apply(
                    account,
                    PageCommit {
                        folders: checked,
                        ..PageCommit::default()
                    },
                    Utc::now(),
                )
                .await?;
        }
        span.record("sync.folders_checked", physical.len());
        span.record("sync.folders_selected", selected.len());
        Ok(Prechecked {
            selected,
            outcome,
            broken,
        })
    }
}
