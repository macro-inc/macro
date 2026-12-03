//! Commit pipeline storage changes and their activity in one transaction.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use activity::{Activity, Attribution, CommonAction};
use databases::domain::{
    models::{AppliedOps, OpBatch, Viewer},
    storage::DatabaseStorageTransactions,
};
use models_databases::{DatabaseOp, OpResult, RowChanges, RowsChange, RowsResult, ViewChange};
use models_properties::service::property_value::PropertyValue;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::{PgPipelineRepo, Pipeline, PipelineRecordType};
use crate::domain::pipelines::{PipelineError, storage};

/// Persisted cells and the primary record of one explicitly selected row.
#[derive(Default, PartialEq)]
struct RowSnapshot {
    cells: BTreeMap<Uuid, serde_json::Value>,
    record: Option<Uuid>,
}

/// Snapshot only requested rows, including their primary record before deletion.
#[tracing::instrument(name = "crm.pipeline.activity_snapshot", skip_all, fields(pipeline_id = %pipeline.id, rows = entity_access::domain::telemetry::span_count(rows.len())), err)]
async fn snapshots(
    tx: &mut Transaction<'static, Postgres>,
    pipeline: &Pipeline,
    rows: &BTreeSet<Uuid>,
) -> Result<HashMap<Uuid, RowSnapshot>, sqlx::Error> {
    if rows.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<_> = rows.iter().copied().collect();
    // Fence row IDs before table/cell predicates so stale statistics cannot
    // choose a whole-pipeline scan. Each cell lookup starts at its row key.
    let mut snapshots: HashMap<Uuid, RowSnapshot> = HashMap::new();
    for rows in rows.chunks(256) {
        let cells = sqlx::query!(
            r#"SELECT r.id AS row_id, c.id AS "column_id?", ep.values
           FROM (
               SELECT id, table_id FROM database_rows WHERE id = ANY($1) OFFSET 0
           ) r
           LEFT JOIN LATERAL (
               SELECT property_definition_id, values FROM entity_properties
               WHERE entity_id = r.id::text AND entity_type = 'DATABASE_ROW'
               OFFSET 0
           ) ep ON TRUE
           LEFT JOIN database_columns c
             ON c.table_id = $2 AND c.property_definition_id = ep.property_definition_id
           WHERE r.table_id = $2"#,
            &rows,
            pipeline.table_id.into_uuid(),
        )
        .fetch_all(&mut **tx)
        .await?;
        for cell in cells {
            let snapshot = snapshots.entry(cell.row_id).or_default();
            let (Some(column), Some(value)) = (cell.column_id, cell.values) else {
                continue;
            };
            if column == pipeline.primary_column_id.into_uuid()
                && let Ok(PropertyValue::EntityRef(references)) =
                    serde_json::from_value(value.clone())
            {
                snapshot.record = references
                    .first()
                    .and_then(|reference| reference.entity_id.parse().ok());
            }
            snapshot.cells.insert(column, value);
        }
    }
    Ok(snapshots)
}

/// Keep shared history inside the team that can see the source pipeline.
async fn records_owned_by_team(
    tx: &mut Transaction<'static, Postgres>,
    kind: PipelineRecordType,
    team: Uuid,
    records: &BTreeSet<Uuid>,
) -> Result<Vec<Uuid>, sqlx::Error> {
    let ids: Vec<_> = records.iter().copied().collect();
    let mut owned = Vec::new();
    for ids in ids.chunks(256) {
        let mut found = match kind {
            PipelineRecordType::Company => sqlx::query_scalar!(
                "SELECT id FROM (SELECT id, team_id FROM crm_companies WHERE id = ANY($1) OFFSET 0) requested WHERE team_id = $2",
                ids, team,
            ).fetch_all(&mut **tx).await?,
            PipelineRecordType::Contact => sqlx::query_scalar!(
                "SELECT id FROM (SELECT id, team_id FROM crm_contacts WHERE id = ANY($1) OFFSET 0) requested WHERE team_id = $2",
                ids, team,
            ).fetch_all(&mut **tx).await?,
        };
        owned.append(&mut found);
    }
    owned.sort_unstable();
    Ok(owned)
}

