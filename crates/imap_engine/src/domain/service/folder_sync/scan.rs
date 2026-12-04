//! UID windows and the CHANGEDSINCE stream. A window holds at most
//! `WINDOW_ROW_LIMIT` server rows: an overflowing FETCH is abandoned and narrowed,
//! and absences are inferred only from a window the server answered completely.
use super::*;
use crate::domain::sync_core::{ScanCursor, ScanKind, ScanProgress, ServerPage, UidRange};

/// New mail up to this many UIDs is fetched with headers in the window FETCH itself.
const INLINE_HEADER_ARRIVALS: u32 = 50;

/// One window FETCH attempt read to its end.
#[derive(Default)]
struct WindowAttempt {
    page: ServerPage,
    headers: FetchedRows,
    /// Past `WINDOW_ROW_LIMIT` or its response limit: abandoned, a sample only.
    overflow: bool,
    /// Dropped at the pass deadline: a sample only.
    cut: bool,
}

impl Engine {
    /// `sync-operations.js:1008` runFullSync in UID windows from `start`, or new mail
    /// only from `start.after + 1` (`runPartialSync` without CONDSTORE). The position
    /// is stored with every window's commit, so a budget-cut pass resumes. Every
    /// attempt is charged to the budget, abandoned overflowing FETCHes included. A
    /// window narrowed after an overflow or a deadline cut keeps its narrowed end in
    /// the stored position, so a later round never retries the wider window.
    #[expect(clippy::too_many_arguments, reason = "the folder pass context")]
    pub(super) async fn scan_windows(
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
        let full_scan = start.kind == ScanKind::Full;
        let end = super::folder::scan_end(&start.started);
        let mut inline = !full_scan && end.saturating_sub(start.after) <= INLINE_HEADER_ARRIVALS;
        let mut cursor = ScanCursor {
            after: start.after,
            end,
            remaining_messages: start.started.messages,
        };
        let mut window_end = start.window_end;
        loop {
            if budget.exhausted(reader) {
                return Ok(PassOutcome::Yielded);
            }
            let Some(mut range) = self.next_window(account, key, cursor, window_end).await? else {
                return Ok(PassOutcome::Complete);
            };
            let (page, headers) = loop {
                budget.spend_window();
                // Headers inline only with room for a header-sized response; else the
                // window takes metadata and owed headers are fetched exactly.
                let with_headers = inline && budget.room(reader, true);
                let attempt = self
                    .fetch_window(reader, range, with_headers, counts)
                    .await?;
                if !attempt.overflow && !attempt.cut {
                    break (attempt.page, attempt.headers);
                }
                if attempt.overflow {
                    counts.overflows += 1;
                }
                if with_headers && attempt.overflow {
                    // Too large with headers: fetch metadata, then headers in isolated batches.
                    inline = false;
                } else if range.first == range.last {
                    if attempt.cut {
                        return Ok(PassOutcome::Yielded);
                    }
                    // One UID's metadata overflowed its response budget.
                    return Err(Error::Throttled);
                } else {
                    let seen = attempt
                        .page
                        .rows
                        .iter()
                        .map(|row| row.uid)
                        .collect::<Vec<_>>();
                    range = sync_core::narrow_window(range, &seen);
                    window_end = Some(range.last);
                    folder.progress.scan = Some(ScanProgress {
                        after: cursor.after,
                        window_end,
                        ..start
                    });
                    // Commit the narrowed end before the narrowed FETCH, so an
                    // error in it or later in the folder cannot widen it again.
                    self.save_folder(account, folder.clone()).await?;
                }
                if budget.exhausted(reader) {
                    // Nothing of the abandoned window is kept; the stored position
                    // holds, with the narrowed end.
                    return Ok(PassOutcome::Yielded);
                }
            };
            counts.windows += 1;
            window_end = None;
            let returned = u32::try_from(page.rows.len()).unwrap_or(u32::MAX);
            let stored = self.repository.read_range(account, key, range).await?;
            let diff = sync_core::reconcile_page(&page, &stored, range, true);
            if page.unidentified > 0 {
                // A row without a UID could be any stored row: nothing vanished here,
                // and the folder owes a full comparison.
                folder.progress.rescan_required = true;
            }
            folder.progress.scan = Some(ScanProgress {
                after: range.last.get(),
                window_end: None,
                ..start
            });
            let fresh = self
                .apply_page(
                    account,
                    folder,
                    key,
                    diff,
                    inline.then_some(&headers),
                    counts,
                    now,
                )
                .await?;
            if !fresh.is_empty()
                && self
                    .fetch_headers(account, reader, folder, key, &fresh, budget, counts, now)
                    .await?
                    == PassOutcome::Yielded
            {
                return Ok(PassOutcome::Yielded);
            }
            cursor = ScanCursor {
                after: range.last.get(),
                end,
                remaining_messages: cursor.remaining_messages.saturating_sub(returned),
            };
        }
    }

