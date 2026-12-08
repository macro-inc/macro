//! Known messages whose flags, labels or MODSEQ moved. Only message metadata is
//! read and written: stored headers stay untouched.
use super::*;

impl Engine {
    pub(super) async fn apply_changes(
        &self,
        account: &mut Account,
        page: &mut PageWrite<'_>,
        key: &FolderKey,
        changed: &[sync_core::ChangedRow],
        counts: &mut FolderCounts,
        now: DateTime<Utc>,
    ) -> Result<(), Error> {
        if changed.is_empty() {
            return Ok(());
        }
        let ids = changed
            .iter()
            .filter_map(|row| row.stored.message_id.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let messages = self
            .repository
            .messages(account, &ids)
            .await?
            .into_iter()
            .map(|message| (message.id.clone(), message))
            .collect::<BTreeMap<_, _>>();
        let feeds = gmail_feeds::feeds_of(&account.state.folders, page.folder);
        // Exact reads by full key: the changed rows and their label-feed twins.
        let mut folders = vec![key.folder_id.clone()];
        folders.extend(
            feeds
                .iter()
                .filter(|feed| feed.folder_id != key.folder_id)
                .map(|feed| feed.folder_id.clone()),
        );
        let uids = changed.iter().map(|row| row.stored.uid).collect::<Vec<_>>();
        let locations = self
            .repository
            .locations_at(account, &folders, key.uid_validity, &uids)
            .await?;
        let projected = feeds.iter().any(|feed| feed.folder_id != key.folder_id);
        for row in changed {
            let Some(id) = &row.stored.message_id else {
                continue;
            };
            if projected && row.labels.is_none() {
                // A Gmail row without X-GM-LABELS cannot decide feed membership: the
                // labels are owed, not empty, so the row is refetched instead.
                page.commit.stale.push((key.clone(), row.stored.uid));
                page.folder.progress.repair_due = Some(now);
                continue;
            }
            let stored_location = locations.iter().find(|location| {
                location.folder_id == key.folder_id
                    && location.uid_validity == Some(key.uid_validity)
                    && location.uid == Some(row.stored.uid)
            });
            let (Some(stored_location), Some(stored_message)) = (stored_location, messages.get(id))
            else {
                // The range read saw this row; its location or message row is gone now.
                // That is an index inconsistency, not a partial reply: fail the page.
                tracing::error!(
                    folder_id = %key.folder_id,
                    "IMAP index row without its location or message"
                );
                return Err(Error::ConnectionUnavailable);
            };
            let mut location = stored_location.clone();
            location.flags = row.flags.clone();
            location.modseq = row.modseq;
            location.gmail_labels = row.labels.clone();
            page.commit.location(location.clone());
            let mut message = page
                .commit
                .messages
                .get(id)
                .cloned()
                .unwrap_or_else(|| stored_message.clone());
            let canonical = match &row.labels {
                Some(labels) => gmail_feeds::canonical_folder(&feeds, Some(labels), &key.folder_id),
                None if message.folder_id == key.folder_id => key.folder_id.clone(),
                None => message.folder_id.clone(),
            };
            message.flags = row.flags.clone();
            message.tags = gmail_feeds::tags(row.labels.as_deref(), &row.flags);
            message.version = sync::organization_version_with_labels(
                canonical.as_str(),
                &row.flags,
                row.modseq,
                row.labels.as_deref(),
            )?;
            message.folder_id = canonical;
            if let Some(labels) = &row.labels {
                message.is_sent |= labels.iter().any(|label| label == "\\Sent");
                gmail_feeds::project(
                    account,
                    page,
                    &feeds,
                    &location,
                    labels,
                    &locations,
                    row.visible,
                );
            }
            page.commit.messages.insert(id.clone(), message);
            if row.visible {
                counts.changed += 1;
                page.journal(&mut account.state.folders, &key.folder_id, id, false);
            }
        }
        Ok(())
    }
}
