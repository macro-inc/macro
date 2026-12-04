//! Folder metadata from LIST: new, changed and removed folders, Gmail feed epochs
//! and feed backfills.
use super::*;

impl Engine {
    /// Bring folder metadata in line with the catalog. A removed folder's rows are
    /// retired by maintenance and stay matchable, so a rename keeps message ids. A
    /// label feed that is new or re-enabled backfills from All Mail's index; one whose
    /// source changed is rebuilt.
    pub(super) async fn merge_catalog(
        &self,
        account: &mut Account,
        catalog: &[CatalogFolder],
    ) -> Result<(), Error> {
        let listed = catalog
            .iter()
            .map(|entry| entry.folder.id.as_str())
            .collect::<BTreeSet<_>>();
        let removed = account
            .state
            .folders
            .keys()
            .filter(|id| !listed.contains(id.as_str()))
            .cloned()
            .collect::<Vec<_>>();
        for folder_id in removed {
            account.state.mark_notification_pending();
            self.repository.remove_folder(account, &folder_id).await?;
            account.state.folders.remove(&folder_id);
        }
        let mut commit = PageCommit::default();
        let mut visible = false;
        for entry in catalog {
            let previous = account.state.folders.get(&entry.folder.id).cloned();
            let previous = previous.as_ref();
            let mut folder = previous
                .cloned()
                .unwrap_or_else(|| FolderState::new(entry.folder.clone(), entry.path.clone()));
            // The count is a checkpoint fact, not catalog metadata.
            let total_items = folder.folder.total_items;
            folder.folder = entry.folder.clone();
            folder.folder.total_items = total_items;
            folder.path = entry.path.clone();
            folder.detected_role = entry.detected_role;
            folder.virtual_label = entry.virtual_label.clone();
            folder.physical = entry.physical;
            folder.monitored = entry.physical || entry.folder.sync_enabled;
            let feed = !folder.physical && folder.monitored && folder.virtual_label.is_some();
            // Stored rows live in one address space: the wire mailbox their UIDs came
            // from (All Mail for a label feed), with the folder's epoch. The path this
            // merge publishes is the one reads will use: the entry's own for a
            // monitored folder; for one no longer monitored, the indexed mailbox while
            // it is still listed, so excluding or disabling a folder never retires its
            // rows by itself. When the published path is not the indexed one while
            // rows exist, the folder is rebuilt in the write that publishes it: a new
            // generation outdates every cursor, the old rows are hidden and queued,
            // the scan state is cleared, and a scan or backfill waits until the rows
            // are gone.
            let mut rebuilt = false;
            let listed = |path: &str| catalog.iter().any(|other| other.path == path);
            let read_path = match &folder.projection.indexed_source {
                Some(indexed) if !folder.monitored && listed(indexed) => indexed.clone(),
                _ => entry.path.clone(),
            };
            if folder
                .projection
                .indexed_source
                .as_ref()
                .is_some_and(|indexed| *indexed != read_path)
            {
                rebuilt = true;
            }
            folder.path = read_path.clone();
            // A label feed's membership comes from its label: another label over the
            // same rows is a rebuild too. A new or re-enabled feed keeps its journal:
            // the backfill journals every difference it finds.
            if feed {
                let label = folder.virtual_label.clone().unwrap_or_default();
                let resumed = previous.is_none_or(|old| !old.monitored);
                if folder
                    .projection
                    .source
                    .as_ref()
                    .is_some_and(|old| old.label != label)
                {
                    rebuilt = true;
                }
                if rebuilt || resumed || folder.projection.source.is_none() {
                    folder.progress.backfill_after = Some(0);
                }
                folder.projection.source = Some(ProjectionSource {
                    path: read_path.clone(),
                    label,
                });
            } else if folder.physical {
                folder.projection.source = None;
                folder.progress.backfill_after = None;
            }
            if rebuilt {
                folder.projection.generation = folder.projection.generation.saturating_add(1);
                folder.progress.rebuilding = true;
            }
            folder.projection.indexed_source = if folder.monitored {
                Some(read_path)
            } else if rebuilt {
                None
            } else {
                folder.projection.indexed_source.clone()
            };
            if previous == Some(&folder) {
                continue;
            }
            if rebuilt {
                account.state.mark_notification_pending();
                clear_mailbox_state(&mut folder);
                self.repository.reset_folder(account, &folder).await?;
                folder.journal.clear();
                folder.sequence = folder.sequence.saturating_add(1);
            }
            visible |= previous.is_none_or(|old| {
                old.folder != folder.folder
                    || old.path != folder.path
                    || old.monitored != folder.monitored
                    || old.virtual_label != folder.virtual_label
                    || old.detected_role != folder.detected_role
            });
            commit.folders.push(folder.clone());
            account
                .state
                .folders
                .insert(entry.folder.id.clone(), folder);
        }
        if !commit.folders.is_empty() {
            if visible {
                account.state.mark_notification_pending();
            }
            self.repository.apply(account, commit, Utc::now()).await?;
        }
        Ok(())
    }

    /// Gmail label feeds read All Mail's UIDs, so they share its UIDVALIDITY. A feed
    /// whose epoch changed is reset like its physical folder; maintenance retires its
    /// old rows and a backfill projects the new ones.
    pub(super) async fn follow_feed_epoch(
        &self,
        account: &mut Account,
        physical: &FolderState,
    ) -> Result<(), Error> {
        if physical.virtual_label.is_none() {
            return Ok(());
        }
        let feeds = account
            .state
            .folders
            .values()
            .filter(|folder| {
                !folder.physical
                    && folder.path == physical.path
                    && folder.virtual_label.is_some()
                    && folder.uid_validity != physical.uid_validity
            })
            .cloned()
            .collect::<Vec<_>>();
        for mut feed in feeds {
            let replaced = feed.uid_validity.is_some();
            feed.uid_validity = physical.uid_validity;
            feed.progress.backfill_after = Some(0);
            if replaced {
                account.state.mark_notification_pending();
                self.repository.reset_folder(account, &feed).await?;
                feed.journal.clear();
                feed.progress.backfill_after = Some(0);
            }
            self.repository
                .apply(
                    account,
                    PageCommit {
                        folders: vec![feed.clone()],
                        ..PageCommit::default()
                    },
                    Utc::now(),
                )
                .await?;
            account.state.folders.insert(feed.folder.id.clone(), feed);
        }
        Ok(())
    }
}

/// Forget what a scan of the folder's previous incarnation learned: the counters
/// its checkpoint stored and its scan and repair positions. A rebuild must start
/// the new incarnation from its first UID.
fn clear_mailbox_state(folder: &mut FolderState) {
    folder.uid_next = None;
    folder.messages = None;
    folder.highest_modseq = None;
    folder.last_full_sync = None;
    folder.full_sync_due = None;
    folder.progress.scan = None;
    folder.progress.rescan_required = false;
    folder.progress.repair_due = None;
    folder.progress.unreadable_due = None;
    folder.progress.repair_after = None;
}
