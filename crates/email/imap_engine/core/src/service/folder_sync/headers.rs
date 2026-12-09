//! Header FETCHes for UIDs recorded as pending, in sub-batches sized from the
//! largest header seen; each sub-batch is indexed and committed on its own.
use super::*;

/// Target bytes of one header FETCH; the batch shrinks to the largest header seen.
const HEADER_TARGET_BYTES: usize = 4 * 1024 * 1024;
/// Assumed header size before the first header FETCH; the reader splits a reply
/// that turns out larger.
const TYPICAL_HEADER_BYTES: usize = 4 * 1024;

/// Sizes header FETCHes from the largest header seen so far.
struct HeaderBatch {
    largest: usize,
}
impl HeaderBatch {
    fn count(&self) -> usize {
        (HEADER_TARGET_BYTES / self.largest.max(1)).clamp(1, sync_core::HEADER_BATCH_MAX)
    }
    fn observe(&mut self, headers: &BTreeMap<Uid, Vec<u8>>) {
        if let Some(largest) = headers.values().map(Vec::len).max() {
            self.largest = largest.max(1);
        }
    }
}

impl Engine {
    /// Fetch and index headers of `uids`, one exact attempt at a time: each attempt
    /// (a sub-batch, a half the reader splits off after an oversized reply, or a lone
    /// UID's metadata) is granted and charged before its command, and starts only
    /// with time left and room for its worst-case response.
    /// UIDs left when the budget runs out stay pending for the repair. A UID a reply
    /// leaves out is classified with a metadata FETCH (`sync_core::presence`): gone is
    /// dropped, present stays pending, unknown owes a full scan.
    #[expect(clippy::too_many_arguments, reason = "the folder pass context")]
    pub(super) async fn fetch_headers(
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
        let mut batch = HeaderBatch {
            largest: TYPICAL_HEADER_BYTES,
        };
        let mut rest = uids;
        while !rest.is_empty() {
            if !budget.can_fetch_exact(reader, true) {
                folder.progress.repair_due = Some(now);
                return Ok(PassOutcome::Yielded);
            }
            budget.spend_exact();
            let (chunk, tail) = rest.split_at(batch.count().min(rest.len()));
            rest = tail;
            reader
                .fetch(
                    FetchSet::Uids(chunk.to_vec()),
                    FetchItems { headers: true },
                    None,
                )
                .await?;
            let mut answered = BTreeSet::new();
            while let Some(rows) = reader.next_rows(sync_core::SYNC_CHUNK_SIZE).await? {
                counts.fetched(rows.page.rows.len());
                batch.observe(&rows.headers);
                let arrivals = rows
                    .page
                    .rows
                    .iter()
                    .filter(|row| chunk.contains(&row.uid) && answered.insert(row.uid))
                    .cloned()
                    .collect::<Vec<_>>();
                let mut page = PageWrite::new(folder);
                self.apply_arrivals(account, &mut page, key, &arrivals, &rows, counts, now)
                    .await?;
                page.commit(self, account, now).await?;
                // Unanswered UIDs of a cut attempt, or of attempts that may not start,
                // stay pending for the repair.
                if rows.cut || !budget.grant_next(reader, &rows, true) {
                    reader.abandon().await?;
                    folder.progress.repair_due = Some(now);
                    return Ok(PassOutcome::Yielded);
                }
            }
            let omitted = chunk
                .iter()
                .copied()
                .filter(|uid| !answered.contains(uid))
                .collect::<Vec<_>>();
            if !omitted.is_empty()
                && self
                    .check_omitted(account, reader, folder, key, &omitted, budget, counts, now)
                    .await?
                    == PassOutcome::Yielded
            {
                return Ok(PassOutcome::Yielded);
            }
        }
        Ok(PassOutcome::Complete)
    }

    /// UIDs a header reply left out, classified by a metadata FETCH: gone means
    /// expunged and the pending row is dropped; present is retried by the repair; a
    /// reply with rows without a UID proves nothing and owes a full scan.
    #[expect(clippy::too_many_arguments, reason = "the folder pass context")]
    async fn check_omitted(
        &self,
        account: &mut Account,
        reader: &mut dyn FolderReader,
        folder: &mut FolderState,
        key: &FolderKey,
        omitted: &[Uid],
        budget: &mut WorkBudget,
        counts: &mut FolderCounts,
        now: DateTime<Utc>,
    ) -> Result<PassOutcome, Error> {
        folder.progress.repair_due = Some(now);
        if !budget.can_fetch_exact(reader, false) {
            return Ok(PassOutcome::Yielded);
        }
        budget.spend_exact();
        reader
            .fetch(
                FetchSet::Uids(omitted.to_vec()),
                FetchItems { headers: false },
                None,
            )
            .await?;
        let mut present = Vec::new();
        let mut unidentified = 0;
        while let Some(rows) = reader.next_rows(sync_core::SYNC_CHUNK_SIZE).await? {
            counts.fetched(rows.page.rows.len());
            unidentified += rows.page.unidentified;
            present.extend(rows.page.rows.iter().map(|row| row.uid));
            // Every further attempt of a split reply is granted and charged too; an
            // unfinished check proves nothing and is retried by the repair.
            if rows.cut || !budget.grant_next(reader, &rows, false) {
                reader.abandon().await?;
                return Ok(PassOutcome::Yielded);
            }
        }
        let presence = sync_core::presence(omitted, &present, unidentified);
        let mut page = PageWrite::new(folder);
        for uid in &presence.absent {
            page.commit.removed_locations.push(Locator {
                folder_id: key.folder_id.clone(),
                uid_validity: Some(key.uid_validity),
                uid: Some(*uid),
            });
        }
        if !presence.ambiguous.is_empty() {
            page.folder.progress.rescan_required = true;
        }
        page.commit(self, account, now).await?;
        Ok(PassOutcome::Complete)
    }
}
