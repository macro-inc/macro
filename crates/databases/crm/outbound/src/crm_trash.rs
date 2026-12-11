//! The CRM Trash's expiry, for the deleted-item poller. A removal whose time
//! in the Trash is over goes for good with its copies of the removed records,
//! and with what other features filed under those records: their own property
//! values, favorites, notifications and pipeline entries. Their parked
//! discussions go with the copies (`trg_purge_parked_crm_discussions`).
//! References other items hold to a record stay, and read as unavailable.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use databases_core::storage::DatabaseStorageTransactions;
use databases_types::{DatabaseOp, EntityKind, RowId, RowsChange, TableId};
use entity_kind::EntityType as ItemType;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use properties_types::EntityType as PropertyEntityType;
use serde_json::Value;
use sqlx::{Connection, PgConnection, PgPool, Postgres, Transaction};
use tracing::Instrument;
use uuid::Uuid;
use {
    databases_core::models::DatabaseError, databases_core::models::DatabaseId,
    databases_core::models::OpBatch, databases_core::models::Viewer,
};

use crate::database_locks::lock_tables;

/// Why a removal could not be purged. It stays in the Trash for the next run.
#[derive(Debug, thiserror::Error)]
pub enum PurgeError {
    /// A query failed.
    #[error("a CRM Trash purge query failed")]
    Database(#[from] sqlx::Error),
    /// The databases write path refused to delete a pipeline entry.
    #[error("the databases write path refused to delete a pipeline entry")]
    Storage(#[source] DatabaseError),
    /// Pipelines kept gaining entries for the records while they were locked.
    #[error("pipelines kept gaining entries for the purged records")]
    Contended,
    /// The removal's `removed_by` is no user id to attribute the deleted
    /// pipeline entries to.
    #[error("the removal names no user who removed it")]
    Remover,
}

impl PurgeError {
    fn kind(&self) -> &'static str {
        match self {
            Self::Database(_) => "database",
            Self::Storage(_) => "storage",
            Self::Contended => "contended",
            Self::Remover => "remover",
        }
    }
}

/// What one purge run did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PurgeReport {
    /// The removals deleted for good.
    pub purged: u64,
    /// The removals an error left in the Trash for the next run.
    pub failed: Vec<Uuid>,
    /// The run stopped at its deadline, leaving any further expired
    /// removals, and the one it was purging, for the next run.
    pub deadline_reached: bool,
}

/// Deletes expired CRM Trash removals, and their records' pipeline entries
/// through the databases write path.
pub struct CrmTrashPurge<Databases> {
    pool: PgPool,
    databases: Databases,
}

/// What became of the next expired removal.
enum Next {
    Purged,
    /// No expired removal is left that this run may take.
    Empty,
    /// The stop time came while purging it, and it was rolled back.
    Stopped,
}

struct ExpiredRemoval {
    id: Uuid,
    remover: MacroUserIdStr<'static>,
}

/// A pipeline row whose primary cell names a purged record.
struct PipelineEntry {
    pipeline_id: Uuid,
    database_id: Uuid,
    table_id: Uuid,
    row_id: Uuid,
    values: Value,
}