    /// The next window above `cursor`, no wider than a stored narrowed end.
    async fn next_window(
        &self,
        account: &Account,
        key: &FolderKey,
        cursor: ScanCursor,
        window_end: Option<Uid>,
    ) -> Result<Option<UidRange>, Error> {
        let index_end = self
            .repository
            .window_end(account, key, cursor.after, sync_core::FETCH_BATCH_SIZE)
            .await?;
        Ok(
            sync_core::get_fetch_range(cursor, index_end).map(|mut range| {
                if let Some(end) = window_end.filter(|end| *end >= range.first) {
                    range.last = range.last.min(end);
                }
                range
            }),
        )
    }

    /// One window FETCH, read in chunks: its rows, any inline headers, and whether it
    /// overflowed or was cut at the deadline and abandoned.
    async fn fetch_window(
        &self,
        reader: &mut dyn FolderReader,
        range: UidRange,
        headers: bool,
        counts: &mut FolderCounts,
    ) -> Result<WindowAttempt, Error> {
        self.window_attempt(reader, range, headers, None, counts)
            .await
    }

    /// Read one window FETCH to its end, overflow or cut.
    async fn window_attempt(
        &self,
        reader: &mut dyn FolderReader,
        range: UidRange,
        headers: bool,
        changed_since: Option<ModSeq>,
        counts: &mut FolderCounts,
    ) -> Result<WindowAttempt, Error> {
        reader
            .fetch(
                FetchSet::Window(range),
                FetchItems { headers },
                changed_since,
            )
            .await?;
        let mut attempt = WindowAttempt::default();
        while let Some(rows) = reader.next_rows(sync_core::SYNC_CHUNK_SIZE).await? {
            counts.fetched(rows.page.rows.len());
            attempt.page.unidentified += rows.page.unidentified;
            attempt.page.rows.extend(rows.page.rows);
            attempt.headers.headers.extend(rows.headers);
            attempt.headers.oversized.extend(rows.oversized);
            attempt.overflow |= rows.overflow;
            attempt.cut |= rows.cut;
        }
        Ok(attempt)
    }

