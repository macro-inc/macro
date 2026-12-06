//! Gmail label feeds: derived folders over All Mail's UIDs. A message's labels
//! decide its feed memberships and canonical folder; a visible change is journaled
//! in every feed that keeps it; a new or remapped feed backfills from the index.
use super::*;

/// A label feed (or the physical folder itself) sharing a physical folder's UIDs.
pub(super) struct Feed {
    pub(super) folder_id: FolderId,
    role: FolderRole,
    label: String,
    /// The physical folder: it decides the canonical folder but is never projected.
    physical: bool,
    /// Waiting for its old rows to be retired: nothing is projected into it.
    pub(super) rebuilding: bool,
}

/// Feeds over `physical`'s path, the physical folder included.
pub(super) fn feeds_of(
    folders: &BTreeMap<FolderId, FolderState>,
    physical: &FolderState,
) -> Vec<Feed> {
    folders
        .values()
        .filter_map(|folder| {
            let label = folder.virtual_label.clone()?;
            (folder.path == physical.path && folder.monitored).then(|| Feed {
                folder_id: folder.folder.id.clone(),
                role: folder.folder.role,
                label,
                physical: folder.folder.id == physical.folder.id,
                rebuilding: folder.progress.rebuilding,
            })
        })
        .collect()
}

/// The folder a message belongs to: Gmail's label precedence, else the physical one.
pub(super) fn canonical_folder(
    feeds: &[Feed],
    labels: Option<&[String]>,
    physical: &FolderId,
) -> FolderId {
    let Some(labels) = labels else {
        return physical.clone();
    };
    let target = sync::gmail_target(
        feeds
            .iter()
            .map(|feed| (feed.folder_id.as_str(), feed.role, feed.label.as_str())),
        labels,
        physical.as_str(),
    );
    feeds
        .iter()
        .map(|feed| &feed.folder_id)
        .find(|id| id.as_str() == target)
        .unwrap_or(physical)
        .clone()
}

/// User keywords: Gmail's custom labels, else the flags a person set.
pub(super) fn tags(labels: Option<&[String]>, flags: &[String]) -> Vec<String> {
    match labels {
        Some(labels) => sync::gmail_tags(labels),
        None => flags
            .iter()
            .filter(|flag| is_user_keyword(flag))
            .cloned()
            .collect(),
    }
}

/// A feed row whose label went: its membership ends only if no other UID of the
/// message stays in the feed (`Engine::journal_feed_removals`).
pub(super) struct FeedRemoval {
    feed_id: FolderId,
    message_id: MessageId,
    epoch: Option<UidValidity>,
    uid: Option<Uid>,
}

impl FeedRemoval {
    pub(super) fn new(feed: &Location) -> Self {
        Self {
            feed_id: feed.folder_id.clone(),
            message_id: feed.message_id.clone(),
            epoch: feed.uid_validity,
            uid: feed.uid,
        }
    }
}

/// Keep each feed's membership of `physical` in step with its labels. A visible
/// change journals the message in every feed that keeps it, so each feed's cursor
/// sees it; a removed row joins the page's feed removals, decided when it commits.
pub(super) fn project(
    account: &mut Account,
    page: &mut PageWrite<'_>,
    feeds: &[Feed],
    physical: &Location,
    labels: &[String],
    existing: &[Location],
    visible: bool,
) {
    for feed in feeds
        .iter()
        .filter(|feed| !feed.physical && !feed.rebuilding)
    {
        let member = sync::gmail_members(&feed.label, labels);
        let current = existing.iter().find(|location| {
            location.folder_id == feed.folder_id
                && location.message_id == physical.message_id
                && location.vanished_at.is_none()
        });
        match (member, current) {
            (true, _) => {
                let mut location = physical.clone();
                location.folder_id = feed.folder_id.clone();
                location.fresh_since = None;
                page.commit.location(location);
                if current.is_none() || visible {
                    page.journal(
                        &mut account.state.folders,
                        &feed.folder_id,
                        &physical.message_id,
                        false,
                    );
                }
            }
            (false, Some(current)) => {
                page.commit.removed_locations.push(locator(current));
                page.feed_removals.push(FeedRemoval::new(current));
            }
            (false, None) => {}
        }
    }
}