impl<Databases> CrmTrashPurge<Databases>
where
    Databases: DatabaseStorageTransactions<Transaction = Transaction<'static, Postgres>>,
{
    /// The purge over `pool`, deleting pipeline entries through `databases`.
    pub fn new(pool: PgPool, databases: Databases) -> Self {
        Self { pool, databases }
    }

    /// Delete the removals whose time in the Trash is over, oldest first, at
    /// most `limit` per call, each in its own transaction. A removal that
    /// fails stays for the next run without holding up the ones after it.
    /// No removal starts at or after `stop_at`, and one still running then
    /// is rolled back.
    #[tracing::instrument(name = "crm.trash.purge", skip(self), fields(purged = tracing::field::Empty, failed = tracing::field::Empty, deadline_reached = tracing::field::Empty))]
    pub async fn purge_expired(
        &self,
        now: DateTime<Utc>,
        limit: u32,
        stop_at: std::time::Instant,
    ) -> PurgeReport {
        let mut report = PurgeReport::default();
        for _ in 0..limit {
            if std::time::Instant::now() >= stop_at {
                report.deadline_reached = true;
                break;
            }
            match self.purge_next(now, &report.failed, stop_at).await {
                Ok(Next::Purged) => report.purged += 1,
                Ok(Next::Empty) => break,
                Ok(Next::Stopped) => {
                    report.deadline_reached = true;
                    break;
                }
                Err((Some(removal), error)) => {
                    tracing::error!(removal_id = %removal, error.kind = error.kind(), error = %error, "a CRM Trash removal could not be purged");
                    report.failed.push(removal);
                }
                Err((None, error)) => {
                    tracing::error!(error.kind = error.kind(), error = %error, "the CRM Trash could not be read");
                    break;
                }
            }
        }
        let span = tracing::Span::current();
        span.record("purged", report.purged);
        span.record("failed", report.failed.len());
        span.record("deadline_reached", report.deadline_reached);
        report
    }

    /// Purge the oldest expired removal no other purge holds, other than
    /// `skipped`, rolling it back if `stop_at` comes first.
    async fn purge_next(
        &self,
        now: DateTime<Utc>,
        skipped: &[Uuid],
        stop_at: std::time::Instant,
    ) -> Result<Next, (Option<Uuid>, PurgeError)> {
        let mut tx = self.pool.begin().await.map_err(|e| (None, e.into()))?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| (None, e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| (None, e.into()))?;
        let Some(row) = sqlx::query!(
            r#"SELECT id, removed_by FROM crm_record_removals
               WHERE purge_after <= $1 AND id <> ALL($2)
               ORDER BY purge_after, id LIMIT 1
               FOR UPDATE SKIP LOCKED"#,
            now,
            skipped,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| (None, e.into()))?
        else {
            return Ok(Next::Empty);
        };
        let removal_id = row.id;
        let failed = |error: PurgeError| (Some(removal_id), error);
        let remover = MacroUserIdStr::parse_from_str(&row.removed_by)
            .map(CowLike::into_owned)
            .map_err(|_| failed(PurgeError::Remover))?;
        let removal = ExpiredRemoval {
            id: removal_id,
            remover,
        };
        let span = tracing::info_span!(
            "crm.trash.purge_removal",
            removal_id = %removal.id,
            companies = tracing::field::Empty,
            contacts = tracing::field::Empty,
            entries = tracing::field::Empty,
            values = tracing::field::Empty,
            favorites = tracing::field::Empty,
            notifications = tracing::field::Empty,
        );
        let purged = tokio::time::timeout_at(
            tokio::time::Instant::from_std(stop_at),
            self.purge_in(&mut tx, &removal).instrument(span),
        )
        .await;
        match purged {
            Ok(purged) => purged.map_err(failed)?,
            Err(_) => {
                // A dropped transaction only queues its rollback, which a
                // frozen Lambda may never send, leaving the pipelines locked.
                // The connection first hands back the cancelled statement's
                // own error, within its timeouts; then the rollback is sent.
                while let Err(sqlx::Error::Database(_)) = tx.ping().await {}
                tx.rollback().await.map_err(|e| failed(e.into()))?;
                return Ok(Next::Stopped);
            }
        }
        tx.commit().await.map_err(|e| failed(e.into()))?;
        Ok(Next::Purged)
    }

    async fn purge_in(
        &self,
        tx: &mut Transaction<'static, Postgres>,
        removal: &ExpiredRemoval,
    ) -> Result<(), PurgeError> {
        // A copy whose record CRM has under the same id again names nothing
        // to clean up.
        let copies = sqlx::query!(
            r#"SELECT record_type, record_id FROM crm_removed_records copy
               WHERE removal_id = $1
                 AND NOT EXISTS (SELECT 1 FROM crm_companies c WHERE c.id = copy.record_id)
                 AND NOT EXISTS (SELECT 1 FROM crm_contacts c WHERE c.id = copy.record_id)
               ORDER BY record_type, record_id"#,
            removal.id,
        )
        .fetch_all(&mut **tx)
        .await?;
        let (companies, contacts): (Vec<_>, Vec<_>) = copies
            .into_iter()
            .partition(|copy| copy.record_type == "company");
        let companies: Vec<Uuid> = companies.into_iter().map(|copy| copy.record_id).collect();
        let contacts: Vec<Uuid> = contacts.into_iter().map(|copy| copy.record_id).collect();
        let span = tracing::Span::current();
        span.record("companies", companies.len());
        span.record("contacts", contacts.len());

        let (mut values, mut favorites, mut notifications) = (0, 0, 0);
        for (property_type, item_type, ids) in [
            (
                PropertyEntityType::Company,
                ItemType::CrmCompany,
                &companies,
            ),
            (PropertyEntityType::Contact, ItemType::CrmContact, &contacts),
        ] {
            let ids: Vec<String> = ids.iter().map(Uuid::to_string).collect();
            values += properties_outbound::record_removal::delete_entity_values_in(
                tx,
                property_type,
                &ids,
            )
            .await?;
            favorites +=
                favorites_outbound::removal::delete_favorites_in(tx, item_type, &ids).await?;
            notifications +=
                notification_outbound::removal::delete_notifications_in(tx, item_type, &ids)
                    .await?;
        }
        span.record("values", values);
        span.record("favorites", favorites);
        span.record("notifications", notifications);

        sqlx::query!("DELETE FROM crm_record_removals WHERE id = $1", removal.id)
            .execute(&mut **tx)
            .await?;

        // Last, so writes to those pipelines wait only on the row deletes.
        let entries = self
            .delete_pipeline_entries(tx, &removal.remover, &companies, &contacts)
            .await?;
        span.record("entries", entries);
        Ok(())
    }

    /// Delete the pipeline rows, trashed pipelines' too, whose primary cell
    /// names only purged records, one batch per database through the
    /// databases write path, attributed to whoever made the removal. Locks
    /// the pipelines as their lifecycle readers do and the tables as their
    /// writers do, then reads the entries again until no new one appears.
    async fn delete_pipeline_entries(
        &self,
        tx: &mut Transaction<'static, Postgres>,
        remover: &MacroUserIdStr<'static>,
        companies: &[Uuid],
        contacts: &[Uuid],
    ) -> Result<usize, PurgeError> {
        if companies.is_empty() && contacts.is_empty() {
            return Ok(0);
        }
        let mut locked_pipelines: Vec<Uuid> = Vec::new();
        let mut locked_tables: Vec<Uuid> = Vec::new();
        let entries = 'stable: {
            for _ in 0..3 {
                let entries = pipeline_entries(tx, companies, contacts).await?;
                let mut pipelines: Vec<Uuid> = entries
                    .iter()
                    .map(|entry| entry.pipeline_id)
                    .filter(|id| !locked_pipelines.contains(id))
                    .collect();
                pipelines.sort_unstable();
                pipelines.dedup();
                let mut tables: Vec<Uuid> = entries
                    .iter()
                    .map(|entry| entry.table_id)
                    .filter(|id| !locked_tables.contains(id))
                    .collect();
                tables.sort_unstable();
                tables.dedup();
                if pipelines.is_empty() && tables.is_empty() {
                    break 'stable entries;
                }
                sqlx::query_scalar!(
                    "SELECT id FROM crm_pipeline_entities WHERE id = ANY($1) ORDER BY id FOR SHARE",
                    &pipelines,
                )
                .fetch_all(&mut **tx)
                .await?;
                lock_tables(tx, &tables).await?;
                locked_pipelines.extend(pipelines);
                locked_tables.extend(tables);
            }
            return Err(PurgeError::Contended);
        };

        let mut by_database: BTreeMap<Uuid, BTreeMap<Uuid, Vec<RowId>>> = BTreeMap::new();
        let mut deleted = 0;
        for entry in entries {
            if !names_only(&entry.values, companies, contacts) {
                continue;
            }
            by_database
                .entry(entry.database_id)
                .or_default()
                .entry(entry.table_id)
                .or_default()
                .push(RowId::from_uuid(entry.row_id));
            deleted += 1;
        }
        for (database, tables) in by_database {
            let ops = tables
                .into_iter()
                .map(|(table, rows)| DatabaseOp::Rows {
                    table: TableId::from_uuid(table),
                    change: RowsChange::Delete { rows },
                })
                .collect::<Vec<_>>();
            self.databases
                .apply_storage_ops_in(
                    tx,
                    DatabaseId::from_uuid(database),
                    Viewer {
                        user_id: remover.clone(),
                        acting_bot: None,
                    },
                    OpBatch::from(ops),
                )
                .await
                .map_err(PurgeError::Storage)?;
        }
        Ok(deleted)
    }
}