    /// `sync-operations.js:639` runPartialSync with CONDSTORE: one
    /// `UID FETCH 1:<end> (...) (CHANGEDSINCE n)` read in `SYNC_CHUNK_SIZE` chunks, each
    /// charged to the budget, with the time and transfer limits checked before every
    /// chunk and every read bounded by the pass deadline. No deletion is inferred.
    /// New UIDs are recorded as pending rows and fetched by the repair; a row without
    /// FLAGS marks its location stale; a row without a UID asks for a full scan. The
    /// restart plan is stored before the command is sent: whatever stops the stream
    /// (the budget, a cut at the deadline, a read error, the round's cancellation),
    /// the sweep continues as bounded windows (`changed_windows`), never as this
    /// stream again.
    #[expect(clippy::too_many_arguments, reason = "the folder pass context")]
    pub(super) async fn changed_since(
        &self,
        account: &mut Account,
        reader: &mut dyn FolderReader,
        folder: &mut FolderState,
        key: &FolderKey,
        observed: &MailboxStatus,
        modseq: ModSeq,
        budget: &mut WorkBudget,
        counts: &mut FolderCounts,
        now: DateTime<Utc>,
    ) -> Result<PassOutcome, Error> {
        let range = UidRange {
            first: Uid::MIN,
            last: Uid::new(super::folder::scan_end(observed)).unwrap_or(Uid::MIN),
        };
        folder.progress.scan = Some(ScanProgress {
            after: 0,
            started: *observed,
            kind: ScanKind::ChangedSince { modseq },
            window_end: None,
        });
        self.save_folder(account, folder.clone()).await?;
        reader
            .fetch(
                FetchSet::Stream(range),
                FetchItems { headers: false },
                Some(modseq),
            )
            .await?;
        loop {
            if budget.exhausted(reader) {
                reader.abandon().await?;
                return Ok(PassOutcome::Yielded);
            }
            let Some(rows) = reader.next_rows(sync_core::SYNC_CHUNK_SIZE).await? else {
                folder.progress.scan = None;
                return Ok(PassOutcome::Complete);
            };
            budget.spend_window();
            counts.fetched(rows.page.rows.len());
            if rows.cut {
                return Ok(PassOutcome::Yielded);
            }
            self.apply_changed(account, folder, key, range, rows, counts, now)
                .await?;
        }
    }

    /// Continue a CHANGEDSINCE sweep that ran out of budget or failed: the rest of the
    /// folder up to the UIDNEXT it started from, in bounded `Window` FETCHes (at most
    /// `WINDOW_ROW_LIMIT` rows, abandoned and narrowed past it or at a deadline cut,
    /// every attempt charged), each `CHANGEDSINCE modseq`, with the position and any
    /// narrowed end stored after every window.
    #[expect(clippy::too_many_arguments, reason = "the folder pass context")]
    pub(super) async fn changed_windows(
        &self,
        account: &mut Account,
        reader: &mut dyn FolderReader,
        folder: &mut FolderState,
        key: &FolderKey,
        start: ScanProgress,
        modseq: ModSeq,
        budget: &mut WorkBudget,
        counts: &mut FolderCounts,
        now: DateTime<Utc>,
    ) -> Result<PassOutcome, Error> {
        let end = super::folder::scan_end(&start.started);
        let mut cursor = ScanCursor {
            after: start.after,
            end,
            remaining_messages: start.started.messages,
        };
        let mut window_end = start.window_end;
        loop {
            if budget.exhausted(reader) {
                return Ok(PassOutcome::Yielded);
            }
            let Some(mut range) = self.next_window(account, key, cursor, window_end).await? else {
                self.checkpoint_counters(folder, &start.started);
                folder.progress.scan = None;
                return Ok(PassOutcome::Complete);
            };
            let rows = loop {
                budget.spend_window();
                let attempt = self
                    .window_attempt(reader, range, false, Some(modseq), counts)
                    .await?;
                if !attempt.overflow && !attempt.cut {
                    break attempt.page;
                }
                if attempt.overflow {
                    counts.overflows += 1;
                }
                if range.first == range.last {
                    if attempt.cut {
                        return Ok(PassOutcome::Yielded);
                    }
                    return Err(Error::Throttled);
                }
                let seen = attempt
                    .page
                    .rows
                    .iter()
                    .map(|row| row.uid)
                    .collect::<Vec<_>>();
                range = sync_core::narrow_window(range, &seen);
                window_end = Some(range.last);
                folder.progress.scan = Some(ScanProgress {
                    after: cursor.after,
                    window_end,
                    ..start
                });
                self.save_folder(account, folder.clone()).await?;
                if budget.exhausted(reader) {
                    return Ok(PassOutcome::Yielded);
                }
            };
            counts.windows += 1;
            window_end = None;
            folder.progress.scan = Some(ScanProgress {
                after: range.last.get(),
                window_end: None,
                ..start
            });
            let rows = FetchedRows {
                page: rows,
                ..FetchedRows::default()
            };
            self.apply_changed(account, folder, key, range, rows, counts, now)
                .await?;
            cursor = ScanCursor {
                after: range.last.get(),
                end,
                remaining_messages: cursor.remaining_messages,
            };
        }
    }

