//! New UIDs with their headers: parse, fingerprint, resolve identity, thread and
//! index them, project Gmail feeds and accept Sent copies of Macro sends.
use super::*;
use crate::domain::fingerprint::{FINGERPRINT_LOOKUP_BATCH, MessageFingerprint};
use crate::domain::sync_core::{
    ServerRow,
    identity::{self, Arrival, Candidate, Resolution},
};

/// One parsed arrival.
struct Parsed<'rows> {
    row: &'rows ServerRow,
    header: &'rows [u8],
    message_id_header: Option<String>,
    references: Option<String>,
    received: DateTime<Utc>,
    arrival: Arrival,
}

/// The Message-ID a Sent copy carries, as drafts store it.
fn bare(message_id: &str) -> String {
    message_id.trim().trim_matches(['<', '>']).to_owned()
}

impl Engine {
    /// Index `rows` that arrived with `headers`; an oversized, missing or
    /// unparsable header becomes an unreadable location instead.
    #[expect(clippy::too_many_arguments, reason = "the folder pass context")]
    pub(super) async fn apply_arrivals(
        &self,
        account: &mut Account,
        page: &mut PageWrite<'_>,
        key: &FolderKey,
        rows: &[ServerRow],
        headers: &FetchedRows,
        counts: &mut FolderCounts,
        now: DateTime<Utc>,
    ) -> Result<(), Error> {
        let sent_folder = page.folder.folder.role == FolderRole::Sent;
        let mut parsed = Vec::new();
        for row in rows {
            let unreadable = |reason| (key.clone(), row.uid, reason);
            if headers.oversized.contains(&row.uid) {
                counts.unreadable += 1;
                page.commit
                    .unreadable
                    .push(unreadable(UnreadableReason::HeaderTooLarge));
                continue;
            }
            let (Some(header), Some(received), Some(size)) =
                (headers.headers.get(&row.uid), row.internal_date, row.size)
            else {
                counts.unreadable += 1;
                page.commit
                    .unreadable
                    .push(unreadable(UnreadableReason::Incomplete));
                continue;
            };
            let Ok((parsed_headers, _)) = mailparse::parse_headers(header) else {
                counts.unreadable += 1;
                page.commit
                    .unreadable
                    .push(unreadable(UnreadableReason::Malformed));
                continue;
            };
            parsed.push(Parsed {
                row,
                header,
                message_id_header: parsed_headers.get_first_value("Message-ID"),
                references: parsed_headers
                    .get_first_value("References")
                    .or_else(|| parsed_headers.get_first_value("In-Reply-To")),
                received,
                arrival: Arrival {
                    locator: Locator {
                        folder_id: key.folder_id.clone(),
                        uid_validity: Some(key.uid_validity),
                        uid: Some(row.uid),
                    },
                    native_message_id: row
                        .native
                        .message_id
                        .clone()
                        .and_then(|id| MessageId::new(id).ok()),
                    fingerprint: MessageFingerprint::new(header, received, size),
                    sent_draft: None,
                },
            });
        }
        if page
            .commit
            .unreadable
            .iter()
            .any(|(_, _, reason)| *reason != UnreadableReason::Pending)
        {
            // Scheduled when written, so an equal HIGHESTMODSEQ cannot strand it.
            let retry = now + sync_core::UNREADABLE_RETRY;
            let due = page.folder.progress.unreadable_due.get_or_insert(retry);
            *due = (*due).min(retry);
        }
        if parsed.is_empty() {
            return Ok(());
        }
        // Only Sent copies can belong to a draft: look up just their Message-IDs.
        let sent_ids = parsed
            .iter()
            .filter(|item| {
                sent_folder
                    || item
                        .row
                        .labels
                        .as_ref()
                        .is_some_and(|labels| labels.iter().any(|label| label == "\\Sent"))
            })
            .filter_map(|item| item.message_id_header.as_deref().map(bare))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let mut drafts = if sent_ids.is_empty() {
            BTreeMap::new()
        } else {
            self.repository.sent_drafts(account, &sent_ids).await?
        };
        // A draft names its own Message-ID. Only one that reached SMTP admission
        // can own a Sent copy; an editable draft reusing a sent message's id must
        // not be marked accepted without contacting SMTP.
        drafts.retain(|_, (_, draft)| draft.submission.is_some());
        for item in &mut parsed {
            let sent = sent_folder
                || item
                    .row
                    .labels
                    .as_ref()
                    .is_some_and(|labels| labels.iter().any(|label| label == "\\Sent"));
            item.arrival.sent_draft = sent
                .then(|| {
                    item.message_id_header
                        .as_deref()
                        .and_then(|id| drafts.get(&bare(id)))
                        .map(|(draft_id, _)| draft_id.clone())
                })
                .flatten();
        }
        let (candidates, live, reserved_elsewhere) = self
            .identity_candidates(account, key.folder_id.as_str(), &parsed, now)
            .await?;
        let arrivals = parsed
            .iter()
            .map(|item| item.arrival.clone())
            .collect::<Vec<_>>();
        let resolutions =
            identity::resolve(&arrivals, &candidates, &live, &reserved_elsewhere, now);
        let known_ids = resolutions
            .iter()
            .filter_map(|resolution| match resolution {
                Resolution::Draft(id) | Resolution::Native(id) => Some(id.clone()),
                Resolution::Linked { message_id, .. } => Some(message_id.clone()),
                Resolution::Fresh => None,
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let prior = self
            .repository
            .messages(account, &known_ids)
            .await?
            .into_iter()
            .map(|message| (message.id.clone(), message))
            .collect::<BTreeMap<_, _>>();
        // Exact reads: messages already live in this folder incarnation, and this
        // page's UIDs in the label feeds sharing its UIDs.
        let members = self
            .repository
            .members(account, key, &known_ids, &[])
            .await?;
        let feeds = gmail_feeds::feeds_of(&account.state.folders, page.folder);
        let feed_ids = feeds
            .iter()
            .filter(|feed| feed.folder_id != key.folder_id)
            .map(|feed| feed.folder_id.clone())
            .collect::<Vec<_>>();
        let page_uids = parsed.iter().map(|item| item.row.uid).collect::<Vec<_>>();
        let prior_locations = if feed_ids.is_empty() {
            Vec::new()
        } else {
            self.repository
                .locations_at(account, &feed_ids, key.uid_validity, &page_uids)
                .await?
        };
        let references = parsed
            .iter()
            .flat_map(|item| {
                item.references
                    .iter()
                    .flat_map(|value| value.split_whitespace().map(str::to_owned))
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let mut thread_refs = self.repository.thread_refs(account, &references).await?;
        for (item, resolution) in parsed.iter().zip(resolutions) {
            counts.fresh += 1;
            let row = item.row;
            let (id, fresh_since) = match &resolution {
                Resolution::Draft(id) | Resolution::Native(id) => (id.clone(), None),
                Resolution::Linked {
                    message_id,
                    consumed,
                } => {
                    if consumed.uid.is_none() {
                        page.commit
                            .removed_reservations
                            .push((consumed.folder_id.clone(), message_id.clone()));
                    } else {
                        page.commit.removed_locations.push(consumed.clone());
                    }
                    (message_id.clone(), None)
                }
                Resolution::Fresh => (MessageId::new(format!("m:{}", Uuid::now_v7()))?, Some(now)),
            };
            // A move reservation for this message here is fulfilled by the real UID,
            // whichever evidence resolved it.
            if fresh_since.is_none() {
                page.commit
                    .removed_reservations
                    .push((key.folder_id.clone(), id.clone()));
            }
            let previous = page
                .commit
                .messages
                .get(&id)
                .or_else(|| prior.get(&id))
                .cloned();
            let draft = match &resolution {
                Resolution::Draft(draft_id) => drafts
                    .values()
                    .find(|(found, _)| found == draft_id)
                    .map(|(_, draft)| draft.clone()),
                _ => None,
            };
            let thread = previous
                .as_ref()
                .map(|message| message.thread_id.clone())
                .or_else(|| row.native.thread_id.clone())
                .or_else(|| {
                    draft
                        .as_ref()
                        .map(|draft| draft.draft.conversation_id.clone())
                })
                .or_else(|| {
                    item.references.as_ref().and_then(|value| {
                        value
                            .split_whitespace()
                            .rev()
                            .find_map(|reference| thread_refs.get(reference).cloned())
                    })
                })
                .map_or_else(|| ThreadId::new(format!("t:{}", Uuid::now_v7())), Ok)?;
            if let Some(header_id) = &item.message_id_header
                && !thread_refs.contains_key(header_id)
            {
                thread_refs.insert(header_id.clone(), thread.clone());
                page.commit
                    .thread_refs
                    .insert(header_id.clone(), thread.clone());
            }
            let flags = sync_core::normalize_flags(row.flags.as_deref().unwrap_or_default());
            let canonical =
                gmail_feeds::canonical_folder(&feeds, row.labels.as_deref(), &key.folder_id);
            let tags = gmail_feeds::tags(row.labels.as_deref(), &flags);
            let message = Message {
                id: id.clone(),
                thread_id: thread,
                folder_id: canonical.clone(),
                version: sync::organization_version_with_labels(
                    canonical.as_str(),
                    &flags,
                    row.modseq,
                    row.labels.as_deref(),
                )?,
                flags: flags.clone(),
                tags,
                mime_base64: STANDARD.encode(item.header),
                source_complete: false,
                classification: previous
                    .as_ref()
                    .and_then(|message| message.classification.clone()),
                received_at: item.received,
                size: row.size.unwrap_or(0),
                is_sent: page.folder.folder.role == FolderRole::Sent
                    || row
                        .labels
                        .as_ref()
                        .is_some_and(|labels| labels.iter().any(|label| label == "\\Sent"))
                    || previous.as_ref().is_some_and(|message| message.is_sent),
                draft_correlation: draft
                    .as_ref()
                    .map(|draft| draft.input.correlation)
                    .or(previous
                        .as_ref()
                        .and_then(|message| message.draft_correlation)),
            };
            let location = Location {
                folder_id: key.folder_id.clone(),
                uid_validity: Some(key.uid_validity),
                uid: Some(row.uid),
                message_id: id.clone(),
                fingerprint: item.arrival.fingerprint,
                flags,
                modseq: row.modseq,
                gmail_labels: row.labels.clone(),
                fresh_since,
                vanished_at: None,
            };
            match &row.labels {
                Some(labels) => gmail_feeds::project(
                    account,
                    page,
                    &feeds,
                    &location,
                    labels,
                    &prior_locations,
                    false,
                ),
                // A Gmail row without X-GM-LABELS cannot decide feed membership: the
                // labels are owed, so the row is refetched rather than left unprojected.
                None if !feed_ids.is_empty() => {
                    page.commit.stale.push((key.clone(), row.uid));
                    page.folder.progress.repair_due = Some(now);
                }
                None => {}
            }
            if let (Resolution::Draft(draft_id), Some(mut draft)) = (&resolution, draft) {
                super::super::send::accept_sent_copy(&mut draft);
                // Keep the loaded pending draft in step, so the Sent reconciliation
                // after the pass does not act on the stale copy.
                if let Some(loaded) = account.state.drafts.get_mut(draft_id) {
                    loaded.sent_copy_pending = draft.sent_copy_pending;
                    loaded.sent_copy_attempted = draft.sent_copy_attempted;
                    loaded.sent_projection_pending = draft.sent_projection_pending;
                    loaded.answered_pending = draft.answered_pending;
                }
                page.commit.drafts.insert(draft_id.clone(), draft);
            }
            // A second UID with an id already live here (copies sharing an EMAILID)
            // does not change the folder's membership.
            let already_member = members.contains(&id);
            page.commit.location(location);
            page.commit.messages.insert(id.clone(), message);
            if !already_member {
                page.journal(&mut account.state.folders, &key.folder_id, &id, false);
            }
        }
        Ok(())
    }

    /// Candidates for the arrivals' fingerprints, and which candidate messages are
    /// live in a current folder incarnation, read exactly: pending evidence of a live
    /// message is never claimed.
    async fn identity_candidates(
        &self,
        account: &Account,
        destination: &str,
        parsed: &[Parsed<'_>],
        now: DateTime<Utc>,
    ) -> Result<(Vec<Candidate>, BTreeSet<MessageId>, BTreeSet<MessageId>), Error> {
        let digests = parsed
            .iter()
            .filter(|item| {
                item.arrival.sent_draft.is_none() && item.arrival.native_message_id.is_none()
            })
            .map(|item| item.arrival.fingerprint)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let mut found = Vec::new();
        for batch in digests.chunks(FINGERPRINT_LOOKUP_BATCH) {
            found.extend(
                self.repository
                    .candidates(account, batch, Some(destination), now)
                    .await?,
            );
        }
        let message_ids = found
            .iter()
            .map(|location| location.message_id.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let live = self
            .repository
            .live_messages(account, &message_ids, &[])
            .await?;
        let reserved_elsewhere = self
            .repository
            .reserved_elsewhere(account, &message_ids, destination, now)
            .await?;
        let candidates = found
            .iter()
            .map(|location| Candidate {
                locator: locator(location),
                message_id: location.message_id.clone(),
                fingerprint: location.fingerprint,
                state: candidate_state(location, &account.state.folders, now),
            })
            .collect();
        Ok((candidates, live, reserved_elsewhere))
    }
}