impl Engine {
    /// Journal the feed memberships a page's removals end, once for the whole page:
    /// expunged twins and label edits together. A membership ends only for a message
    /// with no other UID left in the feed, neither in the index outside every row the
    /// page removes nor projected into it by the page.
    pub(super) async fn journal_feed_removals(
        &self,
        account: &mut Account,
        page: &mut PageWrite<'_>,
        removals: Vec<FeedRemoval>,
    ) -> Result<(), Error> {
        let mut by_feed = BTreeMap::<FolderKey, (BTreeSet<MessageId>, Vec<Uid>)>::new();
        for removal in removals {
            // A feed location without an epoch is a reservation, with nothing to remove.
            let Some(uid_validity) = removal.epoch else {
                continue;
            };
            let key = FolderKey {
                folder_id: removal.feed_id,
                uid_validity,
            };
            let (ids, uids) = by_feed.entry(key).or_default();
            ids.insert(removal.message_id);
            uids.extend(removal.uid);
        }
        for (feed_key, (ids, gone_uids)) in by_feed {
            let feed_id = feed_key.folder_id.clone();
            let ids = ids.into_iter().collect::<Vec<_>>();
            let remaining = self
                .repository
                .members(account, &feed_key, &ids, &gone_uids)
                .await?;
            for id in ids {
                let projected_here = page
                    .commit
                    .locations
                    .values()
                    .any(|location| location.folder_id == feed_id && location.message_id == id);
                if !remaining.contains(&id) && !projected_here {
                    page.journal(&mut account.state.folders, &feed_id, &id, true);
                }
            }
        }
        Ok(())
    }

