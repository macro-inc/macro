//! Indexed component storage; individual operations hydrate only their selected keys.
//! Locations live in the typed `imap_message_locations` table and folder counters
//! in `imap_folder_state`; everything else is a link-scoped `imap_state_entries` row.
use super::folder_index::{LocationRecord, LocationRow, LocatorRecord, ReservationRecord};
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Clone, serde::Serialize)]
pub(super) struct Entry {
    kind: StateEntryKind,
    key: String,
    folder_id: Option<String>,
    message_id: Option<String>,
    sequence: Option<i64>,
    received_at: Option<chrono::DateTime<chrono::Utc>>,
    document: Value,
    body: Option<String>,
}
#[derive(serde::Serialize)]
struct DeletedEntry<'a> {
    kind: StateEntryKind,
    key: &'a str,
}

impl Entry {
    pub(super) fn new(
        kind: StateEntryKind,
        key: String,
        value: &impl serde::Serialize,
    ) -> Result<Self, Error> {
        Ok(Self {
            kind,
            key,
            folder_id: None,
            message_id: None,
            sequence: None,
            received_at: None,
            document: serde_json::to_value(value).map_err(|_| Error::Invalid)?,
            body: None,
        })
    }
    fn hash(&self) -> Result<[u8; 32], Error> {
        self.hash_and_size().map(|(hash, _)| hash)
    }
    fn hash_and_size(&self) -> Result<([u8; 32], usize), Error> {
        let encoded = serde_json::to_vec(self).map_err(|_| Error::Invalid)?;
        Ok((Sha256::digest(&encoded).into(), encoded.len()))
    }
}

/// A folder's metadata row and the journal entries it carries. Counters are in
/// `imap_folder_state`, written only by the synchronization checkpoint.
pub(super) fn folder_entries(folder: &FolderState) -> Result<Vec<Entry>, Error> {
    let mut folder = folder.clone();
    let id = folder.folder.id.clone();
    let mut rows = Vec::new();
    for c in std::mem::take(&mut folder.journal) {
        let mut e = Entry::new(
            StateEntryKind::Change,
            format!(
                "{}:{}:{:020}",
                id,
                folder.uid_validity.map_or(0, UidValidity::get),
                c.sequence
            ),
            &c,
        )?;
        e.folder_id = Some(id.to_string());
        e.sequence = Some(i64::try_from(c.sequence).map_err(|_| Error::Invalid)?);
        rows.push(e);
    }
    rows.push(Entry::new(StateEntryKind::Folder, id.to_string(), &folder)?);
    Ok(rows)
}

/// A message's metadata row, its synced headers in the row's body (kept when a
/// metadata-only write has none), and the complete source of an app-sent fallback.
pub(super) fn message_entries(message: &Message) -> Result<Vec<Entry>, Error> {
    let mut rows = Vec::new();
    let mut metadata = message.clone();
    let mut header = None;
    if message.source_complete && !metadata.mime_base64.is_empty() {
        let mut source = Entry::new(
            StateEntryKind::SentSource,
            message.id.to_string(),
            &serde_json::json!({}),
        )?;
        source.body = Some(std::mem::take(&mut metadata.mime_base64));
        rows.push(source);
    } else if !metadata.mime_base64.is_empty() {
        header = Some(std::mem::take(&mut metadata.mime_base64));
    }
    let mut e = Entry::new(StateEntryKind::Message, message.id.to_string(), &metadata)?;
    e.body = header;
    e.folder_id = Some(message.folder_id.to_string());
    e.received_at = Some(message.received_at);
    rows.push(e);
    Ok(rows)
}

/// A draft's row with its frozen submission and attachments as their own rows.
pub(super) fn draft_entries(id: &str, draft: &DraftState) -> Result<Vec<Entry>, Error> {
    let mut rows = Vec::new();
    let mut d = draft.clone();
    if let Some(content) = d.frozen_content.take() {
        rows.push(Entry::new(
            StateEntryKind::FrozenSubmission,
            id.to_owned(),
            &content,
        )?);
    }
    for (cid, attachment) in std::mem::take(&mut d.attachments) {
        let mut e = Entry::new(
            StateEntryKind::Attachment,
            format!("{id}/{cid}"),
            &attachment,
        )?;
        e.message_id = Some(id.to_owned());
        rows.push(e);
    }
    rows.push(Entry::new(StateEntryKind::Draft, id.to_owned(), &d)?);
    Ok(rows)
}

fn entries(state: &AccountState) -> Result<Vec<Entry>, Error> {
    let mut rows = Vec::new();
    for f in state.folders.values() {
        rows.extend(folder_entries(f)?);
    }
    for m in state.messages.values() {
        rows.extend(message_entries(m)?);
    }
    for (id, t) in &state.thread_refs {
        rows.push(Entry::new(StateEntryKind::Thread, id.clone(), t)?);
    }
    for (id, d) in &state.drafts {
        rows.extend(draft_entries(id.as_str(), d)?);
    }
    for (id, u) in &state.uploads {
        let mut u = u.clone();
        let bytes = std::mem::take(&mut u.bytes);
        let mut e = Entry::new(StateEntryKind::Upload, id.to_string(), &u)?;
        e.message_id = Some(u.draft_id.to_string());
        e.body = Some(STANDARD.encode(bytes));
        rows.push(e);
    }
    Ok(rows)
}

