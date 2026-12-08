//! The write set of one page: index rows, messages, journal entries in this and
//! other folders, and whether the host must be woken. One fenced transaction
//! commits it, wake intent included, so a later failure cannot lose the wake.
use super::*;

pub(super) struct PageWrite<'folder> {
    /// The folder being synchronized; its journal holds this page's entries.
    pub(super) folder: &'folder mut FolderState,
    pub(super) commit: PageCommit,
    /// The page changed something the host reads.
    pub(super) visible: bool,
    /// (folder, message, removed) entries already journaled by this page.
    journaled: BTreeSet<(FolderId, MessageId, bool)>,
    /// Feed rows this page removes, by expunge or label edit; whether each ends a
    /// membership is decided once, for all of them, at commit.
    pub(super) feed_removals: Vec<super::gmail_feeds::FeedRemoval>,
}

impl<'folder> PageWrite<'folder> {
    pub(super) fn new(folder: &'folder mut FolderState) -> Self {
        Self {
            folder,
            commit: PageCommit::default(),
            visible: false,
            journaled: BTreeSet::new(),
            feed_removals: Vec::new(),
        }
    }

    /// Journal a membership change of `message_id` in `folder_id` once per page.
    pub(super) fn journal(
        &mut self,
        folders: &mut BTreeMap<FolderId, FolderState>,
        folder_id: &FolderId,
        message_id: &MessageId,
        removed: bool,
    ) {
        if !self
            .journaled
            .insert((folder_id.clone(), message_id.clone(), removed))
        {
            return;
        }
        self.visible = true;
        if *folder_id == self.folder.folder.id {
            self.folder.sequence = self.folder.sequence.saturating_add(1);
            self.folder.journal.push(Change {
                sequence: self.folder.sequence,
                id: message_id.to_owned(),
                removed,
            });
            return;
        }
        let Some(state) = folders.get_mut(folder_id) else {
            return;
        };
        let entry = match self
            .commit
            .folders
            .iter()
            .position(|folder| folder.folder.id == *folder_id)
        {
            Some(index) => &mut self.commit.folders[index],
            None => {
                let mut copy = state.clone();
                copy.journal.clear();
                self.commit.folders.push(copy);
                let last = self.commit.folders.len() - 1;
                &mut self.commit.folders[last]
            }
        };
        entry.sequence = entry.sequence.saturating_add(1);
        entry.journal.push(Change {
            sequence: entry.sequence,
            id: message_id.to_owned(),
            removed,
        });
        state.sequence = entry.sequence;
    }

    /// Commit the page. The folder row carries this page's journal and progress.
    pub(super) async fn commit(
        mut self,
        engine: &Engine,
        account: &mut Account,
        now: DateTime<Utc>,
    ) -> Result<bool, Error> {
        let removals = std::mem::take(&mut self.feed_removals);
        if !removals.is_empty() {
            engine
                .journal_feed_removals(account, &mut self, removals)
                .await?;
        }
        let PageWrite {
            folder,
            mut commit,
            visible,
            ..
        } = self;
        let mut written = folder.clone();
        written.journal = std::mem::take(&mut folder.journal);
        commit.folders.push(written);
        if visible {
            account.state.mark_notification_pending();
        }
        engine.repository.apply(account, commit, now).await?;
        Ok(visible)
    }
}

impl Engine {
    /// Apply one reconciled page in one commit: departures first (so a move's source
    /// is pending before its destination arrives), then changes, stale marks, and
    /// arrivals. Arrivals with headers in `headers` are indexed; the rest are written
    /// as pending rows, whose UIDs are returned for a bounded header FETCH.
    #[expect(clippy::too_many_arguments, reason = "the folder pass context")]
    pub(super) async fn apply_page(
        &self,
        account: &mut Account,
        folder: &mut FolderState,
        key: &FolderKey,
        diff: sync_core::PageDiff,
        headers: Option<&FetchedRows>,
        counts: &mut FolderCounts,
        now: DateTime<Utc>,
    ) -> Result<Vec<Uid>, Error> {
        let mut page = PageWrite::new(folder);
        self.apply_departures(account, &mut page, key, &diff.vanished, counts, now)
            .await?;
        self.apply_changes(account, &mut page, key, &diff.changed, counts, now)
            .await?;
        for uid in &diff.stale {
            page.commit.stale.push((key.clone(), *uid));
            page.folder.progress.repair_due = Some(now);
        }
        let mut pending = Vec::new();
        match headers {
            Some(headers) => {
                let (with_headers, without) =
                    diff.fresh.into_iter().partition::<Vec<_>, _>(|row| {
                        headers.headers.contains_key(&row.uid)
                            || headers.oversized.contains(&row.uid)
                    });
                self.apply_arrivals(account, &mut page, key, &with_headers, headers, counts, now)
                    .await?;
                pending.extend(without.iter().map(|row| row.uid));
            }
            None => pending.extend(diff.fresh.iter().map(|row| row.uid)),
        }
        for uid in &pending {
            counts.pending += 1;
            page.commit
                .unreadable
                .push((key.clone(), *uid, UnreadableReason::Pending));
        }
        if !pending.is_empty() {
            page.folder.progress.repair_due = Some(now);
        }
        page.commit(self, account, now).await?;
        Ok(pending)
    }
}