/// The rows of every pipeline, trashed ones included, whose primary cell
/// names one of the records. The fence makes each spelling probe
/// `idx_ep_database_row_references_gin` on its own, as the deletion's
/// pipeline count does.
async fn pipeline_entries(
    conn: &mut PgConnection,
    companies: &[Uuid],
    contacts: &[Uuid],
) -> Result<Vec<PipelineEntry>, sqlx::Error> {
    let spellings: Vec<String> = companies
        .iter()
        .chain(contacts)
        .flat_map(|id| {
            let lower = id.to_string();
            let upper = lower.to_uppercase();
            [lower, upper]
        })
        .collect();
    let rows = sqlx::query!(
        r#"SELECT DISTINCT p.id AS "pipeline_id!", p.database_id AS "database_id!",
                  r.table_id AS "table_id!", r.id AS "row_id!", ep.values AS "values!"
           FROM UNNEST($1::text[]) AS record(id)
           CROSS JOIN LATERAL (
               SELECT ep.entity_id, ep.property_definition_id, ep.values FROM entity_properties ep
               WHERE ep.entity_type = 'DATABASE_ROW'
                 AND ep.values ->> 'type' = 'EntityReference'
                 AND ep.values -> 'value' @> jsonb_build_array(jsonb_build_object('entity_id', record.id))
               OFFSET 0
           ) ep
           JOIN database_rows r
             ON r.id = (CASE
                 WHEN ep.entity_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                 THEN ep.entity_id
             END)::uuid
           JOIN crm_pipeline_entities p ON p.table_id = r.table_id
           JOIN database_columns c
             ON c.id = p.primary_column_id
            AND c.table_id = r.table_id
            AND c.property_definition_id = ep.property_definition_id
           ORDER BY "pipeline_id!", "row_id!""#,
        &spellings,
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| PipelineEntry {
            pipeline_id: row.pipeline_id,
            database_id: row.database_id,
            table_id: row.table_id,
            row_id: row.row_id,
            values: row.values,
        })
        .collect())
}

/// Whether a primary cell names records, and only records being purged: an
/// entry that also names a record CRM still has keeps its row.
fn names_only(values: &Value, companies: &[Uuid], contacts: &[Uuid]) -> bool {
    let company: &str = EntityKind::Company.into();
    let contact: &str = EntityKind::Contact.into();
    values
        .get("value")
        .and_then(Value::as_array)
        .is_some_and(|references| {
            !references.is_empty()
                && references.iter().all(|reference| {
                    let id = reference
                        .get("entity_id")
                        .and_then(Value::as_str)
                        .and_then(|id| id.parse::<Uuid>().ok());
                    let kind = reference.get("entity_type").and_then(Value::as_str);
                    match (kind, id) {
                        (Some(kind), Some(id)) if kind == company => companies.contains(&id),
                        (Some(kind), Some(id)) if kind == contact => contacts.contains(&id),
                        _ => false,
                    }
                })
        })
}