/// Checkpoint keys of move reservations: a prefix and a separator no id contains.
const RESERVATION_KEY: &str = "reservation\u{1f}";
const RESERVATION_SEPARATOR: char = '\u{1f}';

/// The checkpoint key of a location; a reservation is keyed by folder and message.
fn location_key(location: &Location) -> String {
    if location.uid.is_none() {
        format!(
            "{RESERVATION_KEY}{}{RESERVATION_SEPARATOR}{}",
            location.folder_id, location.message_id
        )
    } else {
        location.storage_key()
    }
}

fn location_hash(location: &Location) -> Result<[u8; 32], Error> {
    let encoded = serde_json::to_vec(&LocationRecord::of(location)?).map_err(|_| Error::Invalid)?;
    Ok(Sha256::digest(&encoded).into())
}

fn hydrate(state: &mut AccountState, rows: &[Entry]) -> Result<(), Error> {
    // Parents before children, independent of database order.
    for e in rows {
        match e.kind {
            StateEntryKind::Folder => {
                state.folders.insert(
                    FolderId::new(e.key.clone()).map_err(corrupt_state)?,
                    serde_json::from_value(e.document.clone()).map_err(corrupt_state)?,
                );
            }
            StateEntryKind::Message => {
                let mut message: Message =
                    serde_json::from_value(e.document.clone()).map_err(corrupt_state)?;
                // Synced headers live in the row's body, apart from the metadata.
                if let Some(header) = &e.body {
                    message.mime_base64 = header.clone();
                }
                state.messages.insert(
                    MessageId::new(e.key.clone()).map_err(corrupt_state)?,
                    message,
                );
            }
            StateEntryKind::Thread => {
                state.thread_refs.insert(
                    e.key.clone(),
                    serde_json::from_value(e.document.clone()).map_err(corrupt_state)?,
                );
            }
            StateEntryKind::Draft => {
                state.drafts.insert(
                    MessageId::new(e.key.clone()).map_err(corrupt_state)?,
                    serde_json::from_value(e.document.clone()).map_err(corrupt_state)?,
                );
            }
            StateEntryKind::Upload => {
                let mut u: Upload =
                    serde_json::from_value(e.document.clone()).map_err(corrupt_state)?;
                u.bytes = STANDARD
                    .decode(e.body.as_deref().unwrap_or(""))
                    .map_err(corrupt_state)?;
                state.uploads.insert(u.session.id, u);
            }
            StateEntryKind::Location
            | StateEntryKind::Change
            | StateEntryKind::Attachment
            | StateEntryKind::FrozenSubmission
            | StateEntryKind::SentSource => {}
        }
    }
    for e in rows {
        if e.kind == StateEntryKind::Change {
            if let Some(f) = e
                .folder_id
                .as_ref()
                .and_then(|id| state.folders.get_mut(id.as_str()))
            {
                f.journal
                    .push(serde_json::from_value(e.document.clone()).map_err(corrupt_state)?);
            }
        } else if e.kind == StateEntryKind::FrozenSubmission {
            if let Some(draft) = state.drafts.get_mut(e.key.as_str()) {
                draft.frozen_content = Some(e.document.clone());
            }
        } else if e.kind == StateEntryKind::SentSource {
            if let Some(message) = state.messages.get_mut(e.key.as_str()) {
                message.mime_base64 = e.body.clone().ok_or_else(|| corrupt_state(()))?;
            }
        } else if e.kind == StateEntryKind::Attachment
            && let Some(d) = e
                .message_id
                .as_ref()
                .and_then(|id| state.drafts.get_mut(id.as_str()))
        {
            let attachment: AttachmentInput =
                serde_json::from_value(e.document.clone()).map_err(corrupt_state)?;
            d.attachments
                .insert(attachment.content_id.clone(), attachment);
        }
    }
    for f in state.folders.values_mut() {
        f.journal.sort_by_key(|c| c.sequence);
    }
    Ok(())
}
struct EntryRow {
    kind: String,
    key: String,
    folder_id: Option<String>,
    message_id: Option<String>,
    sequence: Option<i64>,
    received_at: Option<chrono::DateTime<chrono::Utc>>,
    document: Value,
    body: Option<Vec<u8>>,
}

impl TryFrom<EntryRow> for Entry {
    type Error = Error;

    fn try_from(row: EntryRow) -> Result<Self, Error> {
        Ok(Self {
            kind: row.kind.parse().map_err(corrupt_state)?,
            key: row.key,
            folder_id: row.folder_id,
            message_id: row.message_id,
            sequence: row.sequence,
            received_at: row.received_at,
            document: row.document,
            body: row.body.map(|bytes| STANDARD.encode(bytes)),
        })
    }
}

