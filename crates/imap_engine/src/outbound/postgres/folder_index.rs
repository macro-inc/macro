//! The per-folder synchronization index: typed `imap_folder_state` counters and
//! `imap_message_locations` rows. Reads never load header documents; every write
//! runs under the account's lease, revision and generation fence.
use super::storage::{self, Entry};
use super::*;
use crate::domain::fingerprint::{FINGERPRINT_LOOKUP_BATCH, MessageFingerprint};
use crate::domain::sync_core::{
    IDENTITY_FANOUT_LIMIT, MOVE_RESERVATION_TTL, ScanKind, StoredRow, UidRange, identity::Locator,
};
use chrono::{DateTime, Utc};
use std::collections::{BTreeMap, BTreeSet};

fn stored_message_id(value: String) -> Result<MessageId, Error> {
    MessageId::new(value).map_err(corrupt_state)
}

fn stored_uid(value: i64) -> Result<Uid, Error> {
    Uid::try_from(value).map_err(corrupt_state)
}

fn uid_validity(value: i64) -> Result<UidValidity, Error> {
    UidValidity::try_from(value).map_err(corrupt_state)
}

/// A stored MODSEQ of zero is no usable mod-sequence: the next comparison
/// reads the message's flags in full.
fn modseq(value: Option<i64>) -> Option<ModSeq> {
    value.and_then(|m| ModSeq::try_from(m).ok())
}

fn stored_modseq(value: Option<ModSeq>) -> Option<i64> {
    value.map(i64::from)
}

struct RangeRow {
    uid: i64,
    message_id: Option<String>,
    flags: Vec<String>,
    modseq: Option<i64>,
    gmail_labels: Option<Vec<String>>,
    needs_refresh: bool,
}

impl TryFrom<RangeRow> for StoredRow {
    type Error = Error;
    fn try_from(row: RangeRow) -> Result<Self, Error> {
        Ok(Self {
            uid: stored_uid(row.uid)?,
            message_id: row.message_id.map(stored_message_id).transpose()?,
            flags: row.flags,
            modseq: modseq(row.modseq),
            labels: row.gmail_labels,
            needs_refresh: row.needs_refresh,
        })
    }
}

pub(super) struct LocationRow {
    pub(super) folder_id: String,
    pub(super) uid_validity: i64,
    pub(super) uid: i64,
    pub(super) message_id: Option<String>,
    pub(super) fingerprint: Option<Vec<u8>>,
    pub(super) flags: Vec<String>,
    pub(super) modseq: Option<i64>,
    pub(super) gmail_labels: Option<Vec<String>>,
    pub(super) fresh_since: Option<DateTime<Utc>>,
    pub(super) vanished_at: Option<DateTime<Utc>>,
}

impl LocationRow {
    /// None for an unreadable location, which no message read can see.
    pub(super) fn into_location(self) -> Result<Option<Location>, Error> {
        let (Some(message_id), Some(fingerprint)) = (self.message_id, self.fingerprint) else {
            return Ok(None);
        };
        Ok(Some(Location {
            folder_id: FolderId::new(self.folder_id).map_err(corrupt_state)?,
            uid_validity: Some(uid_validity(self.uid_validity)?),
            uid: Some(stored_uid(self.uid)?),
            message_id: stored_message_id(message_id)?,
            fingerprint: MessageFingerprint::from_bytes(&fingerprint)?,
            flags: self.flags,
            modseq: modseq(self.modseq),
            gmail_labels: self.gmail_labels,
            fresh_since: self.fresh_since,
            vanished_at: self.vanished_at,
        }))
    }
}

/// One location in the JSON record set the upsert reads.
#[derive(serde::Serialize)]
pub(super) struct LocationRecord<'a> {
    folder_id: &'a str,
    uid_validity: i64,
    uid: i64,
    message_id: Option<&'a str>,
    fingerprint: Option<String>,
    flags: &'a [String],
    modseq: Option<i64>,
    gmail_labels: Option<&'a [String]>,
    fresh_since: Option<DateTime<Utc>>,
    unreadable_reason: Option<&'a str>,
}

impl<'a> LocationRecord<'a> {
    pub(super) fn unreadable(key: &'a FolderKey, uid: Uid, reason: &'a str) -> Self {
        Self {
            folder_id: key.folder_id.as_str(),
            uid_validity: i64::from(key.uid_validity),
            uid: i64::from(uid),
            message_id: None,
            fingerprint: None,
            flags: &[],
            modseq: None,
            gmail_labels: None,
            fresh_since: None,
            unreadable_reason: Some(reason),
        }
    }
    pub(super) fn of(location: &'a Location) -> Result<Self, Error> {
        use base64::Engine as _;
        Ok(Self {
            folder_id: location.folder_id.as_str(),
            uid_validity: location.uid_validity.map_or(0, i64::from),
            uid: location.uid.map_or(0, i64::from),
            message_id: Some(location.message_id.as_str()),
            fingerprint: Some(
                base64::engine::general_purpose::STANDARD.encode(location.fingerprint.as_bytes()),
            ),
            flags: &location.flags,
            modseq: stored_modseq(location.modseq),
            gmail_labels: location.gmail_labels.as_deref(),
            fresh_since: location.fresh_since,
            unreadable_reason: None,
        })
    }
}

/// A location key in a JSON record set.
#[derive(serde::Serialize)]
pub(super) struct LocatorRecord<'a> {
    folder_id: &'a str,
    uid_validity: i64,
    uid: i64,
}

impl<'a> LocatorRecord<'a> {
    pub(super) fn new(folder_id: &'a str, uid_validity: u32, uid: u32) -> Self {
        Self {
            folder_id,
            uid_validity: i64::from(uid_validity),
            uid: i64::from(uid),
        }
    }
}

impl<'a> From<&'a Locator> for LocatorRecord<'a> {
    fn from(locator: &'a Locator) -> Self {
        Self {
            folder_id: locator.folder_id.as_str(),
            uid_validity: locator.uid_validity.map_or(0, i64::from),
            uid: locator.uid.map_or(0, i64::from),
        }
    }
}

impl<'a> From<&'a Location> for LocatorRecord<'a> {
    fn from(location: &'a Location) -> Self {
        Self {
            folder_id: location.folder_id.as_str(),
            uid_validity: location.uid_validity.map_or(0, i64::from),
            uid: location.uid.map_or(0, i64::from),
        }
    }
}

const RECORD_CHUNK: usize = 500;

