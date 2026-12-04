//! Locations the server no longer has: pending vanishes, journal removals, relinks
//! of destination-first moves, and the message's folder when it lives elsewhere.
use super::*;
use crate::domain::fingerprint::FINGERPRINT_LOOKUP_BATCH;
use crate::domain::sync_core::{
    StoredRow,
    identity::{self, Candidate, Vanished},
};

impl Engine {
    pub(super) async fn apply_departures(
        &self,
        account: &mut Account,
        page: &mut PageWrite<'_>,
        key: &FolderKey,
        vanished: &[StoredRow],
        counts: &mut FolderCounts,
        now: DateTime<Utc>,
    ) -> Result<(), Error> {
        let mut gone = Vec::new();
        for row in vanished {
            let locator = Locator {
                folder_id: key.folder_id.clone(),
                uid_validity: Some(key.uid_validity),
                uid: Some(row.uid),
            };
            match &row.message_id {
                Some(id) => gone.push((locator, id.clone())),
                // A pending or unreadable UID that is gone needs no evidence.
                None => page.commit.removed_locations.push(locator),
            }
        }
        if gone.is_empty() {
            return Ok(());
        }
        let gone_locators = gone
            .iter()
            .map(|(locator, _)| locator.clone())
            .collect::<BTreeSet<_>>();
        let gone_uids = gone
            .iter()
            .filter_map(|(locator, _)| locator.uid)
            .collect::<Vec<_>>();
        let ids = gone
            .iter()
            .map(|(_, id)| id.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let feeds = gmail_feeds::feeds_of(&account.state.folders, page.folder);
        // Exact reads by full key: the vanished rows themselves and their label-feed
        // twins, which share the UIDs. A rebuilding feed's rows are already retired.
        let mut folders = vec![key.folder_id.clone()];
        folders.extend(
            feeds
                .iter()
                .filter(|feed| feed.folder_id != key.folder_id && !feed.rebuilding)
                .map(|feed| feed.folder_id.clone()),
        );
        let at_uids = self
            .repository
            .locations_at(account, &folders, key.uid_validity, &gone_uids)
            .await?;
        let fingerprints = at_uids
            .iter()
            .filter(|location| gone_locators.contains(&locator(location)))
            .map(|location| (locator(location), location.fingerprint))
            .collect::<BTreeMap<_, _>>();
        let mut found = Vec::new();
        let digests = fingerprints
            .values()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        for batch in digests.chunks(FINGERPRINT_LOOKUP_BATCH) {
            found.extend(
                self.repository
                    .candidates(account, batch, None, now)
                    .await?,
            );
        }
        let excluded = gone_locators.iter().cloned().collect::<Vec<_>>();
        // Messages live elsewhere once these rows are gone, read exactly.
        let live_elsewhere = self
            .repository
            .live_messages(account, &ids, &excluded)
            .await?;
        let still_member = self
            .repository
            .members(account, key, &ids, &gone_uids)
            .await?;
        let candidates = found
            .iter()
            .filter(|location| !gone_locators.contains(&locator(location)))
            .map(|location| Candidate {
                locator: locator(location),
                message_id: location.message_id.clone(),
                fingerprint: location.fingerprint,
                state: candidate_state(location, &account.state.folders, now),
            })
            .collect::<Vec<_>>();
        let departures = gone
            .iter()
            .filter_map(|(locator, id)| {
                Some(Vanished {
                    locator: locator.clone(),
                    message_id: id.clone(),
                    fingerprint: *fingerprints.get(locator)?,
                })
            })
            .collect::<Vec<_>>();
        let relinks = identity::relink(&departures, &candidates, &live_elsewhere, now);
        let relinked_sources = relinks
            .iter()
            .map(|relink| relink.vanished.clone())
            .collect::<BTreeSet<_>>();
        for (locator, id) in &gone {
            counts.vanished += 1;
            if relinked_sources.contains(locator) {
                // The move is resolved: its source evidence is consumed, not kept matchable.
                page.commit.removed_locations.push(locator.clone());
            } else {
                page.commit.vanished.push(locator.clone());
            }
            // Folder membership ends only when no other live UID of the message stays.
            if !still_member.contains(id) {
                page.journal(&mut account.state.folders, &key.folder_id, id, true);
            }
            // Gmail label feeds of a vanished All Mail location go with it.
            for feed_location in at_uids.iter().filter(|location| {
                location.uid == locator.uid
                    && location.message_id == *id
                    && location.folder_id != key.folder_id
            }) {
                page.commit
                    .removed_locations
                    .push(self::locator(feed_location));
                // Decided with the page's label edits when it commits.
                page.feed_removals
                    .push(gmail_feeds::FeedRemoval::new(feed_location));
            }
        }
        let mut touched = relinks
            .iter()
            .flat_map(|relink| [relink.from_message_id.clone(), relink.to_message_id.clone()])
            .collect::<BTreeSet<_>>();
        touched.extend(ids.iter().cloned());
        let mut messages = self
            .repository
            .messages(account, &touched.into_iter().collect::<Vec<_>>())
            .await?
            .into_iter()
            .map(|message| (message.id.clone(), message))
            .collect::<BTreeMap<_, _>>();
        for relink in &relinks {
            counts.relinked += 1;
            let Some(mut relocated) = found
                .iter()
                .find(|location| self::locator(location) == relink.location)
                .cloned()
            else {
                continue;
            };
            let Some(mut moved) = messages.remove(&relink.from_message_id) else {
                continue;
            };
            let Some(original) = messages.get(&relink.to_message_id) else {
                continue;
            };
            relocated.message_id = relink.to_message_id.clone();
            relocated.fresh_since = None;
            moved.id = original.id.clone();
            moved.thread_id = original.thread_id.clone();
            moved.is_sent |= original.is_sent;
            moved.draft_correlation = original.draft_correlation;
            moved.classification = original.classification.clone();
            page.commit.location(relocated);
            page.commit
                .removed_messages
                .push(relink.from_message_id.clone());
            page.journal(
                &mut account.state.folders,
                &relink.location.folder_id,
                &relink.from_message_id,
                true,
            );
            page.journal(
                &mut account.state.folders,
                &relink.location.folder_id,
                &relink.to_message_id,
                false,
            );
            page.commit.messages.insert(moved.id.clone(), moved.clone());
            messages.insert(moved.id.clone(), moved);
        }
        // A message that left this folder but lives on keeps a real canonical
        // location: one chosen exactly, before any limit, outside the label feeds.
        let moved_out = ids
            .iter()
            .filter(|id| live_elsewhere.contains(*id) && !still_member.contains(*id))
            .filter(|id| !relinks.iter().any(|relink| relink.to_message_id == **id))
            .filter(|id| {
                messages
                    .get(*id)
                    .is_some_and(|message| message.folder_id == key.folder_id)
            })
            .cloned()
            .collect::<Vec<_>>();
        if !moved_out.is_empty() {
            let feed_ids = feeds
                .iter()
                .map(|feed| feed.folder_id.clone())
                .filter(|id| *id != key.folder_id)
                .collect::<Vec<_>>();
            let canonical = self
                .repository
                .canonical_locations(account, &moved_out, &excluded, &feed_ids)
                .await?;
            for id in &moved_out {
                let (Some(message), Some(location)) = (messages.get_mut(id), canonical.get(id))
                else {
                    continue;
                };
                message.folder_id = location.folder_id.clone();
                page.commit
                    .messages
                    .insert(message.id.clone(), message.clone());
            }
        }
        Ok(())
    }
}