fn append_entries(rows: &mut Vec<Entry>, loaded: Vec<EntryRow>) -> Result<(), Error> {
    for row in loaded {
        rows.push(Entry::try_from(row)?);
    }
    Ok(())
}

impl PgRepository {
    pub(super) async fn hydrate(
        &self,
        connection: &mut sqlx::PgConnection,
        account: &mut Account,
        selection: StateSelection,
    ) -> Result<(), Error> {
        let link = account.binding.link_id;
        let mut rows = Vec::new();
        let mut locations = Vec::new();
        if !matches!(selection, StateSelection::Health) {
            append_entries(
                &mut rows,
                sqlx::query_as!(
                    EntryRow,
                    r#"
                    SELECT
                        kind,
                        key,
                        folder_id,
                        message_id,
                        sequence,
                        received_at,
                        document,
                        body
                    FROM
                        imap_state_entries
                    WHERE
                        link_id = $1
                        AND kind = 'folder'
                    ORDER BY
                        key
                    LIMIT 2000
                    "#,
                    link,
                )
                .fetch_all(&mut *connection)
                .await
                .map_err(super::acquisition::load_error)?,
            )?;
        }
        match selection {
            StateSelection::Health => return Ok(()),
            // Sync reads mailbox rows and Sent-copy matches through FolderIndex. It loads
            // folders and only drafts with post-send effects pending, for the Sent
            // reconciliation after the pass, projected to their Message-ID.
            StateSelection::Sync => {
                append_entries(
                    &mut rows,
                    sqlx::query_as!(
                        EntryRow,
                        r#"
                        SELECT
                            kind,
                            key,
                            folder_id,
                            message_id,
                            sequence,
                            received_at,
                            jsonb_set(document, '{input,content}', jsonb_build_object(
                                'message_id', document #> '{input,content,message_id}'
                            )) AS "document!",
                            body
                        FROM
                            imap_state_entries
                        WHERE
                            link_id = $1
                            AND kind = 'draft'
                            AND document ->> 'submission' = 'accepted'
                            AND (document ->> 'sent_copy_pending' = 'true'
                                OR document ->> 'answered_pending' = 'true')
                        "#,
                        link,
                    )
                    .fetch_all(&mut *connection)
                    .await
                    .map_err(super::acquisition::load_error)?,
                )?;
            }
            StateSelection::Catalog => {}
            StateSelection::Message(id) => {
                self.load_message(connection, link, id.as_str(), &mut rows, &mut locations)
                    .await?;
            }
            StateSelection::Recent(limit) => {
                let folders = rows
                    .iter()
                    .filter_map(|e| serde_json::from_value::<FolderState>(e.document.clone()).ok())
                    .filter(|f| f.folder.role == FolderRole::Inbox)
                    .map(|f| f.folder.id.to_string())
                    .collect::<Vec<_>>();
                append_entries(
                    &mut rows,
                    sqlx::query_as!(
                        EntryRow,
                        r#"
                        SELECT
                            kind,
                            key,
                            folder_id,
                            message_id,
                            sequence,
                            received_at,
                            document,
                            body
                        FROM
                            imap_state_entries
                        WHERE
                            link_id = $1
                            AND kind = 'message'
                            AND folder_id = ANY ($2)
                        ORDER BY
                            received_at DESC,
                            key
                        LIMIT $3
                        "#,
                        link,
                        &folders,
                        i64::from(limit.min(100)),
                    )
                    .fetch_all(&mut *connection)
                    .await
                    .map_err(super::acquisition::load_error)?,
                )?;
                // The preceding recent-message query caps these keys at 100.
                let ids = rows
                    .iter()
                    .filter(|e| e.kind == StateEntryKind::Message)
                    .map(|e| e.key.clone())
                    .collect::<Vec<_>>();
                locations.extend(
                    sqlx::query_as!(
                        LocationRow,
                        r#"
                        WITH requested AS MATERIALIZED (
                            SELECT DISTINCT message_id
                            FROM unnest($2::text[]) AS ids(message_id)
                        )
                        SELECT
                            locations.folder_id,
                            locations.uid_validity,
                            locations.uid,
                            locations.message_id,
                            locations.fingerprint,
                            locations.flags,
                            locations.modseq,
                            locations.gmail_labels,
                            locations.fresh_since,
                            locations.vanished_at
                        FROM requested
                        CROSS JOIN LATERAL (
                            SELECT
                                folder_id,
                                uid_validity,
                                uid,
                                message_id,
                                fingerprint,
                                flags,
                                modseq,
                                gmail_labels,
                                fresh_since,
                                vanished_at
                            FROM imap_message_locations l
                            WHERE l.link_id = $1
                                AND l.message_id = requested.message_id
                                AND l.vanished_at IS NULL
                                AND NOT EXISTS (
                                    SELECT 1 FROM imap_folder_state fs
                                    WHERE fs.link_id = l.link_id
                                        AND fs.folder_id = l.folder_id
                                        AND fs.uid_validity <> 0
                                        AND fs.uid_validity <> l.uid_validity)
                                    AND NOT EXISTS (
                                        SELECT 1 FROM imap_location_retirements r
                                        WHERE r.link_id = l.link_id
                                            AND r.folder_id = l.folder_id
                                            AND r.uid_validity = l.uid_validity)
                            OFFSET 0
                        ) locations
                        "#,
                        link,
                        &ids,
                    )
                    .fetch_all(&mut *connection)
                    .await
                    .map_err(super::acquisition::load_error)?,
                );
            }
            StateSelection::Draft { id, reply_to } => {
                self.load_draft(connection, link, id.as_str(), &mut rows, &mut locations)
                    .await?;
                if let Some(id) = reply_to {
                    self.load_message(connection, link, id.as_str(), &mut rows, &mut locations)
                        .await?;
                }
            }
            StateSelection::Upload(id) => {
                let id = id.to_string();
                append_entries(
                    &mut rows,
                    sqlx::query_as!(
                        EntryRow,
                        r#"
                        SELECT
                            kind,
                            key,
                            folder_id,
                            message_id,
                            sequence,
                            received_at,
                            document,
                            body
                        FROM
                            imap_state_entries
                        WHERE
                            link_id = $1
                            AND kind = 'upload'
                            AND key = $2
                        "#,
                        link,
                        id,
                    )
                    .fetch_all(&mut *connection)
                    .await
                    .map_err(super::acquisition::load_error)?,
                )?;
                if let Some(id) = rows
                    .iter()
                    .find(|e| e.kind == StateEntryKind::Upload)
                    .and_then(|e| e.message_id.clone())
                {
                    self.load_draft(connection, link, &id, &mut rows, &mut locations)
                        .await?;
                }
            }
            StateSelection::Changes {
                folder,
                after,
                sequence,
            } => {
                if let Some(after) = after {
                    locations.extend(
                        sqlx::query_as!(
                            LocationRow,
                            r#"
                            SELECT DISTINCT ON (message_id)
                                folder_id,
                                uid_validity,
                                uid,
                                message_id,
                                fingerprint,
                                flags,
                                modseq,
                                gmail_labels,
                                fresh_since,
                                vanished_at
                            FROM
                                imap_message_locations
                            WHERE
                                link_id = $1
                                AND folder_id = $2
                                AND message_id > $3
                                AND vanished_at IS NULL
                                -- A replaced incarnation is no longer membership.
                                AND NOT EXISTS (
                                    SELECT 1
                                    FROM imap_folder_state fs
                                    WHERE fs.link_id = $1
                                        AND fs.folder_id = $2
                                        AND fs.uid_validity <> 0
                                        AND fs.uid_validity <> imap_message_locations.uid_validity)
                                -- Nor is one queued for retirement (a removed folder or
                                -- a rebuilt feed).
                                AND NOT EXISTS (
                                    SELECT 1
                                    FROM imap_location_retirements r
                                    WHERE r.link_id = $1
                                        AND r.folder_id = $2
                                        AND r.uid_validity = imap_message_locations.uid_validity)
                            ORDER BY
                                message_id,
                                uid_validity,
                                uid
                            LIMIT 501
                            "#,
                            link,
                            folder.as_str(),
                            after,
                        )
                        .fetch_all(&mut *connection)
                        .await
                        .map_err(super::acquisition::load_error)?,
                    );
                } else {
                    let sequence = i64::try_from(sequence).map_err(|_| Error::CursorOutdated)?;
                    // Include the earliest retained journal row for cursor-expiration policy.
                    append_entries(
                        &mut rows,
                        sqlx::query_as!(
                            EntryRow,
                            r#"
                            SELECT
                                kind,
                                key,
                                folder_id,
                                message_id,
                                sequence,
                                received_at,
                                document,
                                body
                            FROM
                                imap_state_entries
                            WHERE
                                link_id = $1
                                AND kind = 'change'
                                AND folder_id = $2
                                AND (sequence >
                                        $3
                                        OR sequence =
                                            (
                                                SELECT
                                                    min(sequence)
                                                FROM
                                                    imap_state_entries
                                                WHERE
                                                    link_id = $1
                                                    AND kind = 'change'
                                                    AND folder_id = $2))
                                    ORDER BY
                                        sequence
                                    LIMIT 502
                            "#,
                            link,
                            folder.as_str(),
                            sequence,
                        )
                        .fetch_all(&mut *connection)
                        .await
                        .map_err(super::acquisition::load_error)?,
                    )?;
                }
            }
        }
        let rows = normalize_entries(rows);
        let mut encoded_bytes = 0usize;
        account.checkpoint = rows
            .iter()
            .map(|entry| {
                let (hash, bytes) = entry.hash_and_size()?;
                encoded_bytes = encoded_bytes.saturating_add(bytes);
                Ok(((entry.kind, entry.key.clone()), hash))
            })
            .collect::<Result<_, Error>>()?;
        let mut seen = std::collections::BTreeSet::new();
        for row in locations {
            if let Some(location) = row.into_location()?
                && seen.insert(location_key(&location))
            {
                account.checkpoint.insert(
                    (StateEntryKind::Location, location_key(&location)),
                    location_hash(&location)?,
                );
                account.state.locations.push(location);
            }
        }
        let span = tracing::Span::current();
        span.record(
            "imap.load.rows",
            i64::try_from(rows.len()).unwrap_or(i64::MAX),
        );
        span.record(
            "imap.load.bytes",
            i64::try_from(encoded_bytes).unwrap_or(i64::MAX),
        );
        hydrate(&mut account.state, &rows)?;
        if !account.state.folders.is_empty() {
            for row in sqlx::query!(
                r#"
                SELECT
                    folder_id,
                    uid_validity,
                    uid_next,
                    messages,
                    highest_modseq,
                    last_full_sync_at,
                    full_sync_due_at,
                    scan_after,
                    scan_uid_next,
                    scan_messages,
                    scan_highest_modseq,
                    scan_kind,
                    scan_changed_since,
                    scan_window_end,
                    rescan_required,
                    repair_due_at,
                    unreadable_due_at,
                    repair_after,
                    rebuilding,
                    status_checked_at,
                    backfill_after,
                    last_pass_at
                FROM
                    imap_folder_state
                WHERE
                    link_id = $1
                "#,
                link,
            )
            .fetch_all(&mut *connection)
            .await
            .map_err(super::acquisition::load_error)?
            {
                let Some(folder) = account.state.folders.get_mut(row.folder_id.as_str()) else {
                    continue;
                };
                let small = |value: i64| u32::try_from(value).map_err(corrupt_state);
                let modseq = |value: i64| ModSeq::try_from(value).map_err(corrupt_state);
                let same_epoch = row.uid_validity == folder.uid_validity.map_or(0, i64::from);
                folder.uid_next = row
                    .uid_next
                    .map(UidNext::try_from)
                    .transpose()
                    .map_err(corrupt_state)?;
                folder.messages = row.messages.map(small).transpose()?.filter(|_| same_epoch);
                folder.highest_modseq = row.highest_modseq.map(modseq).transpose()?;
                folder.last_full_sync = row.last_full_sync_at;
                folder.full_sync_due = row.full_sync_due_at;
                let kind = match (row.scan_kind.as_deref(), row.scan_changed_since) {
                    (Some("full"), None) => Some(imap_engine_core::sync_core::ScanKind::Full),
                    (Some("new_only"), None) => {
                        Some(imap_engine_core::sync_core::ScanKind::NewOnly)
                    }
                    (Some("changed_since"), Some(value)) => {
                        Some(imap_engine_core::sync_core::ScanKind::ChangedSince {
                            modseq: modseq(value)?,
                        })
                    }
                    (None, None) => None,
                    _ => return Err(corrupt_state("imap_folder_state scan kind")),
                };
                let scan = match (row.scan_after, row.scan_messages, kind) {
                    (Some(after), Some(messages), Some(kind)) if same_epoch => {
                        Some(imap_engine_core::sync_core::ScanProgress {
                            kind,
                            after: small(after)?,
                            window_end: row
                                .scan_window_end
                                .map(Uid::try_from)
                                .transpose()
                                .map_err(corrupt_state)?,
                            started: imap_engine_core::sync_core::MailboxStatus {
                                uid_validity: folder.uid_validity,
                                uid_next: row
                                    .scan_uid_next
                                    .map(UidNext::try_from)
                                    .transpose()
                                    .map_err(corrupt_state)?,
                                messages: small(messages)?,
                                highest_modseq: row.scan_highest_modseq.map(modseq).transpose()?,
                            },
                        })
                    }
                    _ => None,
                };
                folder.progress = SyncProgress {
                    scan,
                    rescan_required: row.rescan_required,
                    repair_due: row.repair_due_at,
                    unreadable_due: row.unreadable_due_at,
                    repair_after: row.repair_after.map(small).transpose()?,
                    rebuilding: row.rebuilding,
                    status_checked_at: row.status_checked_at,
                    backfill_after: row.backfill_after.map(small).transpose()?,
                    last_pass_at: row.last_pass_at,
                };
            }
        }
        Ok(())
    }
    async fn load_message(
        &self,
        connection: &mut sqlx::PgConnection,
        link: Uuid,
        id: &str,
        rows: &mut Vec<Entry>,
        locations: &mut Vec<LocationRow>,
    ) -> Result<(), Error> {
        append_entries(
            rows,
            sqlx::query_as!(
                EntryRow,
                r#"
                SELECT
                    kind,
                    key,
                    folder_id,
                    message_id,
                    sequence,
                    received_at,
                    document,
                    body
                FROM
                    imap_state_entries
                WHERE
                    link_id = $1
                    AND kind IN ('message', 'sent_source')
                    AND key = $2
                "#,
                link,
                id,
            )
            .fetch_all(&mut *connection)
            .await
            .map_err(super::acquisition::load_error)?,
        )?;
        locations.extend(
            sqlx::query_as!(
                LocationRow,
                r#"
                SELECT
                    folder_id AS "folder_id!",
                    uid_validity AS "uid_validity!",
                    uid AS "uid!",
                    message_id,
                    fingerprint,
                    flags AS "flags!",
                    modseq,
                    gmail_labels,
                    fresh_since,
                    vanished_at
                FROM
                    imap_message_locations l
                WHERE
                    l.link_id = $1
                    AND l.message_id = $2
                    AND l.vanished_at IS NULL
                    -- A location of a replaced incarnation is no longer addressable.
                    AND NOT EXISTS (
                        SELECT 1 FROM imap_folder_state fs
                        WHERE fs.link_id = l.link_id
                            AND fs.folder_id = l.folder_id
                            AND fs.uid_validity <> 0
                            AND fs.uid_validity <> l.uid_validity)
                        AND NOT EXISTS (
                            SELECT 1 FROM imap_location_retirements r
                            WHERE r.link_id = l.link_id
                                AND r.folder_id = l.folder_id
                                AND r.uid_validity = l.uid_validity)
                UNION ALL
                -- A MOVE without COPYUID: its reservation is a UID-0 location.
                SELECT
                    folder_id,
                    0::bigint,
                    0::bigint,
                    message_id,
                    fingerprint,
                    '{}'::text[],
                    NULL::bigint,
                    NULL::text[],
                    NULL::timestamptz,
                    NULL::timestamptz
                FROM
                    imap_move_reservations
                WHERE
                    link_id = $1
                    AND message_id = $2
                "#,
                link,
                id,
            )
            .fetch_all(&mut *connection)
            .await
            .map_err(super::acquisition::load_error)?,
        );
        Ok(())
    }
    async fn load_draft(
        &self,
        connection: &mut sqlx::PgConnection,
        link: Uuid,
        id: &str,
        rows: &mut Vec<Entry>,
        locations: &mut Vec<LocationRow>,
    ) -> Result<(), Error> {
        append_entries(
            rows,
            sqlx::query_as!(
                EntryRow,
                r#"
                SELECT
                    kind,
                    key,
                    folder_id,
                    message_id,
                    sequence,
                    received_at,
                    document,
                    body
                FROM
                    imap_state_entries
                WHERE
                    link_id = $1
                    AND ((kind IN ('draft', 'frozen_submission')
                            AND key = $2)
                        OR (kind = 'attachment'
                            AND message_id = $2)
                        OR (kind IN ('message', 'sent_source')
                            AND key = $2))
                "#,
                link,
                id,
            )
            .fetch_all(&mut *connection)
            .await
            .map_err(super::acquisition::load_error)?,
        )?;
        let reply = rows
            .iter()
            .find(|e| e.kind == StateEntryKind::Draft && e.key == id)
            .and_then(|e| serde_json::from_value::<DraftState>(e.document.clone()).ok())
            .and_then(|d| d.input.reply_to);
        if let Some(reply) = reply {
            self.load_message(connection, link, reply.as_str(), rows, locations)
                .await?;
        }
        Ok(())
    }
    pub(super) async fn save_entries(&self, a: &mut Account) -> Result<(), Error> {
        a.lease_id.ok_or(Error::Conflict)?;
        let rows = entries(&a.state)?;
        let mut next = BTreeMap::new();
        let mut changed = Vec::new();
        for e in rows {
            let key = (e.kind, e.key.clone());
            let hash = e.hash()?;
            if a.checkpoint.get(&key) != Some(&hash) {
                changed.push(e);
            }
            next.insert(key, hash);
        }
        let mut changed_locations = Vec::new();
        let mut changed_reservations = Vec::new();
        for location in &a.state.locations {
            let key = (StateEntryKind::Location, location_key(location));
            let hash = location_hash(location)?;
            if a.checkpoint.get(&key) != Some(&hash) {
                if location.uid.is_none() {
                    changed_reservations.push(ReservationRecord::of(location));
                } else {
                    changed_locations.push(LocationRecord::of(location)?);
                }
            }
            next.insert(key, hash);
        }
        let removed_locations = a
            .checkpoint
            .keys()
            .filter(|k| k.0 == StateEntryKind::Location && !next.contains_key(*k))
            .map(|(_, key)| key.clone())
            .collect::<Vec<_>>();
        let mut deleted = a
            .checkpoint
            .keys()
            .filter(|k| k.0 != StateEntryKind::Location && !next.contains_key(*k))
            .map(|(kind, key)| (*kind, key.clone()))
            .collect::<Vec<_>>();
        // A Sync may have matched a remote Sent copy without loading the
        // frozen bytes. Retire that exact companion row with the new draft state.
        deleted.extend(
            changed
                .iter()
                .filter(|entry| entry.kind == StateEntryKind::Draft)
                .filter_map(|entry| {
                    let draft = a.state.drafts.get(entry.key.as_str())?;
                    (draft.submission == Some(SubmissionOutcome::Accepted)
                        && !draft.sent_copy_pending)
                        .then(|| (StateEntryKind::FrozenSubmission, entry.key.clone()))
                }),
        );
        // If the provider copy replaces an app-sent fallback, remove its complete source.
        deleted.extend(
            changed
                .iter()
                .filter(|entry| entry.kind == StateEntryKind::Message)
                .filter(|entry| {
                    a.state
                        .messages
                        .get(entry.key.as_str())
                        .is_some_and(|message| {
                            !message.source_complete && message.draft_correlation.is_some()
                        })
                })
                .map(|entry| (StateEntryKind::SentSource, entry.key.clone())),
        );
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        sqlx::query!(
            r#"
            SET LOCAL statement_timeout = '30s'
            "#,
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        let revision = Self::write_health(&mut tx, a).await?;
        delete_entries(&mut tx, a.binding.link_id, &deleted).await?;
        upsert_entries(&mut tx, a.binding.link_id, &changed, a.loaded_for_sync).await?;
        let journaled = a
            .state
            .folders
            .values()
            .filter(|f| !f.journal.is_empty())
            .collect::<Vec<_>>();
        trim_journals(&mut tx, a.binding.link_id, &journaled).await?;
        let (removed_reservations, removed_locations) = removed_locations
            .into_iter()
            .partition::<Vec<_>, _>(|key| key.starts_with(RESERVATION_KEY));
        if !removed_reservations.is_empty() {
            let keys = removed_reservations
                .iter()
                .map(|key| {
                    key.strip_prefix(RESERVATION_KEY)
                        .and_then(|rest| rest.split_once(RESERVATION_SEPARATOR))
                        .ok_or(Error::Invalid)
                })
                .collect::<Result<Vec<_>, _>>()?;
            let records = keys
                .iter()
                .map(|(folder_id, message_id)| ReservationRecord::key(folder_id, message_id))
                .collect::<Vec<_>>();
            super::folder_index::delete_reservations(&mut tx, a.binding.link_id, &records).await?;
        }
        super::folder_index::upsert_reservations(
            &mut tx,
            a.binding.link_id,
            &changed_reservations,
            chrono::Utc::now(),
        )
        .await?;
        if !removed_locations.is_empty() {
            // The checkpoint only remembers storage keys, `folder:uidvalidity:uid`.
            let mut keys = Vec::new();
            for key in &removed_locations {
                keys.push(parse_storage_key(key)?);
            }
            let records = keys
                .iter()
                .map(|(folder_id, uid_validity, uid)| {
                    LocatorRecord::new(folder_id, *uid_validity, *uid)
                })
                .collect::<Vec<_>>();
            super::folder_index::delete_locations(&mut tx, a.binding.link_id, &records).await?;
        }
        super::folder_index::upsert_locations(&mut tx, a.binding.link_id, &changed_locations)
            .await?;
        tx.commit().await.map_err(db_error)?;
        a.revision = revision;
        a.checkpoint = next;
        Ok(())
    }
    pub(super) async fn write_health(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        a: &Account,
    ) -> Result<i64, Error> {
        let lease = a.lease_id.ok_or(Error::Conflict)?;
        let health = serde_json::to_value(a.state.small_state()).map_err(|_| Error::Invalid)?;
        let r = sqlx::query!(
            r#"
            UPDATE
                imap_accounts
            SET
                state = $6::jsonb,
                revision = revision + 1,
                lease_until = now() + make_interval(secs => $7::double precision),
                updated_at = now()
            WHERE
                link_id = $1
                AND sync_generation = $2
                AND grant_generation = $3
                AND lease_id = $4
                AND revision = $5
                AND (NOT $9 OR folder_preferences_revision = $8)
                -- now() is the transaction's start; the lease must still be
                -- held when this row is locked and written.
                AND lease_until > clock_timestamp()
                AND EXISTS (
                    SELECT
                        1
                    FROM
                        imap_current_links l
                    WHERE
                        l.id = imap_accounts.link_id
                        AND l.macro_id = imap_accounts.user_id
                        AND NOT l.needs_reauth
                        AND l.sync_generation = imap_accounts.sync_generation
                        AND l.grant_generation = imap_accounts.grant_generation)
            RETURNING
                revision
            "#,
            a.binding.link_id,
            a.binding.sync_generation.get(),
            a.binding.grant_generation.get(),
            lease,
            a.revision,
            health,
            COMMAND_LEASE_BUDGET.as_secs_f64(),
            a.folder_preferences_revision,
            a.loaded_for_sync,
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(db_error)?
        .ok_or(Error::Conflict)?;
        Ok(r.revision)
    }
    pub(super) async fn save_small_state(&self, a: &mut Account) -> Result<(), Error> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let revision = Self::write_health(&mut tx, a).await?;
        tx.commit().await.map_err(db_error)?;
        a.revision = revision;
        Ok(())
    }
}

/// Split a location storage key; folder ids may contain `:`, so split from the right.
fn parse_storage_key(key: &str) -> Result<(String, u32, u32), Error> {
    let mut parts = key.rsplitn(3, ':');
    let uid = parts
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or(Error::Invalid)?;
    let uid_validity = parts
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or(Error::Invalid)?;
    let folder = parts.next().ok_or(Error::Invalid)?;
    Ok((folder.to_owned(), uid_validity, uid))
}

pub(super) async fn delete_entries(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    link: Uuid,
    deleted: &[(StateEntryKind, String)],
) -> Result<(), Error> {
    let removed_drafts = deleted
        .iter()
        .filter(|(kind, _)| *kind == StateEntryKind::Draft)
        .map(|(_, key)| key.clone())
        .collect::<Vec<_>>();
    if !removed_drafts.is_empty() {
        sqlx::query!(
            r#"
            DELETE FROM imap_state_entries
            WHERE link_id = $1
                AND kind IN ('attachment', 'upload')
                AND message_id = ANY ($2)
            "#,
            link,
            &removed_drafts,
        )
        .execute(&mut **tx)
        .await
        .map_err(db_error)?;
    }
    let records = deleted
        .iter()
        .map(|(kind, key)| DeletedEntry { kind: *kind, key })
        .collect::<Vec<_>>();
    for chunk in records.chunks(500) {
        let data = serde_json::to_value(chunk).map_err(|_| Error::Invalid)?;
        sqlx::query!(
            r#"
            DELETE FROM imap_state_entries e USING jsonb_to_recordset($2::jsonb) AS d (kind text,
                    key text)
                WHERE e.link_id = $1
                    AND e.kind = d.kind
                    AND e.key = d.key
            "#,
            link,
            data,
        )
        .execute(&mut **tx)
        .await
        .map_err(db_error)?;
    }
    Ok(())
}

/// Drop journal entries more than `JOURNAL_RETAINED` behind each folder's sequence.
pub(super) async fn trim_journals(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    link: Uuid,
    folders: &[&FolderState],
) -> Result<(), Error> {
    for folder in folders {
        let Some(oldest) = folder.sequence.checked_sub(JOURNAL_RETAINED) else {
            continue;
        };
        sqlx::query!(
            r#"
            DELETE FROM imap_state_entries
            WHERE link_id = $1
                AND kind = 'change'
                AND folder_id = $2
                AND sequence <= $3
            "#,
            link,
            folder.folder.id.as_str(),
            i64::try_from(oldest).map_err(|_| Error::Invalid)?,
        )
        .execute(&mut **tx)
        .await
        .map_err(db_error)?;
    }
    Ok(())
}

/// A sync may update post-send flags on projected drafts. Preserve the stored
/// content until a confirmed, settled send can retire it.
pub(super) async fn upsert_entries(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    link: Uuid,
    changed: &[Entry],
    loaded_for_sync: bool,
) -> Result<(), Error> {
    for chunk in changed.chunks(500) {
        let data = serde_json::to_value(chunk).map_err(|_| Error::Invalid)?;
        sqlx::query!(
            r#"
            INSERT INTO imap_state_entries (link_id, kind, key, folder_id, message_id, sequence,
                received_at, document, body)
            SELECT
                $1,
                d.kind,
                d.key,
                d.folder_id,
                d.message_id,
                d.sequence,
                d.received_at,
                d.document,
                decode(d.body, 'base64')
            FROM
                jsonb_to_recordset($2::jsonb) AS d (kind text,
                    key text,
                    folder_id text,
                    message_id text,
                    sequence bigint,
                    received_at timestamptz,
                    document jsonb,
                    body text)
            ON CONFLICT (link_id,
                kind,
                key)
                DO UPDATE SET
                    folder_id = EXCLUDED.folder_id,
                    message_id = EXCLUDED.message_id,
                    sequence = EXCLUDED.sequence,
                    received_at = EXCLUDED.received_at,
                    document = CASE WHEN $3 AND EXCLUDED.kind = 'draft'
                            AND (EXCLUDED.document->>'submission' IS DISTINCT FROM 'accepted'
                                OR EXCLUDED.document->>'sent_copy_pending' = 'true')
                        THEN jsonb_set(EXCLUDED.document, '{input,content}',
                            imap_state_entries.document #> '{input,content}')
                        ELSE EXCLUDED.document END,
                    body = CASE WHEN EXCLUDED.kind = 'message' AND EXCLUDED.body IS NULL
                        THEN imap_state_entries.body ELSE EXCLUDED.body END
            "#,
            link,
            data,
            loaded_for_sync,
        )
        .execute(&mut **tx)
        .await
        .map_err(db_error)?;
    }
    Ok(())
}

// The BTreeMap supplies byte-key order independently of query row order, and
// deduplicates uploads returned by both their own and their draft's selection.
fn normalize_entries(rows: Vec<Entry>) -> Vec<Entry> {
    let mut unique = BTreeMap::new();
    for entry in rows {
        unique.insert((entry.kind, entry.key.clone()), entry);
    }
    unique.into_values().collect()
}

#[cfg(test)]
mod test;