pub(super) async fn upsert_locations(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    link: Uuid,
    records: &[LocationRecord<'_>],
) -> Result<(), Error> {
    for chunk in records.chunks(RECORD_CHUNK) {
        let data = serde_json::to_value(chunk).map_err(|_| Error::Invalid)?;
        sqlx::query!(
            r#"
            INSERT INTO imap_message_locations (link_id, folder_id, uid_validity, uid, message_id,
                fingerprint, flags, modseq, gmail_labels, fresh_since, vanished_at, unreadable_reason)
            SELECT
                $1,
                d.folder_id,
                d.uid_validity,
                d.uid,
                d.message_id,
                decode(d.fingerprint, 'base64'),
                ARRAY(SELECT jsonb_array_elements_text(d.flags)),
                d.modseq,
                CASE WHEN d.gmail_labels IS NULL THEN NULL
                    ELSE ARRAY(SELECT jsonb_array_elements_text(d.gmail_labels)) END,
                d.fresh_since,
                NULL,
                d.unreadable_reason
            FROM jsonb_to_recordset($2::jsonb) AS d (folder_id text, uid_validity bigint, uid bigint,
                message_id text, fingerprint text, flags jsonb, modseq bigint, gmail_labels jsonb,
                fresh_since timestamptz, unreadable_reason text)
            ON CONFLICT (link_id, folder_id, uid_validity, uid) DO UPDATE SET
                message_id = EXCLUDED.message_id,
                fingerprint = EXCLUDED.fingerprint,
                flags = EXCLUDED.flags,
                modseq = EXCLUDED.modseq,
                gmail_labels = EXCLUDED.gmail_labels,
                fresh_since = EXCLUDED.fresh_since,
                vanished_at = NULL,
                needs_refresh = false,
                unreadable_reason = EXCLUDED.unreadable_reason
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

pub(super) async fn delete_locations(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    link: Uuid,
    keys: &[LocatorRecord<'_>],
) -> Result<(), Error> {
    for chunk in keys.chunks(RECORD_CHUNK) {
        let data = serde_json::to_value(chunk).map_err(|_| Error::Invalid)?;
        sqlx::query!(
            r#"
            DELETE FROM imap_message_locations l
            USING jsonb_to_recordset($2::jsonb) AS d (folder_id text, uid_validity bigint, uid bigint)
            WHERE l.link_id = $1
                AND l.folder_id = d.folder_id
                AND l.uid_validity = d.uid_validity
                AND l.uid = d.uid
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

/// One move reservation in a JSON record set.
#[derive(serde::Serialize)]
pub(super) struct ReservationRecord<'a> {
    folder_id: &'a str,
    message_id: &'a str,
    fingerprint: Option<String>,
}

impl<'a> ReservationRecord<'a> {
    pub(super) fn of(location: &'a Location) -> Self {
        use base64::Engine as _;
        Self {
            folder_id: location.folder_id.as_str(),
            message_id: location.message_id.as_str(),
            fingerprint: Some(
                base64::engine::general_purpose::STANDARD.encode(location.fingerprint.as_bytes()),
            ),
        }
    }
    pub(super) fn key(folder_id: &'a str, message_id: &'a str) -> Self {
        Self {
            folder_id,
            message_id,
            fingerprint: None,
        }
    }
}

pub(super) async fn upsert_reservations(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    link: Uuid,
    records: &[ReservationRecord<'_>],
    now: DateTime<Utc>,
) -> Result<(), Error> {
    for chunk in records.chunks(RECORD_CHUNK) {
        let data = serde_json::to_value(chunk).map_err(|_| Error::Invalid)?;
        sqlx::query!(
            r#"
            INSERT INTO imap_move_reservations (link_id, folder_id, message_id, fingerprint, reserved_at)
            SELECT
                $1,
                d.folder_id,
                d.message_id,
                decode(d.fingerprint, 'base64'),
                $3
            FROM jsonb_to_recordset($2::jsonb) AS d (folder_id text, message_id text, fingerprint text)
            ON CONFLICT (link_id, folder_id, message_id) DO UPDATE SET
                fingerprint = EXCLUDED.fingerprint
            "#,
            link,
            data,
            now,
        )
        .execute(&mut **tx)
        .await
        .map_err(db_error)?;
    }
    Ok(())
}

pub(super) async fn delete_reservations(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    link: Uuid,
    records: &[ReservationRecord<'_>],
) -> Result<(), Error> {
    for chunk in records.chunks(RECORD_CHUNK) {
        let data = serde_json::to_value(chunk).map_err(|_| Error::Invalid)?;
        sqlx::query!(
            r#"
            DELETE FROM imap_move_reservations r
            USING jsonb_to_recordset($2::jsonb) AS d (folder_id text, message_id text)
            WHERE r.link_id = $1
                AND r.folder_id = d.folder_id
                AND r.message_id = d.message_id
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

/// What replaces a folder's current incarnation.
enum Successor {
    /// The folder leaves the catalog.
    Gone,
    /// The folder continues in this epoch; `None` before it is first selected.
    Epoch(Option<UidValidity>),
}

/// Queue the folder's current incarnation for retirement unless `successor`
/// keeps its epoch. Epoch 0 (a folder never selected, or a feed before it
/// follows All Mail) holds no locations.
async fn queue_retirement(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    link: Uuid,
    folder_id: &str,
    successor: Successor,
) -> Result<(), Error> {
    let next = match successor {
        Successor::Gone => None,
        Successor::Epoch(epoch) => Some(epoch.map_or(0, i64::from)),
    };
    sqlx::query!(
        r#"
        INSERT INTO imap_location_retirements (link_id, folder_id, uid_validity)
        SELECT link_id, folder_id, uid_validity
        FROM imap_folder_state
        WHERE link_id = $1
            AND folder_id = $2
            AND uid_validity <> 0
            AND uid_validity IS DISTINCT FROM $3
        ON CONFLICT DO NOTHING
        "#,
        link,
        folder_id,
        next,
    )
    .execute(&mut **tx)
    .await
    .map_err(db_error)?;
    Ok(())
}

/// Write a folder's incarnation and progress, creating its row for a feed or a new
/// folder. The selected epoch is stored with the progress, so a first scan's cursor
/// survives a reload; a changed epoch queues the old incarnation for retirement and
/// clears counters checkpointed for it.
async fn write_progress(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    link: Uuid,
    folder: &FolderState,
) -> Result<(), Error> {
    queue_retirement(
        tx,
        link,
        folder.folder.id.as_str(),
        Successor::Epoch(folder.uid_validity),
    )
    .await?;
    let scan = folder.progress.scan;
    let changed_since = match scan.map(|scan| scan.kind) {
        Some(ScanKind::ChangedSince { modseq }) => Some(i64::from(modseq)),
        _ => None,
    };
    sqlx::query!(
        r#"
        INSERT INTO imap_folder_state (link_id, folder_id, uid_validity, scan_after, scan_uid_next,
            scan_messages, scan_highest_modseq, scan_kind, scan_changed_since, rescan_required,
            repair_due_at, unreadable_due_at, repair_after, backfill_after, rebuilding,
            last_pass_at, status_checked_at, scan_window_end)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)
        ON CONFLICT (link_id, folder_id) DO UPDATE SET
            uid_validity = EXCLUDED.uid_validity,
            uid_next = CASE WHEN imap_folder_state.uid_validity = EXCLUDED.uid_validity
                THEN imap_folder_state.uid_next END,
            messages = CASE WHEN imap_folder_state.uid_validity = EXCLUDED.uid_validity
                THEN imap_folder_state.messages END,
            highest_modseq = CASE WHEN imap_folder_state.uid_validity = EXCLUDED.uid_validity
                THEN imap_folder_state.highest_modseq END,
            last_full_sync_at = CASE WHEN imap_folder_state.uid_validity = EXCLUDED.uid_validity
                THEN imap_folder_state.last_full_sync_at END,
            full_sync_due_at = CASE WHEN imap_folder_state.uid_validity = EXCLUDED.uid_validity
                THEN imap_folder_state.full_sync_due_at END,
            scan_after = EXCLUDED.scan_after,
            scan_uid_next = EXCLUDED.scan_uid_next,
            scan_messages = EXCLUDED.scan_messages,
            scan_highest_modseq = EXCLUDED.scan_highest_modseq,
            scan_kind = EXCLUDED.scan_kind,
            scan_changed_since = EXCLUDED.scan_changed_since,
            rescan_required = EXCLUDED.rescan_required,
            repair_due_at = EXCLUDED.repair_due_at,
            unreadable_due_at = EXCLUDED.unreadable_due_at,
            repair_after = EXCLUDED.repair_after,
            backfill_after = EXCLUDED.backfill_after,
            rebuilding = EXCLUDED.rebuilding,
            last_pass_at = EXCLUDED.last_pass_at,
            status_checked_at = EXCLUDED.status_checked_at,
            scan_window_end = EXCLUDED.scan_window_end
        "#,
        link,
        folder.folder.id.as_str(),
        folder.uid_validity.map_or(0, i64::from),
        scan.map(|scan| i64::from(scan.after)),
        scan.and_then(|scan| scan.started.uid_next).map(i64::from),
        scan.map(|scan| i64::from(scan.started.messages)),
        scan.and_then(|scan| scan.started.highest_modseq)
            .map(|value| i64::try_from(value).map_err(|_| Error::Invalid))
            .transpose()?,
        scan.map(|scan| scan.kind.as_str()),
        changed_since,
        folder.progress.rescan_required,
        folder.progress.repair_due,
        folder.progress.unreadable_due,
        folder.progress.repair_after.map(i64::from),
        folder.progress.backfill_after.map(i64::from),
        folder.progress.rebuilding,
        folder.progress.last_pass_at,
        folder.progress.status_checked_at,
        scan.and_then(|scan| scan.window_end).map(i64::from),
    )
    .execute(&mut **tx)
    .await
    .map_err(db_error)?;
    Ok(())
}

impl PgRepository {
    async fn fenced(
        &self,
        account: &Account,
    ) -> Result<sqlx::Transaction<'_, sqlx::Postgres>, Error> {
        account.lease_id.ok_or(Error::Conflict)?;
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        sqlx::query!("SET LOCAL statement_timeout = '30s'")
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        Ok(tx)
    }

    /// Every mutating transaction ends with the lease, revision and generation CAS.
    async fn commit_fenced(
        &self,
        mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
        account: &mut Account,
    ) -> Result<(), Error> {
        let revision = Self::write_health(&mut tx, account).await?;
        tx.commit().await.map_err(db_error)?;
        account.revision = revision;
        Ok(())
    }
}

#[async_trait::async_trait]
impl FolderIndex for PgRepository {
    async fn window_end(
        &self,
        account: &Account,
        key: &FolderKey,
        after: u32,
        rows: u32,
    ) -> Result<Option<Uid>, Error> {
        let row = sqlx::query_scalar!(
            r#"
            SELECT uid
            FROM imap_message_locations
            WHERE link_id = $1
                AND folder_id = $2
                AND uid_validity = $3
                AND uid > $4
                AND vanished_at IS NULL
            ORDER BY uid
            OFFSET $5
            LIMIT 1
            "#,
            account.binding.link_id,
            key.folder_id.as_str(),
            i64::from(key.uid_validity),
            i64::from(after),
            i64::from(rows.saturating_sub(1)),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?;
        row.map(stored_uid).transpose()
    }

    async fn read_range(
        &self,
        account: &Account,
        key: &FolderKey,
        range: UidRange,
    ) -> Result<Vec<StoredRow>, Error> {
        sqlx::query_as!(
            RangeRow,
            r#"
            SELECT uid, message_id, flags, modseq, gmail_labels, needs_refresh
            FROM imap_message_locations
            WHERE link_id = $1
                AND folder_id = $2
                AND uid_validity = $3
                AND uid BETWEEN $4 AND $5
                AND vanished_at IS NULL
            ORDER BY uid
            "#,
            account.binding.link_id,
            key.folder_id.as_str(),
            i64::from(key.uid_validity),
            i64::from(range.first),
            i64::from(range.last),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(StoredRow::try_from)
        .collect()
    }

    async fn read_uids(
        &self,
        account: &Account,
        key: &FolderKey,
        uids: &[Uid],
    ) -> Result<Vec<StoredRow>, Error> {
        let uids = uids
            .iter()
            .map(|value| i64::from(*value))
            .collect::<Vec<_>>();
        sqlx::query_as!(
            RangeRow,
            r#"
            SELECT uid, message_id, flags, modseq, gmail_labels, needs_refresh
            FROM imap_message_locations
            WHERE link_id = $1
                AND folder_id = $2
                AND uid_validity = $3
                AND uid = ANY ($4::bigint[])
                AND vanished_at IS NULL
            "#,
            account.binding.link_id,
            key.folder_id.as_str(),
            i64::from(key.uid_validity),
            &uids,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(StoredRow::try_from)
        .collect()
    }

    async fn read_locations(
        &self,
        account: &Account,
        key: &FolderKey,
        after: u32,
        limit: u32,
    ) -> Result<Vec<Location>, Error> {
        let rows = sqlx::query_as!(
            LocationRow,
            r#"
            SELECT folder_id, uid_validity, uid, message_id, fingerprint, flags, modseq,
                gmail_labels, fresh_since, vanished_at
            FROM imap_message_locations
            WHERE link_id = $1
                AND folder_id = $2
                AND uid_validity = $3
                AND uid > $4
                AND vanished_at IS NULL
                AND message_id IS NOT NULL
            ORDER BY uid
            LIMIT $5
            "#,
            account.binding.link_id,
            key.folder_id.as_str(),
            i64::from(key.uid_validity),
            i64::from(after),
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(rows
            .into_iter()
            .map(LocationRow::into_location)
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect())
    }

    async fn read_repairs(
        &self,
        account: &Account,
        key: &FolderKey,
        after: u32,
        limit: u32,
        unreadable: bool,
    ) -> Result<Vec<RepairRow>, Error> {
        let rows = sqlx::query!(
            r#"
            SELECT uid, unreadable_reason
            FROM imap_message_locations
            WHERE link_id = $1
                AND folder_id = $2
                AND uid_validity = $3
                AND uid > $4
                AND vanished_at IS NULL
                AND (unreadable_reason IS NOT NULL OR needs_refresh)
                AND (needs_refresh OR unreadable_reason = 'pending' OR $6)
            ORDER BY uid
            LIMIT $5
            "#,
            account.binding.link_id,
            key.folder_id.as_str(),
            i64::from(key.uid_validity),
            i64::from(after),
            i64::from(limit),
            unreadable,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.into_iter()
            .map(|row| {
                Ok(RepairRow {
                    uid: stored_uid(row.uid)?,
                    reason: row
                        .unreadable_reason
                        .map(|reason| reason.parse().map_err(corrupt_state))
                        .transpose()?,
                })
            })
            .collect()
    }

    async fn owed_repairs(&self, account: &Account, key: &FolderKey) -> Result<OwedRepairs, Error> {
        let row = sqlx::query!(
            r#"
            SELECT
                EXISTS (
                    SELECT 1 FROM imap_message_locations
                    WHERE link_id = $1 AND folder_id = $2 AND uid_validity = $3
                        AND vanished_at IS NULL
                        AND (unreadable_reason IS NOT NULL OR needs_refresh)
                        AND (needs_refresh OR unreadable_reason = 'pending')
                ) AS "soon!",
                EXISTS (
                    SELECT 1 FROM imap_message_locations
                    WHERE link_id = $1 AND folder_id = $2 AND uid_validity = $3
                        AND vanished_at IS NULL
                        AND (unreadable_reason IS NOT NULL OR needs_refresh)
                        AND unreadable_reason <> 'pending'
                ) AS "unreadable!"
            "#,
            account.binding.link_id,
            key.folder_id.as_str(),
            i64::from(key.uid_validity),
        )
        .fetch_one(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(OwedRepairs {
            soon: row.soon,
            unreadable: row.unreadable,
        })
    }

    async fn locations_at(
        &self,
        account: &Account,
        folders: &[FolderId],
        uid_validity: UidValidity,
        uids: &[Uid],
    ) -> Result<Vec<Location>, Error> {
        let uids = uids
            .iter()
            .map(|value| i64::from(*value))
            .collect::<Vec<_>>();
        let folders_wire = folders.iter().map(FolderId::to_string).collect::<Vec<_>>();
        let rows = sqlx::query_as!(
            LocationRow,
            r#"
            SELECT folder_id, uid_validity, uid, message_id, fingerprint, flags, modseq,
                gmail_labels, fresh_since, vanished_at
            FROM imap_message_locations
            WHERE link_id = $1
                AND folder_id = ANY ($2::text[])
                AND uid_validity = $3
                AND uid = ANY ($4::bigint[])
                AND vanished_at IS NULL
                AND message_id IS NOT NULL
            "#,
            account.binding.link_id,
            &folders_wire,
            i64::from(uid_validity),
            &uids,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(rows
            .into_iter()
            .map(LocationRow::into_location)
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect())
    }

    async fn members(
        &self,
        account: &Account,
        key: &FolderKey,
        message_ids: &[MessageId],
        excluding: &[Uid],
    ) -> Result<BTreeSet<MessageId>, Error> {
        let excluding = excluding
            .iter()
            .map(|value| i64::from(*value))
            .collect::<Vec<_>>();
        let message_ids_wire = message_ids
            .iter()
            .map(MessageId::to_string)
            .collect::<Vec<_>>();
        let rows = sqlx::query_scalar!(
            r#"
            SELECT ids.message_id AS "message_id!"
            FROM (SELECT DISTINCT unnest($4::text[]) AS message_id) ids
            WHERE EXISTS (
                SELECT 1
                FROM imap_message_locations l
                WHERE l.link_id = $1
                    AND l.folder_id = $2
                    AND l.message_id = ids.message_id
                    AND l.vanished_at IS NULL
                    AND l.uid_validity = $3
                    AND NOT (l.uid = ANY ($5::bigint[])))
            "#,
            account.binding.link_id,
            key.folder_id.as_str(),
            i64::from(key.uid_validity),
            &message_ids_wire,
            &excluding,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.into_iter().map(stored_message_id).collect()
    }

    async fn live_messages(
        &self,
        account: &Account,
        message_ids: &[MessageId],
        excluding: &[Locator],
    ) -> Result<BTreeSet<MessageId>, Error> {
        let folders = excluding
            .iter()
            .map(|locator| locator.folder_id.clone())
            .collect::<Vec<_>>();
        let epochs = excluding
            .iter()
            .map(|locator| locator.uid_validity.map_or(0, i64::from))
            .collect::<Vec<_>>();
        let uids = excluding
            .iter()
            .map(|locator| locator.uid.map_or(0, i64::from))
            .collect::<Vec<_>>();
        let folders_wire = folders.iter().map(FolderId::to_string).collect::<Vec<_>>();
        let message_ids_wire = message_ids
            .iter()
            .map(MessageId::to_string)
            .collect::<Vec<_>>();
        let rows = sqlx::query_scalar!(
            r#"
            SELECT ids.message_id AS "message_id!"
            FROM (SELECT DISTINCT unnest($2::text[]) AS message_id) ids
            WHERE EXISTS (
                SELECT 1
                FROM imap_message_locations l
                WHERE l.link_id = $1
                    AND l.message_id = ids.message_id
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
                    AND NOT EXISTS (
                        SELECT 1
                        FROM unnest($3::text[], $4::bigint[], $5::bigint[]) AS x (folder_id, uid_validity, uid)
                        WHERE x.folder_id = l.folder_id
                            AND x.uid_validity = l.uid_validity
                            AND x.uid = l.uid))
            "#,
            account.binding.link_id,
            &message_ids_wire,
            &folders_wire,
            &epochs,
            &uids,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.into_iter().map(stored_message_id).collect()
    }

    async fn canonical_locations(
        &self,
        account: &Account,
        message_ids: &[MessageId],
        excluding: &[Locator],
        skip_folders: &[FolderId],
    ) -> Result<BTreeMap<MessageId, Location>, Error> {
        let folders = excluding
            .iter()
            .map(|locator| locator.folder_id.clone())
            .collect::<Vec<_>>();
        let epochs = excluding
            .iter()
            .map(|locator| locator.uid_validity.map_or(0, i64::from))
            .collect::<Vec<_>>();
        let uids = excluding
            .iter()
            .map(|locator| locator.uid.map_or(0, i64::from))
            .collect::<Vec<_>>();
        let folders_wire = folders.iter().map(FolderId::to_string).collect::<Vec<_>>();
        let skip_folders_wire = skip_folders
            .iter()
            .map(FolderId::to_string)
            .collect::<Vec<_>>();
        let message_ids_wire = message_ids
            .iter()
            .map(MessageId::to_string)
            .collect::<Vec<_>>();
        let rows = sqlx::query_as!(
            LocationRow,
            r#"
            WITH requested AS MATERIALIZED (
                SELECT DISTINCT message_id
                FROM unnest($2::text[]) AS ids(message_id)
            )
            SELECT
                found.folder_id AS "folder_id!",
                found.uid_validity AS "uid_validity!",
                found.uid AS "uid!",
                found.message_id,
                found.fingerprint,
                found.flags AS "flags!",
                found.modseq,
                found.gmail_labels,
                found.fresh_since,
                found.vanished_at
            FROM requested
            CROSS JOIN LATERAL (
                SELECT l.folder_id, l.uid_validity, l.uid, l.message_id, l.fingerprint, l.flags,
                    l.modseq, l.gmail_labels, l.fresh_since, l.vanished_at
                FROM imap_message_locations l
                WHERE l.link_id = $1
                    AND l.message_id = requested.message_id
                    AND l.vanished_at IS NULL
                    AND NOT (l.folder_id = ANY ($6::text[]))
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
                    AND NOT EXISTS (
                        SELECT 1
                        FROM unnest($3::text[], $4::bigint[], $5::bigint[]) AS x (folder_id, uid_validity, uid)
                        WHERE x.folder_id = l.folder_id
                            AND x.uid_validity = l.uid_validity
                            AND x.uid = l.uid)
                ORDER BY l.folder_id, l.uid
                LIMIT 1
            ) found
            "#,
            account.binding.link_id,
            &message_ids_wire,
            &folders_wire,
            &epochs,
            &uids,
            &skip_folders_wire,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(rows
            .into_iter()
            .map(LocationRow::into_location)
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .map(|location| (location.message_id.clone(), location))
            .collect())
    }

    async fn reserved_elsewhere(
        &self,
        account: &Account,
        message_ids: &[MessageId],
        destination: &str,
        now: DateTime<Utc>,
    ) -> Result<BTreeSet<MessageId>, Error> {
        let message_ids_wire = message_ids
            .iter()
            .map(MessageId::to_string)
            .collect::<Vec<_>>();
        let rows = sqlx::query_scalar!(
            r#"
            SELECT ids.message_id AS "message_id!"
            FROM (SELECT DISTINCT unnest($2::text[]) AS message_id) ids
            WHERE EXISTS (
                SELECT 1
                FROM imap_move_reservations r
                WHERE r.link_id = $1
                    AND r.message_id = ids.message_id
                    AND r.folder_id <> $3
                    AND r.reserved_at > $4)
            "#,
            account.binding.link_id,
            &message_ids_wire,
            destination,
            now - MOVE_RESERVATION_TTL,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.into_iter().map(stored_message_id).collect()
    }

    async fn locations_of(
        &self,
        account: &Account,
        message_ids: &[MessageId],
    ) -> Result<Vec<Location>, Error> {
        let message_ids_wire = message_ids
            .iter()
            .map(MessageId::to_string)
            .collect::<Vec<_>>();
        let rows = sqlx::query_as!(
            LocationRow,
            r#"
            WITH requested AS MATERIALIZED (
                SELECT DISTINCT message_id
                FROM unnest($2::text[]) AS ids(message_id)
            )
            SELECT
                found.folder_id AS "folder_id!",
                found.uid_validity AS "uid_validity!",
                found.uid AS "uid!",
                found.message_id,
                found.fingerprint,
                found.flags AS "flags!",
                found.modseq,
                found.gmail_labels,
                found.fresh_since,
                found.vanished_at
            FROM requested
            CROSS JOIN LATERAL (
                SELECT folder_id, uid_validity, uid, message_id, fingerprint, flags, modseq,
                    gmail_labels, fresh_since, vanished_at
                FROM imap_message_locations
                WHERE link_id = $1
                    AND message_id = requested.message_id
                ORDER BY vanished_at NULLS FIRST, folder_id, uid_validity, uid
                LIMIT $3
            ) found
            "#,
            account.binding.link_id,
            &message_ids_wire,
            i64::try_from(IDENTITY_FANOUT_LIMIT).map_err(|_| Error::Invalid)?,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(rows
            .into_iter()
            .map(LocationRow::into_location)
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect())
    }

    async fn candidates(
        &self,
        account: &Account,
        fingerprints: &[MessageFingerprint],
        destination: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<Vec<Location>, Error> {
        if fingerprints.len() > FINGERPRINT_LOOKUP_BATCH {
            return Err(Error::Invalid);
        }
        let digests = fingerprints
            .iter()
            .map(|value| value.as_bytes().to_vec())
            .collect::<Vec<_>>();
        let limit = i64::try_from(IDENTITY_FANOUT_LIMIT).map_err(|_| Error::Invalid)?;
        let rows = sqlx::query_file_as!(
            LocationRow,
            "src/outbound/postgres/location_fingerprints.sql",
            account.binding.link_id,
            &digests,
            limit,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let mut locations = rows
            .into_iter()
            .map(LocationRow::into_location)
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        let Some(destination) = destination else {
            return Ok(locations);
        };
        // Scoped to the destination before the limit, newest first.
        let reservations = sqlx::query!(
            r#"
            WITH requested AS MATERIALIZED (
                SELECT DISTINCT fingerprint
                FROM unnest($2::bytea[]) AS keys(fingerprint)
            )
            SELECT found.folder_id AS "folder_id!", found.message_id AS "message_id!",
                found.fingerprint AS "fingerprint!", found.reserved_at AS "reserved_at!"
            FROM requested
            CROSS JOIN LATERAL (
                SELECT folder_id, message_id, fingerprint, reserved_at
                FROM imap_move_reservations
                WHERE link_id = $1
                    AND folder_id = $5
                    AND fingerprint = requested.fingerprint
                    AND reserved_at > $4
                ORDER BY reserved_at DESC, message_id DESC
                LIMIT $3
            ) found
            "#,
            account.binding.link_id,
            &digests,
            limit,
            now - MOVE_RESERVATION_TTL,
            destination,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        for reservation in reservations {
            let mut location = Location::reserved(
                FolderId::new(reservation.folder_id).map_err(corrupt_state)?,
                stored_message_id(reservation.message_id)?,
                MessageFingerprint::from_bytes(&reservation.fingerprint)?,
            );
            location.fresh_since = Some(reservation.reserved_at);
            locations.push(location);
        }
        Ok(locations)
    }

    async fn messages(&self, account: &Account, ids: &[MessageId]) -> Result<Vec<Message>, Error> {
        // Metadata only: synced headers live in the row's body, which is not read.
        let ids_wire = ids.iter().map(MessageId::to_string).collect::<Vec<_>>();
        let documents = sqlx::query_scalar!(
            r#"
            SELECT document
            FROM imap_state_entries
            WHERE link_id = $1
                AND kind = 'message'
                AND key = ANY ($2::text[])
            "#,
            account.binding.link_id,
            &ids_wire,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        documents
            .into_iter()
            .map(|document| serde_json::from_value(document).map_err(corrupt_state))
            .collect()
    }

    async fn thread_refs(
        &self,
        account: &Account,
        references: &[String],
    ) -> Result<BTreeMap<String, ThreadId>, Error> {
        let rows = sqlx::query!(
            r#"
            SELECT key, document
            FROM imap_state_entries
            WHERE link_id = $1
                AND kind = 'thread'
                AND key = ANY ($2::text[])
            "#,
            account.binding.link_id,
            references,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.into_iter()
            .map(|row| {
                Ok((
                    row.key,
                    serde_json::from_value(row.document).map_err(corrupt_state)?,
                ))
            })
            .collect()
    }

    async fn sent_drafts(
        &self,
        account: &Account,
        message_ids: &[String],
    ) -> Result<BTreeMap<String, (MessageId, DraftState)>, Error> {
        let rows = sqlx::query!(
            r#"
            WITH matched AS (
                SELECT key, btrim(document #>> '{input,content,message_id}', '<>') AS "message_id"
                FROM imap_state_entries
                WHERE link_id = $1
                    AND kind = 'draft'
                    AND btrim(document #>> '{input,content,message_id}', '<>') = ANY ($2::text[])
                UNION
                SELECT key, btrim(document ->> 'message_id', '<>')
                FROM imap_state_entries
                WHERE link_id = $1
                    AND kind = 'frozen_submission'
                    AND btrim(document ->> 'message_id', '<>') = ANY ($2::text[])
            )
            SELECT
                matched.message_id AS "message_id!",
                draft.key,
                jsonb_set(draft.document, '{input,content}', jsonb_build_object(
                    'message_id', draft.document #> '{input,content,message_id}'
                )) AS "document!"
            FROM matched
            JOIN imap_state_entries draft
                ON draft.link_id = $1 AND draft.kind = 'draft' AND draft.key = matched.key
            "#,
            account.binding.link_id,
            message_ids,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        rows.into_iter()
            .map(|row| {
                Ok((
                    row.message_id,
                    (
                        stored_message_id(row.key)?,
                        serde_json::from_value(row.document).map_err(corrupt_state)?,
                    ),
                ))
            })
            .collect()
    }

    async fn apply(
        &self,
        account: &mut Account,
        commit: PageCommit,
        now: DateTime<Utc>,
    ) -> Result<(), Error> {
        let link = account.binding.link_id;
        let mut tx = self.fenced(account).await?;
        let mut entries = Vec::new();
        for folder in &commit.folders {
            entries.extend(storage::folder_entries(folder)?);
        }
        for message in commit.messages.values() {
            entries.extend(storage::message_entries(message)?);
        }
        for (key, thread) in &commit.thread_refs {
            entries.push(Entry::new(StateEntryKind::Thread, key.clone(), thread)?);
        }
        let mut deleted = Vec::<(StateEntryKind, String)>::new();
        for (id, draft) in &commit.drafts {
            entries.extend(storage::draft_entries(id.as_str(), draft)?);
            if draft.submission == Some(SubmissionOutcome::Accepted) && !draft.sent_copy_pending {
                deleted.push((StateEntryKind::FrozenSubmission, id.to_string()));
            }
        }
        for message in commit.messages.values() {
            if !message.source_complete && message.draft_correlation.is_some() {
                deleted.push((StateEntryKind::SentSource, message.id.to_string()));
            }
        }
        for id in &commit.removed_messages {
            deleted.push((StateEntryKind::Message, id.to_string()));
            deleted.push((StateEntryKind::SentSource, id.to_string()));
        }
        storage::delete_entries(&mut tx, link, &deleted).await?;
        storage::upsert_entries(&mut tx, link, &entries, true).await?;
        let journaled = commit
            .folders
            .iter()
            .filter(|folder| !folder.journal.is_empty())
            .collect::<Vec<_>>();
        storage::trim_journals(&mut tx, link, &journaled).await?;
        for folder in &commit.folders {
            write_progress(&mut tx, link, folder).await?;
        }
        let removed = commit
            .removed_locations
            .iter()
            .map(LocatorRecord::from)
            .collect::<Vec<_>>();
        delete_locations(&mut tx, link, &removed).await?;
        let reservations = commit
            .removed_reservations
            .iter()
            .map(|(folder_id, message_id)| {
                ReservationRecord::key(folder_id.as_str(), message_id.as_str())
            })
            .collect::<Vec<_>>();
        delete_reservations(&mut tx, link, &reservations).await?;
        let mut records = commit
            .locations
            .values()
            .map(LocationRecord::of)
            .collect::<Result<Vec<_>, _>>()?;
        let reasons = commit
            .unreadable
            .iter()
            .map(|(key, uid, reason)| (key, *uid, reason.as_ref()))
            .collect::<Vec<_>>();
        records.extend(
            reasons
                .iter()
                .map(|(key, uid, reason)| LocationRecord::unreadable(key, *uid, reason)),
        );
        upsert_locations(&mut tx, link, &records).await?;
        let stale = commit
            .stale
            .iter()
            .map(|(key, uid)| {
                LocatorRecord::new(key.folder_id.as_str(), key.uid_validity.get(), uid.get())
            })
            .collect::<Vec<_>>();
        for chunk in stale.chunks(RECORD_CHUNK) {
            let data = serde_json::to_value(chunk).map_err(|_| Error::Invalid)?;
            sqlx::query!(
                r#"
                UPDATE imap_message_locations l
                SET needs_refresh = true
                FROM jsonb_to_recordset($2::jsonb) AS d (folder_id text, uid_validity bigint, uid bigint)
                WHERE l.link_id = $1
                    AND l.folder_id = d.folder_id
                    AND l.uid_validity = d.uid_validity
                    AND l.uid = d.uid
                    AND l.message_id IS NOT NULL
                "#,
                link,
                data,
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        let vanished = commit
            .vanished
            .iter()
            .map(LocatorRecord::from)
            .collect::<Vec<_>>();
        for chunk in vanished.chunks(RECORD_CHUNK) {
            let data = serde_json::to_value(chunk).map_err(|_| Error::Invalid)?;
            sqlx::query!(
                r#"
                UPDATE imap_message_locations l
                SET vanished_at = $3, fresh_since = NULL
                FROM jsonb_to_recordset($2::jsonb) AS d (folder_id text, uid_validity bigint, uid bigint)
                WHERE l.link_id = $1
                    AND l.folder_id = d.folder_id
                    AND l.uid_validity = d.uid_validity
                    AND l.uid = d.uid
                    AND l.message_id IS NOT NULL
                "#,
                link,
                data,
                now,
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        self.commit_fenced(tx, account).await
    }

    async fn checkpoint(&self, account: &mut Account, folder: &FolderState) -> Result<(), Error> {
        let link = account.binding.link_id;
        let mut tx = self.fenced(account).await?;
        queue_retirement(
            &mut tx,
            link,
            folder.folder.id.as_str(),
            Successor::Epoch(folder.uid_validity),
        )
        .await?;
        sqlx::query!(
            r#"
            INSERT INTO imap_folder_state (link_id, folder_id, uid_validity, uid_next, messages,
                highest_modseq, last_full_sync_at, full_sync_due_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            ON CONFLICT (link_id, folder_id) DO UPDATE SET
                uid_validity = EXCLUDED.uid_validity,
                uid_next = EXCLUDED.uid_next,
                messages = EXCLUDED.messages,
                highest_modseq = EXCLUDED.highest_modseq,
                last_full_sync_at = EXCLUDED.last_full_sync_at,
                full_sync_due_at = EXCLUDED.full_sync_due_at
            "#,
            link,
            folder.folder.id.as_str(),
            folder.uid_validity.map_or(0, i64::from),
            folder.uid_next.map(i64::from),
            folder.messages.map(i64::from),
            stored_modseq(folder.highest_modseq),
            folder.last_full_sync,
            folder.full_sync_due,
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        write_progress(&mut tx, link, folder).await?;
        let entries = storage::folder_entries(folder)?;
        storage::upsert_entries(&mut tx, link, &entries, true).await?;
        self.commit_fenced(tx, account).await
    }

    async fn reset_folder(&self, account: &mut Account, folder: &FolderState) -> Result<(), Error> {
        let link = account.binding.link_id;
        let mut tx = self.fenced(account).await?;
        // At most JOURNAL_RETAINED rows: the journal restarts with the new epoch.
        sqlx::query!(
            r#"
            DELETE FROM imap_state_entries
            WHERE link_id = $1
                AND kind = 'change'
                AND folder_id = $2
            "#,
            link,
            folder.folder.id.as_str(),
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        // The same epoch: a label feed rebuilt from a new source. Its current rows are
        // hidden at once and deleted by maintenance; a drain in progress restarts.
        sqlx::query!(
            r#"
            INSERT INTO imap_location_retirements (link_id, folder_id, uid_validity, rebuild)
            SELECT link_id, folder_id, uid_validity, true
            FROM imap_folder_state
            WHERE link_id = $1
                AND folder_id = $2
                AND uid_validity <> 0
                AND uid_validity = $3
            ON CONFLICT (link_id, folder_id, uid_validity) DO UPDATE SET
                rebuild = true,
                after_uid = 0
            "#,
            link,
            folder.folder.id.as_str(),
            folder.uid_validity.map_or(0, i64::from),
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        queue_retirement(
            &mut tx,
            link,
            folder.folder.id.as_str(),
            Successor::Epoch(folder.uid_validity),
        )
        .await?;
        sqlx::query!(
            r#"
            INSERT INTO imap_folder_state (link_id, folder_id, uid_validity)
            VALUES ($1, $2, $3)
            ON CONFLICT (link_id, folder_id) DO UPDATE SET
                uid_validity = EXCLUDED.uid_validity,
                uid_next = NULL,
                messages = NULL,
                highest_modseq = NULL,
                last_full_sync_at = NULL,
                full_sync_due_at = NULL,
                scan_after = NULL,
                scan_uid_next = NULL,
                scan_messages = NULL,
                scan_highest_modseq = NULL,
                scan_kind = NULL,
                scan_changed_since = NULL,
                scan_window_end = NULL,
                rescan_required = false,
                repair_due_at = NULL,
                unreadable_due_at = NULL,
                repair_after = NULL
            "#,
            link,
            folder.folder.id.as_str(),
            folder.uid_validity.map_or(0, i64::from),
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        // The progress the caller set for the new incarnation (a rebuild's
        // `rebuilding` and backfill cursor) commits with the reset, so an
        // interruption cannot publish the reset without the work it owes.
        write_progress(&mut tx, link, folder).await?;
        let mut reset = folder.clone();
        reset.journal.clear();
        let entries = storage::folder_entries(&reset)?;
        storage::upsert_entries(&mut tx, link, &entries, true).await?;
        self.commit_fenced(tx, account).await
    }

    async fn retiring(&self, account: &Account, folder_id: &FolderId) -> Result<bool, Error> {
        sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM imap_location_retirements
                WHERE link_id = $1 AND folder_id = $2
            ) AS "retiring!"
            "#,
            account.binding.link_id,
            folder_id.as_str(),
        )
        .fetch_one(&self.pool)
        .await
        .map_err(db_error)
    }

    async fn remove_folder(
        &self,
        account: &mut Account,
        folder_id: &FolderId,
    ) -> Result<(), Error> {
        let link = account.binding.link_id;
        let mut tx = self.fenced(account).await?;
        // The journal is at most JOURNAL_RETAINED rows; locations are retired by maintenance.
        sqlx::query!(
            r#"
            DELETE FROM imap_state_entries
            WHERE link_id = $1
                AND ((kind = 'change' AND folder_id = $2) OR (kind = 'folder' AND key = $2))
            "#,
            link,
            folder_id.as_str(),
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        queue_retirement(&mut tx, link, folder_id.as_str(), Successor::Gone).await?;
        sqlx::query!(
            r#"
            DELETE FROM imap_folder_state
            WHERE link_id = $1
                AND folder_id = $2
            "#,
            link,
            folder_id.as_str(),
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        self.commit_fenced(tx, account).await
    }

    async fn maintain(
        &self,
        account: &mut Account,
        now: DateTime<Utc>,
        vanished_before: DateTime<Utc>,
        reserved_before: DateTime<Utc>,
        batch: u32,
    ) -> Result<Maintenance, Error> {
        let link = account.binding.link_id;
        let batch = i64::from(batch);
        let mut tx = self.fenced(account).await?;
        // Jobs for an incarnation that is current again (a folder re-listed with the
        // same epoch) are void; a rebuild's are not.
        let voided = sqlx::query!(
            r#"
            DELETE FROM imap_location_retirements r
            USING imap_folder_state fs
            WHERE r.link_id = $1
                AND NOT r.rebuild
                AND fs.link_id = r.link_id
                AND fs.folder_id = r.folder_id
                AND fs.uid_validity = r.uid_validity
            "#,
            link,
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?
        .rows_affected();
        // One queued incarnation, in key order: the next keyed batch of its rows above
        // the job's `after_uid` on the live index. Readable rows become pending
        // vanishes and unreadable rows go; the job advances to the batch's last UID.
        let job = sqlx::query!(
            r#"
            SELECT folder_id, uid_validity, after_uid, rebuild
            FROM imap_location_retirements
            WHERE link_id = $1
            ORDER BY folder_id, uid_validity
            LIMIT 1
            "#,
            link,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?;
        let (mut retired, mut retired_unreadable, mut job_done) = (0, 0, false);
        if let Some(job) = &job {
            // (rows seen, last UID, rows kept as pending vanishes, rows deleted)
            let step = if job.rebuild {
                // A rebuilt feed's rows are projections: every row goes.
                let step = sqlx::query!(
                    r#"
                    WITH batch AS (
                        SELECT uid
                        FROM imap_message_locations
                        WHERE link_id = $1
                            AND folder_id = $2
                            AND uid_validity = $3
                            AND uid > $4
                        ORDER BY uid
                        LIMIT $5
                    ),
                    deleted AS (
                        DELETE FROM imap_message_locations l
                        USING batch
                        WHERE l.link_id = $1
                            AND l.folder_id = $2
                            AND l.uid_validity = $3
                            AND l.uid = batch.uid
                        RETURNING 1
                    )
                    SELECT
                        (SELECT count(*) FROM batch) AS "seen!",
                        (SELECT max(uid) FROM batch) AS "last",
                        (SELECT count(*) FROM deleted) AS "deleted!"
                    "#,
                    link,
                    job.folder_id,
                    job.uid_validity,
                    job.after_uid,
                    batch,
                )
                .fetch_one(&mut *tx)
                .await
                .map_err(db_error)?;
                (step.seen, step.last, 0, step.deleted)
            } else {
                let step = sqlx::query!(
                    r#"
                    WITH batch AS (
                        SELECT uid, message_id IS NULL AS unreadable
                        FROM imap_message_locations
                        WHERE link_id = $1
                            AND folder_id = $2
                            AND uid_validity = $3
                            AND uid > $4
                            AND vanished_at IS NULL
                        ORDER BY uid
                        LIMIT $6
                    ),
                    retired AS (
                        UPDATE imap_message_locations l
                        SET vanished_at = $5, fresh_since = NULL
                        FROM batch
                        WHERE l.link_id = $1
                            AND l.folder_id = $2
                            AND l.uid_validity = $3
                            AND l.uid = batch.uid
                            AND NOT batch.unreadable
                        RETURNING 1
                    ),
                    deleted AS (
                        DELETE FROM imap_message_locations l
                        USING batch
                        WHERE l.link_id = $1
                            AND l.folder_id = $2
                            AND l.uid_validity = $3
                            AND l.uid = batch.uid
                            AND batch.unreadable
                        RETURNING 1
                    )
                    SELECT
                        (SELECT count(*) FROM batch) AS "seen!",
                        (SELECT max(uid) FROM batch) AS "last",
                        (SELECT count(*) FROM retired) AS "retired!",
                        (SELECT count(*) FROM deleted) AS "deleted!"
                    "#,
                    link,
                    job.folder_id,
                    job.uid_validity,
                    job.after_uid,
                    now,
                    batch,
                )
                .fetch_one(&mut *tx)
                .await
                .map_err(db_error)?;
                (step.seen, step.last, step.retired, step.deleted)
            };
            let (seen, last, kept, deleted) = step;
            retired = kept;
            retired_unreadable = deleted;
            if seen < batch {
                sqlx::query!(
                    r#"
                    DELETE FROM imap_location_retirements
                    WHERE link_id = $1 AND folder_id = $2 AND uid_validity = $3
                    "#,
                    link,
                    job.folder_id,
                    job.uid_validity,
                )
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
                job_done = true;
            } else if let Some(last) = last {
                sqlx::query!(
                    r#"
                    UPDATE imap_location_retirements
                    SET after_uid = $4
                    WHERE link_id = $1 AND folder_id = $2 AND uid_validity = $3
                    "#,
                    link,
                    job.folder_id,
                    job.uid_validity,
                    last,
                )
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
            }
        }
        let retirements_left = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM imap_location_retirements WHERE link_id = $1) AS "left!""#,
            link,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db_error)?;
        // A data-modifying CTE's siblings still see the rows it deletes, so the orphan
        // check treats the expiring rows as gone explicitly.
        let expired = sqlx::query!(
            r#"
            WITH due AS (
                SELECT folder_id, uid_validity, uid
                FROM imap_message_locations
                WHERE link_id = $1
                    AND vanished_at < $2
                ORDER BY vanished_at
                LIMIT $3
            ),
            expired AS (
                DELETE FROM imap_message_locations l
                USING due
                WHERE l.link_id = $1
                    AND l.folder_id = due.folder_id
                    AND l.uid_validity = due.uid_validity
                    AND l.uid = due.uid
                RETURNING l.message_id, l.folder_id, l.uid_validity, l.uid
            ),
            gone AS (
                SELECT message_id, count(*) AS expired_rows
                FROM expired
                GROUP BY message_id
            ),
            -- Orphaned when every location of the message is in this batch: count at
            -- most rows + 1 of its locations, so a hot message costs one bounded probe.
            orphaned AS (
                SELECT g.message_id
                FROM gone g
                WHERE (
                        SELECT count(*)
                        FROM (
                            SELECT 1
                            FROM imap_message_locations l
                            WHERE l.link_id = $1 AND l.message_id = g.message_id
                            LIMIT g.expired_rows + 1
                        ) found
                    ) = g.expired_rows
                    AND NOT EXISTS (
                        SELECT 1 FROM imap_move_reservations r
                        WHERE r.link_id = $1 AND r.message_id = g.message_id)
            ),
            deleted AS (
                DELETE FROM imap_state_entries s
                USING orphaned o
                WHERE s.link_id = $1
                    AND s.kind IN ('message', 'sent_source')
                    AND s.key = o.message_id
                    AND NOT EXISTS (
                        SELECT 1
                        FROM imap_state_entries fallback
                        WHERE fallback.link_id = $1
                            AND fallback.kind = 'message'
                            AND fallback.key = o.message_id
                            AND (fallback.document ->> 'sourceComplete')::boolean
                            AND fallback.document ->> 'draftCorrelation' IS NOT NULL)
                RETURNING s.kind
            )
            SELECT
                (SELECT count(*) FROM expired) AS "expired!",
                (SELECT count(*) FROM deleted WHERE kind = 'message') AS "deleted_messages!"
            "#,
            link,
            vanished_before,
            batch,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db_error)?;
        // Expired reservations, and the messages a reservation was the last
        // reference of (an app-sent fallback is kept).
        let reservations = sqlx::query!(
            r#"
            WITH due AS (
                SELECT folder_id, message_id
                FROM imap_move_reservations
                WHERE link_id = $1
                    AND reserved_at < $2
                ORDER BY reserved_at
                LIMIT $3
            ),
            expired AS (
                DELETE FROM imap_move_reservations r
                USING due
                WHERE r.link_id = $1
                    AND r.folder_id = due.folder_id
                    AND r.message_id = due.message_id
                RETURNING r.folder_id, r.message_id
            ),
            gone AS (
                SELECT message_id, count(*) AS expired_rows
                FROM expired
                GROUP BY message_id
            ),
            orphaned AS (
                SELECT g.message_id
                FROM gone g
                WHERE NOT EXISTS (
                        SELECT 1 FROM imap_message_locations l
                        WHERE l.link_id = $1 AND l.message_id = g.message_id)
                    AND (
                        SELECT count(*)
                        FROM (
                            SELECT 1
                            FROM imap_move_reservations r
                            WHERE r.link_id = $1 AND r.message_id = g.message_id
                            LIMIT g.expired_rows + 1
                        ) found
                    ) = g.expired_rows
            ),
            deleted AS (
                DELETE FROM imap_state_entries s
                USING orphaned o
                WHERE s.link_id = $1
                    AND s.kind IN ('message', 'sent_source')
                    AND s.key = o.message_id
                    AND NOT EXISTS (
                        SELECT 1
                        FROM imap_state_entries fallback
                        WHERE fallback.link_id = $1
                            AND fallback.kind = 'message'
                            AND fallback.key = o.message_id
                            AND (fallback.document ->> 'sourceComplete')::boolean
                            AND fallback.document ->> 'draftCorrelation' IS NOT NULL)
                RETURNING s.kind
            )
            SELECT
                (SELECT count(*) FROM expired) AS "expired!",
                (SELECT count(*) FROM deleted WHERE kind = 'message') AS "deleted_messages!"
            "#,
            link,
            reserved_before,
            batch,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db_error)?;
        let count = |value: i64| u32::try_from(value).map_err(corrupt_state);
        let round = Maintenance {
            retired: count(retired)?,
            retired_unreadable: count(retired_unreadable)?,
            retirements_left,
            expired: count(expired.expired)?,
            deleted_messages: count(expired.deleted_messages)?
                .saturating_add(count(reservations.deleted_messages)?),
            expired_reservations: count(reservations.expired)?,
        };
        let wrote = job_done
            || voided > 0
            || round.retired > 0
            || round.retired_unreadable > 0
            || round.expired > 0
            || round.deleted_messages > 0
            || round.expired_reservations > 0;
        if !wrote {
            tx.rollback().await.map_err(db_error)?;
            return Ok(round);
        }
        if round.deleted_messages > 0 {
            account.state.mark_notification_pending();
        }
        self.commit_fenced(tx, account).await?;
        Ok(round)
    }

    async fn unreadable_count(&self, account: &Account) -> Result<u32, Error> {
        let count = sqlx::query_scalar!(
            r#"
            SELECT count(*) AS "count!"
            FROM imap_message_locations
            WHERE link_id = $1
                AND unreadable_reason IS NOT NULL
                AND unreadable_reason <> 'pending'
            "#,
            account.binding.link_id,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(db_error)?;
        u32::try_from(count).map_err(corrupt_state)
    }
}