    /// One CHANGEDSINCE chunk: changed, stale and new rows, committed as one page.
    /// Its rows were counted when they were read.
    #[expect(clippy::too_many_arguments, reason = "the folder pass context")]
    async fn apply_changed(
        &self,
        account: &mut Account,
        folder: &mut FolderState,
        key: &FolderKey,
        range: UidRange,
        rows: FetchedRows,
        counts: &mut FolderCounts,
        now: DateTime<Utc>,
    ) -> Result<(), Error> {
        if rows.page.unidentified > 0 {
            folder.progress.rescan_required = true;
        }
        let uids = rows.page.rows.iter().map(|row| row.uid).collect::<Vec<_>>();
        let stored = self.repository.read_uids(account, key, &uids).await?;
        let diff = sync_core::reconcile_page(&rows.page, &stored, range, false);
        self.apply_page(account, folder, key, diff, None, counts, now)
            .await?;
        Ok(())
    }

    /// Refetch FLAGS of known UIDs whose last reply lacked them. A UID the exact
    /// reply leaves out is classified like an omitted header (`sync_core::presence`):
    /// gone is a departure with its journal entry, unknown owes a full scan.
    #[expect(clippy::too_many_arguments, reason = "the folder pass context")]
    pub(super) async fn refresh_flags(
        &self,
        account: &mut Account,
        reader: &mut dyn FolderReader,
        folder: &mut FolderState,
        key: &FolderKey,
        uids: &[Uid],
        budget: &mut WorkBudget,
        counts: &mut FolderCounts,
        now: DateTime<Utc>,
    ) -> Result<PassOutcome, Error> {
        if !budget.can_fetch_exact(reader, false) {
            return Ok(PassOutcome::Yielded);
        }
        budget.spend_exact();
        reader
            .fetch(
                FetchSet::Uids(uids.to_vec()),
                FetchItems { headers: false },
                None,
            )
            .await?;
        let mut returned = Vec::new();
        let mut unidentified = 0;
        loop {
            let Some(rows) = reader.next_rows(sync_core::SYNC_CHUNK_SIZE).await? else {
                break;
            };
            counts.fetched(rows.page.rows.len());
            unidentified += rows.page.unidentified;
            returned.extend(rows.page.rows.iter().map(|row| row.uid));
            let uids = rows.page.rows.iter().map(|row| row.uid).collect::<Vec<_>>();
            let stored = self.repository.read_uids(account, key, &uids).await?;
            // A stale stored row compares as changed, which rewrites and clears it.
            let diff = sync_core::reconcile_page(
                &rows.page,
                &stored,
                UidRange {
                    first: Uid::MIN,
                    last: Uid::MAX,
                },
                false,
            );
            self.apply_page(account, folder, key, diff, None, counts, now)
                .await?;
            // A further attempt is granted and charged before it starts; the last
            // reply is always classified below.
            if rows.cut || !budget.grant_next(reader, &rows, false) {
                reader.abandon().await?;
                return Ok(PassOutcome::Yielded);
            }
        }
        let presence = sync_core::presence(uids, &returned, unidentified);
        if !presence.absent.is_empty() {
            let stored = self
                .repository
                .read_uids(account, key, &presence.absent)
                .await?;
            let diff = sync_core::PageDiff {
                vanished: stored,
                ..sync_core::PageDiff::default()
            };
            self.apply_page(account, folder, key, diff, None, counts, now)
                .await?;
        }
        if !presence.ambiguous.is_empty() {
            folder.progress.rescan_required = true;
        }
        Ok(PassOutcome::Complete)
    }
}