impl<Database: Send + Sync> PgPipelineRepo<Database> {
    /// Commit a validated host batch and its history under the same transaction.
    #[tracing::instrument(name = "crm.pipeline.write", skip_all, fields(pipeline_id = %pipeline.id, events = tracing::field::Empty, changed_rows = tracing::field::Empty), err)]
    pub(super) async fn apply_with_activity<D>(
        &self,
        mut tx: Transaction<'static, Postgres>,
        databases: &D,
        pipeline: &Pipeline,
        viewer: Viewer,
        batch: OpBatch,
        attribution: Option<Attribution>,
    ) -> Result<AppliedOps, PipelineError>
    where
        D: DatabaseStorageTransactions<Transaction = Transaction<'static, Postgres>>,
    {
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        let Some(attribution) = attribution else {
            let applied = databases
                .apply_storage_ops_in(&mut tx, pipeline.database_id, viewer, batch)
                .await?;
            tx.commit().await.map_err(storage)?;
            tracing::Span::current().record("events", 0);
            return Ok(applied);
        };
        let mut rows = BTreeSet::new();
        let mut schema_changed = false;
        for op in &batch.ops {
            match op {
                DatabaseOp::Rows {
                    change: RowsChange::Insert { ids: Some(ids), .. },
                    ..
                }
                | DatabaseOp::Rows {
                    change: RowsChange::Delete { rows: ids },
                    ..
                }
                | DatabaseOp::Rows {
                    change:
                        RowsChange::Update {
                            changes: RowChanges::Uniform { rows: ids, .. },
                        },
                    ..
                } => {
                    rows.extend(ids.iter().map(|id| id.into_uuid()));
                }
                DatabaseOp::Rows {
                    change:
                        RowsChange::Update {
                            changes: RowChanges::PerRow { rows: changes },
                        },
                    ..
                } => {
                    rows.extend(changes.iter().map(|row| row.row.into_uuid()));
                }
                DatabaseOp::Rows {
                    change: RowsChange::Insert { ids: None, .. },
                    ..
                } => {}
                DatabaseOp::View {
                    change: ViewChange::MoveCard { row, .. },
                    ..
                } => {
                    rows.insert(row.into_uuid());
                }
                _ => {
                    schema_changed = true;
                }
            }
        }
        let before = snapshots(&mut tx, pipeline, &rows).await.map_err(storage)?;
        let applied = databases
            .apply_storage_ops_in(&mut tx, pipeline.database_id, viewer, batch)
            .await?;
        for result in &applied.results {
            if let OpResult::Rows {
                change: RowsResult::Inserted { rows: inserted },
                ..
            } = result
            {
                rows.extend(inserted.iter().map(|id| id.into_uuid()));
            }
        }
        let after = snapshots(&mut tx, pipeline, &rows).await.map_err(storage)?;
        let changed: Vec<_> = rows
            .iter()
            .filter(|row| before.get(row) != after.get(row))
            .collect();
        let mut events = Vec::new();
        let occurred_at = chrono::Utc::now();
        let source = Uuid::now_v7();
        if !changed.is_empty() || (schema_changed && !applied.changes.is_empty()) {
            events.push(Activity::attributed(
                source,
                0,
                attribution.clone(),
                activity::EntityType::CrmPipeline,
                pipeline.id.to_string(),
                CommonAction::Edited,
                occurred_at,
            ));
        }
        if pipeline.sharing == super::PipelineSharing::Team
            && let Some(record_type) = pipeline.record_type
        {
            let records: BTreeSet<_> = changed
                .iter()
                .flat_map(|row| {
                    [
                        before.get(row).and_then(|value| value.record),
                        after.get(row).and_then(|value| value.record),
                    ]
                    .into_iter()
                    .flatten()
                })
                .collect();
            for (index, record) in
                records_owned_by_team(&mut tx, record_type, pipeline.team_id, &records)
                    .await
                    .map_err(storage)?
                    .into_iter()
                    .enumerate()
            {
                let ordinal = u32::try_from(index + 1).map_err(storage)?;
                // Record history confirms a change but never copies private
                // pipeline names, stage values, owners, or identifiers.
                events.push(Activity::attributed(
                    source,
                    ordinal,
                    attribution.clone(),
                    match record_type {
                        PipelineRecordType::Company => activity::EntityType::CrmCompany,
                        PipelineRecordType::Contact => activity::EntityType::CrmContact,
                    },
                    record.to_string(),
                    CommonAction::Edited,
                    occurred_at,
                ));
            }
        }
        tracing::Span::current().record(
            "events",
            entity_access::domain::telemetry::span_count(events.len()),
        );
        tracing::Span::current().record(
            "changed_rows",
            entity_access::domain::telemetry::span_count(changed.len()),
        );
        activity::outbound::pg_activity_repo::insert_activities(&mut *tx, &events)
            .await
            .map_err(storage)?;
        tx.commit().await.map_err(storage)?;
        Ok(applied)
    }
}
