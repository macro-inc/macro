//! Pipeline metadata and grants, composed with the database domain's writer.

use chrono::{DateTime, Utc};
use crm_core::import_requests::{ImportMark, ImportReceipt, ImportRecordKind, ImportRequest};
use crm_core::pipeline_commercial::CommercialFields;
use crm_core::pipelines::requirements::StageRequirement;
use crm_core::pipelines::{
    ImportRefusal, ImportWriteLock, LockedImportRequest, LockedMember, NamedRecords, Pipeline,
    PipelineBlueprint, PipelineCreated, PipelineLock, PipelineRecordType, PipelineReference,
    PipelineRepo, PipelineRowMatch, PipelineSharing, Reservation,
    records::{PipelineRecord, RankedPipelineRecords},
};
use databases_core::provisioning::DatabaseStorageProvisioner;
use databases_types::OptionId;
use databases_types::{ColumnId, DatabaseId, RowId, TableId, TableVersion};
use entity_access_core::telemetry::span_count;
use entity_access_db_utils::{AccessLevel, EntityAccessSourceType, EntityType};
use permissions_types::share_permission::channel_share_permission::{
    ChannelSharePermission, UpdateChannelSharePermission,
};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

/// Pipeline persistence errors.
#[derive(Debug, thiserror::Error)]
pub enum PipelineRepoError {
    /// SQL failure rolls back the entire operation.
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    /// Database provisioning failure.
    #[error("Database provisioning failed: {0}")]
    Database(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// A pipeline as `get_many` and `lock_live_many` read it.
struct PipelineRow {
    id: Uuid,
    team_id: Uuid,
    record_type: Option<String>,
    database_id: Uuid,
    table_id: Uuid,
    name: String,
    user_id: String,
    created_at: DateTime<Utc>,
    trashed_at: Option<DateTime<Utc>>,
    primary_column_id: Uuid,
    last_activity_column_id: Option<Uuid>,
    commercial_fields: sqlx::types::Json<CommercialFields>,
    default_currency: String,
    team_shared: bool,
}

impl TryFrom<PipelineRow> for Pipeline {
    type Error = PipelineRepoError;

    fn try_from(row: PipelineRow) -> Result<Self, Self::Error> {
        let record_type = match row.record_type.as_deref() {
            None => None,
            Some("company") => Some(PipelineRecordType::Company),
            Some("contact") => Some(PipelineRecordType::Contact),
            Some(_) => {
                return Err(sqlx::Error::Decode("Invalid pipeline record type".into()).into());
            }
        };
        Ok(Pipeline {
            commercial_fields: row.commercial_fields.0,
            default_currency: row.default_currency,
            last_activity_column_id: row.last_activity_column_id.map(ColumnId::from_uuid),
            id: row.id,
            team_id: row.team_id,
            name: row.name,
            user_id: row.user_id,
            record_type,
            database_id: DatabaseId::from_uuid(row.database_id),
            table_id: TableId::from_uuid(row.table_id),
            primary_column_id: ColumnId::from_uuid(row.primary_column_id),
            created_at: row.created_at,
            trashed_at: row.trashed_at,
            sharing: if row.team_shared {
                PipelineSharing::Team
            } else {
                PipelineSharing::Private
            },
        })
    }
}

/// Owns only CRM metadata; database storage is accessed through its domain port.
pub struct PgPipelineRepo<Database> {
    pool: PgPool,
    database: Database,
}

impl<Database> PgPipelineRepo<Database> {
    /// Construct at the application's composition root.
    pub fn new(pool: PgPool, database: Database) -> Self {
        Self { pool, database }
    }

    async fn record_names_in(
        &self,
        tx: &mut Transaction<'static, Postgres>,
        record_type: PipelineRecordType,
        viewer: &str,
        records: &[Uuid],
    ) -> Result<Vec<PipelineRecord>, PipelineRepoError> {
        if records.is_empty() {
            return Ok(Vec::new());
        }
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut **tx)
            .await?;
        // Team records keep the pipeline naming exception for members denied
        // CRM access. Private records (including a contact's private parent)
        // still require their owner and effective CRM access. Each id is read
        // by primary key behind an `OFFSET 0` fence before the team is checked.
        let named = match record_type {
            PipelineRecordType::Company => sqlx::query!(
                r#"
                SELECT
                    requested.id AS "id!",
                    COALESCE(
                        NULLIF(BTRIM(c.custom_name), ''),
                        NULLIF(BTRIM(dd.name), '')
                    ) AS "name?",
                    NULLIF(BTRIM(primary_domain.domain), '') AS "domain?"
                FROM (
                    SELECT
                        ids.id,
                        (
                            SELECT a.company_id
                            FROM crm_company_aliases a
                            WHERE a.retired_id = ids.id
                        ) AS merged_into
                    FROM (SELECT DISTINCT id FROM unnest($2::uuid[]) AS ids (id)) ids
                    OFFSET 0
                ) requested
                CROSS JOIN LATERAL (
                    SELECT id, team_id, user_id, visibility, custom_name, hidden
                    FROM crm_companies
                    WHERE id = COALESCE(requested.merged_into, requested.id)
                    OFFSET 0
                ) c
                JOIN (
                    SELECT team_id, team_role, crm_access
                    FROM team_user
                    WHERE user_id = $1
                    OFFSET 0
                ) tu
                    ON tu.team_id = c.team_id
                LEFT JOIN LATERAL (
                    SELECT d.domain
                    FROM crm_domains d
                    WHERE d.company_id = c.id
                    ORDER BY d.created_at, d.id
                    LIMIT 1
                ) primary_domain ON TRUE
                LEFT JOIN LATERAL (
                    SELECT directory.name
                    FROM crm_domain_directory directory
                    WHERE NULLIF(BTRIM(c.custom_name), '') IS NULL
                      AND LOWER(directory.domain) = LOWER(primary_domain.domain)
                    LIMIT 1
                ) dd ON TRUE
                WHERE (NOT c.hidden OR tu.team_role <> 'member')
                  AND (c.visibility = 'team' OR c.user_id = $1)
                  AND (c.visibility = 'team' OR tu.crm_access OR tu.team_role <> 'member')
                "#,
                viewer,
                records,
            )
            .fetch_all(&mut **tx)
            .await?
            .into_iter()
            .map(|row| PipelineRecord {
                id: row.id,
                name: row.name.or_else(|| row.domain.clone()),
                detail: row.domain,
            })
            .collect(),
            PipelineRecordType::Contact => sqlx::query!(
                r#"
                SELECT
                    requested.id AS "id!",
                    ct.name,
                    ct.email
                FROM (
                    SELECT
                        ids.id,
                        (
                            SELECT a.contact_id
                            FROM crm_contact_aliases a
                            WHERE a.retired_id = ids.id
                        ) AS merged_into
                    FROM (SELECT DISTINCT id FROM unnest($2::uuid[]) AS ids (id)) ids
                    OFFSET 0
                ) requested
                CROSS JOIN LATERAL (
                    SELECT id, team_id, company_id, user_id, visibility, name, email, hidden
                    FROM crm_contacts
                    WHERE id = COALESCE(requested.merged_into, requested.id)
                    OFFSET 0
                ) ct
                JOIN (
                    SELECT team_id, team_role, crm_access
                    FROM team_user
                    WHERE user_id = $1
                    OFFSET 0
                ) tu
                    ON tu.team_id = ct.team_id
                LEFT JOIN LATERAL (
                    SELECT id, user_id, visibility, hidden
                    FROM crm_companies
                    WHERE id = ct.company_id
                    OFFSET 0
                ) co ON ct.company_id IS NOT NULL
                WHERE (NOT (ct.hidden OR co.hidden IS TRUE) OR tu.team_role <> 'member')
                  AND (ct.visibility = 'team' OR ct.user_id = $1)
                  AND (co.id IS NULL OR co.visibility = 'team' OR co.user_id = $1)
                  AND (
                      (ct.visibility = 'team' AND (co.id IS NULL OR co.visibility = 'team'))
                      OR tu.crm_access OR tu.team_role <> 'member'
                  )
                "#,
                viewer,
                records,
            )
            .fetch_all(&mut **tx)
            .await?
            .into_iter()
            .map(|row| {
                let email = row.email.filter(|email| !email.trim().is_empty());
                PipelineRecord {
                    id: row.id,
                    name: row
                        .name
                        .filter(|name| !name.trim().is_empty())
                        .or_else(|| email.clone()),
                    detail: email,
                }
            })
            .collect(),
        };
        Ok(named)
    }

    #[tracing::instrument(name = "crm.pipeline.record_sort_ranks_in", skip_all, err, fields(record_type = record_type.as_str(), records = span_count(records.len())))]
    async fn record_sort_ranks_in(
        &self,
        guard: &mut Transaction<'static, Postgres>,
        record_type: PipelineRecordType,
        viewer: &str,
        records: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, u64>, PipelineRepoError> {
        if records.is_empty() {
            return Ok(std::collections::HashMap::new());
        }
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut **guard)
            .await?;
        let ranks = match record_type {
            PipelineRecordType::Company => {
                sqlx::query_file!("src/pipelines/company_sort_ranks.sql", viewer, records)
                    .fetch_all(&mut **guard)
                    .await?
                    .into_iter()
                    .map(|row| (row.id, u64::try_from(row.rank).unwrap_or(1)))
                    .collect()
            }
            PipelineRecordType::Contact => {
                sqlx::query_file!("src/pipelines/contact_sort_ranks.sql", viewer, records)
                    .fetch_all(&mut **guard)
                    .await?
                    .into_iter()
                    .map(|row| (row.id, u64::try_from(row.rank).unwrap_or(1)))
                    .collect()
            }
        };
        Ok(ranks)
    }
}

impl<Database> PgPipelineRepo<Database>
where
    Database: DatabaseStorageProvisioner<Transaction = Transaction<'static, Postgres>>,
{
    async fn create_in(
        &self,
        transaction: &mut Transaction<'static, Postgres>,
        blueprint: &PipelineBlueprint,
    ) -> Result<PipelineCreated, PipelineRepoError> {
        // The caller holds the team-share guard, which team deletion also
        // takes: a team deleted since the import's preflight is gone now, not
        // a foreign-key failure later.
        if blueprint.import.is_some()
            && sqlx::query_scalar!(
                "SELECT id FROM team WHERE id = $1 FOR KEY SHARE",
                blueprint.team_id
            )
            .fetch_optional(&mut **transaction)
            .await?
            .is_none()
        {
            return Ok(PipelineCreated::Refused(ImportRefusal::TeamChanged));
        }
        self.database
            .create_storage_in(transaction, &blueprint.database)
            .await
            .map_err(|error| PipelineRepoError::Database(Box::new(error)))?;
        sqlx::query!(
            "INSERT INTO crm_pipeline_entities (id, team_id, database_id, table_id, record_type, name, user_id, primary_column_id, commercial_fields, last_activity_column_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            blueprint.id, blueprint.team_id, blueprint.database.id.into_uuid(),
            blueprint.database.table_id.into_uuid(), blueprint.record_type.map(PipelineRecordType::as_str), &blueprint.name, blueprint.creator.as_ref(), blueprint.primary_column_id.into_uuid(),
            sqlx::types::Json(&blueprint.commercial_fields) as _,
            blueprint.last_activity_column_id.map(ColumnId::into_uuid),
        ).execute(&mut **transaction).await?;
        entity_access_db_utils::insert_entity_access_row(
            transaction,
            &blueprint.id,
            EntityType::CrmPipeline,
            blueprint.creator.as_ref(),
            EntityAccessSourceType::User,
            AccessLevel::Owner,
        )
        .await?;
        if blueprint.sharing == PipelineSharing::Team {
            entity_access_db_utils::team_share::upsert_direct(
                transaction,
                &blueprint.id,
                EntityType::CrmPipeline,
                blueprint.team_id,
                AccessLevel::Edit,
            )
            .await?;
        }
        let Some(import) = &blueprint.import else {
            return Ok(PipelineCreated::Created);
        };
        // After the provisioning's writes, just before it commits: the member
        // must still be in the request's team with CRM access, and stays so
        // until the commit. Only this lock and the stamp after it are bounded
        // by the five-second lock_timeout set here; the provisioning's own
        // waits before it are not.
        if let Some(member) = &import.member {
            sqlx::query!("SET LOCAL lock_timeout = '5s'")
                .execute(&mut **transaction)
                .await?;
            let teams = match super::import_requests::lock_member(&mut **transaction, member).await
            {
                Ok(teams) => teams,
                Err(error) if is_lock_contention(&error) => {
                    return Ok(PipelineCreated::Refused(ImportRefusal::Contended));
                }
                Err(error) => return Err(error.into()),
            };
            match teams
                .iter()
                .find(|(team_id, _)| *team_id == import.request.team_id)
            {
                Some((_, true)) => {}
                Some((_, false)) => {
                    return Ok(PipelineCreated::Refused(ImportRefusal::AccessDenied));
                }
                None => return Ok(PipelineCreated::Refused(ImportRefusal::TeamChanged)),
            }
        }
        match super::import_requests::mark(&mut **transaction, import).await {
            Ok(true) => {}
            Ok(false) => return Ok(PipelineCreated::Refused(ImportRefusal::AlreadyMade)),
            // Another write of the request held its receipt past the timeout.
            Err(error) if is_lock_contention(&error) => {
                return Ok(PipelineCreated::Refused(ImportRefusal::Contended));
            }
            Err(error) => return Err(error.into()),
        }
        Ok(PipelineCreated::Created)
    }
}

impl<Database> PipelineRepo for PgPipelineRepo<Database>
where
    Database: DatabaseStorageProvisioner<Transaction = Transaction<'static, Postgres>>,
{
    type Error = PipelineRepoError;

    async fn set_activity_column(
        &self,
        guard: &mut Self::Guard,
        id: Uuid,
        column: ColumnId,
    ) -> Result<(), Self::Error> {
        sqlx::query!(
            "UPDATE crm_pipeline_entities SET last_activity_column_id = $2 WHERE id = $1 AND last_activity_column_id IS NULL",
            id, column.into_uuid(),
        ).execute(&mut **guard).await?;
        Ok(())
    }

    #[tracing::instrument(name = "crm.pipeline.company_activity", skip_all, fields(record_count = records.len()), err)]
    async fn company_activity(
        &self,
        viewer: &str,
        records: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, DateTime<Utc>>, Self::Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let rows = sqlx::query_file!("src/pipelines/company_activity.sql", viewer, records)
            .fetch_all(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(rows
            .into_iter()
            .map(|row| (row.id, row.last_interaction))
            .collect())
    }

    async fn crm_enabled(&self, team: Uuid) -> Result<bool, Self::Error> {
        Ok(
            sqlx::query_scalar!(r#"SELECT TRUE AS "enabled!" FROM team WHERE id = $1"#, team)
                .fetch_optional(&self.pool)
                .await?
                .unwrap_or(false),
        )
    }

    async fn get_many(&self, ids: &[Uuid]) -> Result<Vec<Pipeline>, Self::Error> {
        sqlx::query_as!(
            PipelineRow,
            r#"SELECT p.id, p.team_id, p.record_type, p.database_id, p.table_id,
                      p.name, p.user_id, p.created_at, p.trashed_at, p.primary_column_id, p.last_activity_column_id,
                      p.commercial_fields AS "commercial_fields!: sqlx::types::Json<CommercialFields>",
                      COALESCE((SELECT s.default_currency FROM team_crm_settings s WHERE s.team_id = p.team_id), 'USD') AS "default_currency!",
                      EXISTS (SELECT 1 FROM entity_access ea WHERE ea.entity_id = p.id
                        AND ea.entity_type = 'crm_pipeline' AND ea.source_type = 'team'
                        AND ea.source_id = p.team_id::text) AS "team_shared!"
               FROM crm_pipeline_entities p
               WHERE p.id = ANY($1) ORDER BY p.id"#,
            ids,
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(Pipeline::try_from)
        .collect()
    }

    #[tracing::instrument(skip_all, err, fields(records = span_count(records.len())))]
    async fn referencing_rows(
        &self,
        record_type: PipelineRecordType,
        records: &[Uuid],
        pipeline: Option<Uuid>,
    ) -> Result<Vec<PipelineReference>, Self::Error> {
        let mut records = records.to_vec();
        records.sort_unstable();
        records.dedup();
        // Starts from the records' references, so this reads only the cells
        // that hold one: the partial index needs the literal predicates on
        // `ep`, and the row is joined by the guarded cast, not by `r.id::text`.
        // The CTE stays materialized: a generic plan estimates one pipeline
        // for `$2`/`$3` and would otherwise probe the references once per
        // pipeline. Only a primary cell counts, so an entry's other reference
        // columns, and other databases' rows, are left out.
        let rows = sqlx::query!(
            r#"WITH reference AS MATERIALIZED (
                   SELECT record.id AS record_id, r.id AS row_id, r.table_id, r.position,
                          ep.property_definition_id
                   FROM UNNEST($1::uuid[]) AS record(id)
                   JOIN entity_properties ep
                     ON ep.entity_type = 'DATABASE_ROW'
                    AND ep.values ->> 'type' = 'EntityReference'
                    AND ep.values -> 'value' @> jsonb_build_array(jsonb_build_object('entity_id', record.id::text))
                   -- A row cell's entity id is its row id's canonical text;
                   -- anything else names no row, and must not abort the statement.
                   JOIN database_rows r
                     ON r.id = (CASE
                         WHEN ep.entity_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                         THEN ep.entity_id
                     END)::uuid
               )
               SELECT p.id AS "pipeline_id!", reference.row_id AS "row_id!",
                      reference.record_id AS "record_id!"
               FROM reference
               JOIN crm_pipeline_entities p ON p.table_id = reference.table_id
               JOIN database_columns c
                 ON c.id = p.primary_column_id
                AND c.property_definition_id = reference.property_definition_id
               WHERE p.record_type = $2 AND p.trashed_at IS NULL
                 AND ($3::uuid IS NULL OR p.id = $3)
               ORDER BY p.id, reference.position, reference.row_id"#,
            &records,
            record_type.as_str(),
            pipeline,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| PipelineReference {
                pipeline_id: row.pipeline_id,
                row_id: RowId::from_uuid(row.row_id),
                record_id: row.record_id,
            })
            .collect())
    }

    #[tracing::instrument(skip(self, entity_ids), err, fields(kind = kind.name(), entities = span_count(entity_ids.len())))]
    async fn rows_referencing(
        &self,
        kind: databases_types::EntityKind,
        entity_ids: &[String],
        limit: u16,
    ) -> Result<Vec<PipelineRowMatch>, Self::Error> {
        if entity_ids.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        // Starts from each id's references in the partial
        // `idx_ep_database_row_references_gin`, as `referencing_rows` does:
        // the literal predicates on `ep` let the index apply, the probe is
        // fenced so each id probes it, and the row is joined by the guarded
        // cast, never by `r.id::text`. Any column of a pipeline counts, not
        // only its primary one, and every other database's rows are left
        // out. The CTE stays materialized so ranking and the primary cells
        // are read for the matches only.
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '10s'")
            .execute(&mut *tx)
            .await?;
        let rows = sqlx::query!(
            r#"WITH reference AS MATERIALIZED (
                   SELECT DISTINCT referenced.id AS referenced_id, r.id AS row_id, r.table_id,
                          r.position
                   FROM UNNEST($2::text[]) AS referenced(id)
                   CROSS JOIN LATERAL (
                       SELECT ep.entity_id, ep.property_definition_id
                       FROM entity_properties ep
                       WHERE ep.entity_type = 'DATABASE_ROW'
                         AND ep.values ->> 'type' = 'EntityReference'
                         AND ep.values -> 'value' @> jsonb_build_array(
                             jsonb_build_object('entity_type', $1::text, 'entity_id', referenced.id)
                         )
                       OFFSET 0
                   ) AS cell
                   -- A row cell's entity id is its row id's canonical text;
                   -- anything else names no row, and must not abort the statement.
                   JOIN database_rows r
                     ON r.id = (CASE
                         WHEN cell.entity_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                         THEN cell.entity_id
                     END)::uuid
                   JOIN database_columns c
                     ON c.table_id = r.table_id AND c.property_definition_id = cell.property_definition_id
               ),
               ranked AS (
                   SELECT reference.referenced_id, reference.row_id, p.id AS pipeline_id,
                          p.primary_column_id,
                          row_number() OVER (
                              PARTITION BY reference.referenced_id
                              ORDER BY p.name, p.id, reference.position, reference.row_id
                          ) AS rank
                   FROM reference
                   -- Fenced so each match finds its pipeline by its table,
                   -- rather than a stale plan hashing every pipeline.
                   CROSS JOIN LATERAL (
                       SELECT p.id, p.name, p.primary_column_id
                       FROM crm_pipeline_entities p
                       WHERE p.table_id = reference.table_id AND p.trashed_at IS NULL
                       OFFSET 0
                   ) AS p
               )
               SELECT ranked.referenced_id AS "referenced_id!", ranked.pipeline_id AS "pipeline_id!",
                      ranked.row_id AS "row_id!",
                      CASE WHEN primary_cell.values ->> 'type' = 'EntityReference'
                           THEN primary_cell.values -> 'value' -> 0 ->> 'entity_id'
                      END AS record_id,
                      CASE WHEN primary_cell.values ->> 'type' = 'String'
                           THEN primary_cell.values ->> 'value'
                      END AS title
               FROM ranked
               -- A generic pipeline's primary column can be deleted.
               LEFT JOIN database_columns pc ON pc.id = ranked.primary_column_id
               LEFT JOIN entity_properties primary_cell
                 ON primary_cell.entity_id = ranked.row_id::text
                AND primary_cell.entity_type = 'DATABASE_ROW'
                AND primary_cell.property_definition_id = pc.property_definition_id
               WHERE ranked.rank <= $3
               ORDER BY ranked.referenced_id, ranked.rank"#,
            kind.name(),
            entity_ids,
            i64::from(limit),
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(rows
            .into_iter()
            .map(|row| PipelineRowMatch {
                referenced_id: row.referenced_id,
                pipeline_id: row.pipeline_id,
                row_id: RowId::from_uuid(row.row_id),
                record_id: row.record_id.and_then(|id| id.parse().ok()),
                title: row.title.filter(|title| !title.trim().is_empty()),
            })
            .collect())
    }

    #[tracing::instrument(skip_all, err, fields(record_type = record_type.as_str(), records = span_count(records.len())))]
    async fn record_names(
        &self,
        record_type: PipelineRecordType,
        viewer: &str,
        records: &[Uuid],
    ) -> Result<Vec<PipelineRecord>, Self::Error> {
        if records.is_empty() {
            return Ok(Vec::new());
        }
        let mut tx = self.pool.begin().await?;
        let named = self
            .record_names_in(&mut tx, record_type, viewer, records)
            .await?;
        tx.commit().await?;
        Ok(named)
    }

    #[tracing::instrument(name = "crm.pipeline.ranked_record_names", skip_all, err, fields(record_type = record_type.as_str(), records = span_count(records.len())))]
    async fn ranked_record_names(
        &self,
        record_type: PipelineRecordType,
        viewer: &str,
        records: &[Uuid],
    ) -> Result<RankedPipelineRecords, Self::Error> {
        if records.is_empty() {
            return Ok(RankedPipelineRecords::default());
        }
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *tx)
            .await?;
        let named = self
            .record_names_in(&mut tx, record_type, viewer, records)
            .await?;
        let named_ids: Vec<Uuid> = named
            .iter()
            .filter(|record| record.name.is_some())
            .map(|record| record.id)
            .collect();
        let ranks = if named_ids.len() <= 1 {
            std::collections::HashMap::new()
        } else {
            self.record_sort_ranks_in(&mut tx, record_type, viewer, &named_ids)
                .await?
        };
        tx.commit().await?;
        Ok(RankedPipelineRecords {
            records: named,
            ranks,
        })
    }

    #[tracing::instrument(name = "crm.pipeline.record_sort_ranks", skip_all, err, fields(record_type = record_type.as_str(), records = span_count(records.len())))]
    async fn record_sort_ranks(
        &self,
        record_type: PipelineRecordType,
        viewer: &str,
        records: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, u64>, Self::Error> {
        if records.is_empty() {
            return Ok(std::collections::HashMap::new());
        }
        let mut tx = self.pool.begin().await?;
        let ranks = self
            .record_sort_ranks_in(&mut tx, record_type, viewer, records)
            .await?;
        tx.commit().await?;
        Ok(ranks)
    }

    type Guard = Transaction<'static, Postgres>;

    #[tracing::instrument(skip_all, err, fields(pipelines = span_count(ids.len())))]
    async fn lock_live_many(
        &self,
        ids: &[Uuid],
    ) -> Result<(Self::Guard, Vec<Pipeline>), Self::Error> {
        let mut tx = self.pool.begin().await?;
        // Readers queued behind a writer also need to release pool connections.
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        // Rows lock in id order, as the sort runs before the lock.
        let pipelines = sqlx::query_as!(
            PipelineRow,
            r#"SELECT p.id, p.team_id, p.record_type, p.database_id, p.table_id,
                      p.name, p.user_id, p.created_at, p.trashed_at, p.primary_column_id, p.last_activity_column_id,
                      p.commercial_fields AS "commercial_fields!: sqlx::types::Json<CommercialFields>",
                      COALESCE((SELECT s.default_currency FROM team_crm_settings s WHERE s.team_id = p.team_id), 'USD') AS "default_currency!",
                      EXISTS (SELECT 1 FROM entity_access ea WHERE ea.entity_id = p.id
                        AND ea.entity_type = 'crm_pipeline' AND ea.source_type = 'team'
                        AND ea.source_id = p.team_id::text) AS "team_shared!"
               FROM crm_pipeline_entities p
               WHERE p.id = ANY($1) AND p.trashed_at IS NULL
               ORDER BY p.id
               FOR SHARE OF p"#,
            ids,
        )
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(Pipeline::try_from)
        .collect::<Result<_, _>>()?;
        Ok((tx, pipelines))
    }

    async fn table_version(&self, table: TableId) -> Result<Option<TableVersion>, Self::Error> {
        Ok(sqlx::query_scalar!(
            "SELECT version FROM database_tables WHERE id = $1",
            table.into_uuid()
        )
        .fetch_optional(&self.pool)
        .await?
        .map(TableVersion))
    }

    async fn table_versions(
        &self,
        tables: &[TableId],
    ) -> Result<std::collections::HashMap<TableId, TableVersion>, Self::Error> {
        let ids: Vec<Uuid> = tables.iter().map(|table| table.into_uuid()).collect();
        Ok(sqlx::query!(
            "SELECT id, version FROM database_tables WHERE id = ANY($1)",
            &ids
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| (TableId::from_uuid(row.id), TableVersion(row.version)))
        .collect())
    }

    async fn lock_live(&self, id: Uuid) -> Result<Option<Self::Guard>, Self::Error> {
        let mut tx = self.pool.begin().await?;
        // Readers queued behind a writer also need to release pool connections.
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let row = sqlx::query!(
            "SELECT id FROM crm_pipeline_entities WHERE id = $1 AND trashed_at IS NULL FOR SHARE",
            id
        )
        .fetch_optional(&mut *tx)
        .await?;
        Ok(row.map(|_| tx))
    }

    async fn lock_live_for_import(
        &self,
        id: Uuid,
    ) -> Result<PipelineLock<Self::Guard>, Self::Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let row = sqlx::query!(
            "SELECT id FROM crm_pipeline_entities WHERE id = $1 AND trashed_at IS NULL FOR SHARE",
            id
        )
        .fetch_optional(&mut *tx)
        .await;
        Ok(match row {
            Ok(Some(_)) => PipelineLock::Locked(tx),
            Ok(None) => PipelineLock::Gone,
            Err(error) if is_lock_contention(&error) => PipelineLock::Contended,
            Err(error) => return Err(error.into()),
        })
    }

    async fn lock_import_write(
        &self,
        id: Uuid,
        team: Uuid,
        records: Option<NamedRecords<'_>>,
    ) -> Result<ImportWriteLock<Self::Guard>, Self::Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        // The team row before the pipeline row: a team deletion locks it
        // first too, then cascades.
        let team =
            match sqlx::query_scalar!(r#"SELECT id FROM team WHERE id = $1 FOR KEY SHARE"#, team,)
                .fetch_optional(&mut *tx)
                .await
            {
                Ok(team) => team,
                Err(error) if is_lock_contention(&error) => return Ok(ImportWriteLock::Contended),
                Err(error) => return Err(error.into()),
            };
        if team.is_none() {
            return Ok(ImportWriteLock::TeamGone);
        }
        match lock_named_records(&mut tx, records).await {
            Ok(true) => {}
            Ok(false) => return Ok(ImportWriteLock::RecordGone),
            Err(error) if is_lock_contention(&error) => return Ok(ImportWriteLock::Contended),
            Err(error) => return Err(error.into()),
        }
        let row = match sqlx::query!("SELECT id FROM crm_pipeline_entities WHERE id = $1 AND trashed_at IS NULL FOR NO KEY UPDATE", id).fetch_optional(&mut *tx).await {
            Ok(row) => row,
            Err(error) if is_lock_contention(&error) => return Ok(ImportWriteLock::Contended),
            Err(error) => return Err(error.into()),
        };
        Ok(match row {
            Some(_) => ImportWriteLock::Locked(tx),
            None => ImportWriteLock::PipelineGone,
        })
    }

    #[tracing::instrument(name = "crm.pipeline.lock_write", skip_all, fields(pipeline_id = %id, contended = tracing::field::Empty))]
    async fn lock_write(
        &self,
        id: Uuid,
        records: Option<NamedRecords<'_>>,
    ) -> Result<PipelineLock<Self::Guard>, Self::Error> {
        let mut tx = self.pool.begin().await?;
        // Queued writers must release connections so the holder can use storage.
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let lock = match lock_named_records(&mut tx, records).await {
            Ok(true) => {
                // Allows foreign-key checks from the storage transaction while serializing
                // all pipeline writers and holding the pipeline against trash/deletion.
                let row = sqlx::query!("SELECT id FROM crm_pipeline_entities WHERE id = $1 AND trashed_at IS NULL FOR NO KEY UPDATE", id).fetch_optional(&mut *tx).await;
                match row {
                    Ok(Some(_)) => PipelineLock::Locked(tx),
                    Ok(None) => PipelineLock::Gone,
                    Err(error) if is_lock_contention(&error) => PipelineLock::Contended,
                    Err(error) => return Err(error.into()),
                }
            }
            Ok(false) => PipelineLock::RecordGone,
            Err(error) if is_lock_contention(&error) => PipelineLock::Contended,
            Err(error) => return Err(error.into()),
        };
        tracing::Span::current().record("contended", matches!(lock, PipelineLock::Contended));
        Ok(lock)
    }

    async fn stage_requirements(&self, id: Uuid) -> Result<Vec<StageRequirement>, Self::Error> {
        let rows = sqlx::query!("SELECT stage_column_id, stage_id, required_column_id FROM crm_pipeline_stage_requirements WHERE pipeline_id = $1 ORDER BY stage_column_id, stage_id, required_column_id", id).fetch_all(&self.pool).await?;
        let mut rules = Vec::new();
        for group in
            rows.chunk_by(|a, b| a.stage_column_id == b.stage_column_id && a.stage_id == b.stage_id)
        {
            rules.push(StageRequirement {
                stage_column_id: ColumnId::from_uuid(group[0].stage_column_id),
                stage_id: OptionId::from_uuid(group[0].stage_id),
                required_column_ids: group
                    .iter()
                    .map(|row| ColumnId::from_uuid(row.required_column_id))
                    .collect(),
            });
        }
        Ok(rules)
    }

    async fn set_stage_requirement(
        &self,
        id: Uuid,
        rule: &StageRequirement,
    ) -> Result<(), Self::Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!("DELETE FROM crm_pipeline_stage_requirements WHERE pipeline_id = $1 AND stage_column_id = $2 AND stage_id = $3", id, rule.stage_column_id.into_uuid(), rule.stage_id.into_uuid()).execute(&mut *tx).await?;
        let fields: Vec<_> = rule
            .required_column_ids
            .iter()
            .map(|id| id.into_uuid())
            .collect();
        sqlx::query!("INSERT INTO crm_pipeline_stage_requirements (pipeline_id, stage_column_id, stage_id, required_column_id) SELECT $1, $2, $3, unnest($4::uuid[]) ON CONFLICT DO NOTHING", id, rule.stage_column_id.into_uuid(), rule.stage_id.into_uuid(), &fields).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn rename(&self, id: Uuid, name: &str) -> Result<(), Self::Error> {
        sqlx::query!("UPDATE crm_pipeline_entities SET name = $2, updated_at = now() WHERE id = $1 AND trashed_at IS NULL", id, name)
            .execute(&self.pool).await?;
        Ok(())
    }

    async fn set_trashed(&self, id: Uuid, trashed: bool) -> Result<(), Self::Error> {
        sqlx::query!("UPDATE crm_pipeline_entities SET trashed_at = CASE WHEN $2 THEN now() ELSE NULL END, updated_at = now() WHERE id = $1", id, trashed)
            .execute(&self.pool).await?;
        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn reserve_import_request(
        &self,
        request: &ImportRequest,
        kind: ImportRecordKind,
    ) -> Result<Reservation, Self::Error> {
        Ok(
            match super::import_requests::reserve(&self.pool, request, kind).await? {
                None => Reservation::TeamGone,
                Some(receipt) if receipt.kind != kind => Reservation::OtherKind,
                Some(receipt) => Reservation::Reserved(receipt),
            },
        )
    }

    #[tracing::instrument(skip_all, err)]
    async fn read_import_request(
        &self,
        request: &ImportRequest,
    ) -> Result<Option<ImportReceipt>, Self::Error> {
        Ok(super::import_requests::read(&self.pool, request).await?)
    }

    async fn current_member_access(
        &self,
        user_id: &str,
    ) -> Result<Option<(Uuid, bool)>, crm_core::model::CrmError> {
        super::member_access::current_member_access(&self.pool, user_id).await
    }

    #[tracing::instrument(skip_all, err)]
    async fn lock_import_request_in(
        &self,
        guard: &mut Self::Guard,
        request: &ImportRequest,
    ) -> Result<LockedImportRequest, Self::Error> {
        match super::import_requests::read_for_update(&mut **guard, request).await {
            Ok(receipt) => Ok(LockedImportRequest::Locked(receipt)),
            // The guard's lock_timeout: another write holds the receipt.
            Err(error) if is_lock_contention(&error) => Ok(LockedImportRequest::Contended),
            Err(error) => Err(error.into()),
        }
    }

    #[tracing::instrument(skip_all, err)]
    async fn lock_member_in(
        &self,
        guard: &mut Self::Guard,
        user: &str,
    ) -> Result<LockedMember, Self::Error> {
        // The guard's transaction already bounds lock waits at five seconds.
        match super::import_requests::lock_member(&mut **guard, user).await {
            Ok(teams) => Ok(LockedMember::Current(teams.first().copied())),
            Err(error) if is_lock_contention(&error) => Ok(LockedMember::Contended),
            Err(error) => Err(error.into()),
        }
    }

    #[tracing::instrument(skip_all, err)]
    async fn mark_import_in(
        &self,
        guard: &mut Self::Guard,
        mark: &ImportMark,
    ) -> Result<bool, Self::Error> {
        Ok(super::import_requests::mark(&mut **guard, mark).await?)
    }

    #[tracing::instrument(skip_all, err)]
    async fn commit_write(&self, guard: Self::Guard) -> Result<(), Self::Error> {
        Ok(guard.commit().await?)
    }

    #[tracing::instrument(skip_all, err)]
    async fn create(&self, blueprint: &PipelineBlueprint) -> Result<PipelineCreated, Self::Error> {
        let mut transaction = self.pool.begin().await?;
        entity_access_db_utils::team_share::acquire_guard(&mut transaction).await?;
        let created = self.create_in(&mut transaction, blueprint).await?;
        // A refused import rolls back with the dropped transaction.
        if created == PipelineCreated::Created {
            transaction.commit().await?;
        }
        Ok(created)
    }

    #[tracing::instrument(skip_all, err)]
    async fn share(
        &self,
        pipeline: &Pipeline,
        sharing: PipelineSharing,
    ) -> Result<(), Self::Error> {
        let mut transaction = self.pool.begin().await?;
        entity_access_db_utils::team_share::acquire_guard(&mut transaction).await?;
        // Serialize sharing with pipeline deletion.
        sqlx::query!(
            "SELECT id FROM crm_pipeline_entities WHERE id = $1 FOR UPDATE",
            pipeline.id
        )
        .fetch_one(&mut *transaction)
        .await?;
        match sharing {
            PipelineSharing::Team => {
                entity_access_db_utils::team_share::upsert_direct(
                    &mut transaction,
                    &pipeline.id,
                    EntityType::CrmPipeline,
                    pipeline.team_id,
                    AccessLevel::Edit,
                )
                .await?
            }
            PipelineSharing::Private => {
                entity_access_db_utils::team_share::delete_direct(
                    &mut transaction,
                    &pipeline.id,
                    EntityType::CrmPipeline,
                    pipeline.team_id,
                )
                .await?
            }
        }
        transaction.commit().await?;
        Ok(())
    }

    async fn channel_grants(&self, id: Uuid) -> Result<Vec<ChannelSharePermission>, Self::Error> {
        Ok(entity_access_db_utils::get_direct_channel_grants(
            &self.pool,
            &id,
            EntityType::CrmPipeline,
        )
        .await?)
    }

    #[tracing::instrument(skip_all, err)]
    async fn update_channel_grants(
        &self,
        id: Uuid,
        grants: &[UpdateChannelSharePermission],
    ) -> Result<bool, Self::Error> {
        // The live lock serializes sharing with trash and deletion.
        let Some(mut transaction) = self.lock_live(id).await? else {
            return Ok(false);
        };
        entity_access_db_utils::update_entity_access_channel_share_permissions(
            &mut transaction,
            &id,
            EntityType::CrmPipeline,
            grants,
        )
        .await?;
        transaction.commit().await?;
        Ok(true)
    }
}

impl<Database: Send + Sync> crm_core::auth::CrmMemberAccess for PgPipelineRepo<Database> {
    async fn member_has_crm_access(
        &self,
        team_id: Uuid,
        user_id: &str,
    ) -> Result<bool, crm_core::model::CrmError> {
        super::member_access::member_has_crm_access(&self.pool, team_id, user_id).await
    }
}

/// Whether `error` is a lock wait that ran past the transaction's
/// `lock_timeout` (SQLSTATE 55P03).
fn is_lock_timeout(error: &sqlx::Error) -> bool {
    error.as_database_error().and_then(|e| e.code()).as_deref() == Some("55P03")
}

/// Lock `records` against deletion (key share, in id order), answering
/// whether every one of them is still there.
async fn lock_named_records(
    conn: &mut PgConnection,
    records: Option<NamedRecords<'_>>,
) -> Result<bool, sqlx::Error> {
    let Some(records) = records else {
        return Ok(true);
    };
    let mut ids = records.ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(true);
    }
    let locked = match records.record_type {
        PipelineRecordType::Company => {
            sqlx::query_scalar!(
                "SELECT id FROM crm_companies WHERE id = ANY($1) ORDER BY id FOR KEY SHARE",
                &ids,
            )
            .fetch_all(&mut *conn)
            .await?
        }
        PipelineRecordType::Contact => {
            sqlx::query_scalar!(
                "SELECT id FROM crm_contacts WHERE id = ANY($1) ORDER BY id FOR KEY SHARE",
                &ids,
            )
            .fetch_all(&mut *conn)
            .await?
        }
    };
    Ok(locked.len() == ids.len())
}

/// [`is_lock_timeout`], or a deadlock victim (40P01): a safety net behind
/// the import write's lock order, so the import retries instead of failing.
fn is_lock_contention(error: &sqlx::Error) -> bool {
    is_lock_timeout(error)
        || error.as_database_error().and_then(|e| e.code()).as_deref() == Some("40P01")
}

#[cfg(test)]
mod test;