    /// Reconcile label feeds that are new, re-enabled or rebuilt with All Mail's
    /// index, a bounded batch of UIDs at a time, from both sides: All Mail rows whose
    /// labels keep the message are projected, and feed rows in the same UID range
    /// whose All Mail row is gone, holds another message, or no longer carries the
    /// label are removed. So a membership left behind while the feed was disabled, or
    /// by its previous source, cannot survive. The cursor is stored with each batch.
    pub(super) async fn backfill_feeds(
        &self,
        account: &mut Account,
        deadline: tokio::time::Instant,
        now: DateTime<Utc>,
    ) -> Result<PassOutcome, Error> {
        let limits = self.sync_limits;
        let mut batches_left = limits.backfill_batches_per_pass;
        let mut waiting = false;
        let pending = account
            .state
            .folders
            .values()
            // A disabled feed keeps its cursor until it is enabled again.
            .filter(|folder| {
                folder.progress.backfill_after.is_some() && !folder.physical && folder.monitored
            })
            .map(|folder| folder.folder.id.clone())
            .collect::<Vec<_>>();
        for feed_id in pending {
            loop {
                if tokio::time::Instant::now() >= deadline || batches_left == 0 {
                    return Ok(PassOutcome::Yielded);
                }
                let Some(mut feed) = account.state.folders.get(&feed_id).cloned() else {
                    break;
                };
                let Some(after) = feed.progress.backfill_after else {
                    break;
                };
                // A rebuilt feed starts once its old rows are gone, so every row it
                // projects is new and journaled.
                if feed.progress.rebuilding {
                    if self.repository.retiring(account, &feed_id).await? {
                        waiting = true;
                        break;
                    }
                    feed.progress.rebuilding = false;
                }
                let Some(mut physical) = account
                    .state
                    .folders
                    .values()
                    .find(|folder| {
                        folder.physical
                            && folder.path == feed.path
                            && folder.virtual_label.is_some()
                    })
                    .cloned()
                else {
                    break;
                };
                if physical.messages.is_none() {
                    // All Mail has not been indexed yet; its own scan projects new rows.
                    break;
                }
                let Some(epoch) = physical.uid_validity else {
                    break;
                };
                batches_left -= 1;
                let physical_key = FolderKey {
                    folder_id: physical.folder.id.clone(),
                    uid_validity: epoch,
                };
                let feed_key = FolderKey {
                    folder_id: feed_id.clone(),
                    uid_validity: epoch,
                };
                let sources = self
                    .repository
                    .read_locations(account, &physical_key, after, limits.backfill_batch)
                    .await?;
                let projected = self
                    .repository
                    .read_locations(account, &feed_key, after, limits.backfill_batch)
                    .await?;
                // The batch covers UIDs up to where both sides are complete.
                let full = |rows: &[Location]| {
                    u32::try_from(rows.len()).unwrap_or(u32::MAX) >= limits.backfill_batch
                };
                let mut end = u32::MAX;
                if full(&sources) {
                    end = end.min(
                        sources
                            .last()
                            .and_then(|row| row.uid)
                            .map_or(u32::MAX, Uid::get),
                    );
                }
                if full(&projected) {
                    end = end.min(
                        projected
                            .last()
                            .and_then(|row| row.uid)
                            .map_or(u32::MAX, Uid::get),
                    );
                }
                let done = end == u32::MAX;
                let Some(label) = feed.virtual_label.clone() else {
                    break;
                };
                let by_uid = projected
                    .iter()
                    .filter(|row| row.uid.is_some_and(|uid| uid.get() <= end))
                    .map(|row| (row.uid, row))
                    .collect::<BTreeMap<_, _>>();
                // A feed's membership decides canonical folders: recompute them for
                // the batch's messages, so one whose canonical feed lost it (a remap,
                // a label edited while the feed was off) points at a folder holding it.
                let feeds = feeds_of(&account.state.folders, &physical);
                let ids = sources
                    .iter()
                    .filter(|row| row.uid.is_some_and(|uid| uid.get() <= end))
                    .map(|row| row.message_id.clone())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect::<Vec<_>>();
                let stored_messages = self.repository.messages(account, &ids).await?;
                let mut page = PageWrite::new(&mut physical);
                for mut message in stored_messages {
                    let Some(source) = sources.iter().find(|row| {
                        row.uid.is_some_and(|uid| uid.get() <= end) && row.message_id == message.id
                    }) else {
                        continue;
                    };
                    let canonical = canonical_folder(
                        &feeds,
                        source.gmail_labels.as_deref(),
                        &page.folder.folder.id,
                    );
                    if message.folder_id != canonical {
                        message.version = sync::organization_version_with_labels(
                            canonical.as_str(),
                            &source.flags,
                            source.modseq,
                            source.gmail_labels.as_deref(),
                        )?;
                        message.folder_id = canonical;
                        page.commit.messages.insert(message.id.clone(), message);
                    }
                }
                let mut kept = BTreeSet::new();
                let mut replaced = Vec::new();
                for source in sources
                    .iter()
                    .filter(|row| row.uid.is_some_and(|uid| uid.get() <= end))
                {
                    let member = source
                        .gmail_labels
                        .as_deref()
                        .is_some_and(|labels| sync::gmail_members(&label, labels));
                    if !member {
                        continue;
                    }
                    kept.insert(source.uid);
                    let current = by_uid.get(&source.uid);
                    if let Some(row) = current.filter(|row| row.message_id != source.message_id) {
                        replaced.push((row.uid, row.message_id.clone()));
                    }
                    // A retained member whose visible facts moved while the feed was off
                    // is journaled as changed.
                    let edited = current.is_some_and(|row| {
                        row.message_id == source.message_id
                            && (row.flags != source.flags
                                || row.gmail_labels != source.gmail_labels)
                    });
                    let mut location = source.clone();
                    location.folder_id = feed_id.clone();
                    location.fresh_since = None;
                    page.commit.location(location);
                    if edited || current.is_none_or(|row| row.message_id != source.message_id) {
                        page.journal(
                            &mut account.state.folders,
                            &feed_id,
                            &source.message_id,
                            false,
                        );
                    }
                }
                for (uid, row) in &by_uid {
                    if !kept.contains(uid) {
                        page.commit.removed_locations.push(locator(row));
                        replaced.push((*uid, row.message_id.clone()));
                    }
                }
                // A removed feed row ends membership only when no other UID of the
                // message stays in the feed, in this batch or beyond it.
                if !replaced.is_empty() {
                    let gone_uids = replaced
                        .iter()
                        .filter_map(|(uid, _)| *uid)
                        .collect::<Vec<_>>();
                    let ids = replaced
                        .iter()
                        .map(|(_, id)| id.clone())
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect::<Vec<_>>();
                    let remaining = self
                        .repository
                        .members(account, &feed_key, &ids, &gone_uids)
                        .await?;
                    let projected_here = sources
                        .iter()
                        .filter(|row| kept.contains(&row.uid))
                        .map(|row| row.message_id.clone())
                        .collect::<BTreeSet<_>>();
                    for id in ids {
                        if !remaining.contains(&id) && !projected_here.contains(&id) {
                            page.journal(&mut account.state.folders, &feed_id, &id, true);
                        }
                    }
                }
                feed.progress.backfill_after = (!done).then_some(end);
                feed.uid_validity = Some(epoch);
                // The feed row carries the cursor; journal entries already updated its sequence.
                if let Some(state) = account.state.folders.get(&feed_id) {
                    feed.sequence = state.sequence;
                }
                if let Some(position) = page
                    .commit
                    .folders
                    .iter()
                    .position(|folder| folder.folder.id == feed_id)
                {
                    let journal = std::mem::take(&mut page.commit.folders[position].journal);
                    feed.journal = journal;
                    page.commit.folders[position] = feed.clone();
                } else {
                    page.commit.folders.push(feed.clone());
                }
                page.commit(self, account, now).await?;
                feed.journal.clear();
                account.state.folders.insert(feed_id.clone(), feed);
                if done {
                    break;
                }
            }
        }
        // A feed waiting for maintenance is owed work.
        Ok(if waiting {
            PassOutcome::Yielded
        } else {
            PassOutcome::Complete
        })
    }
}
