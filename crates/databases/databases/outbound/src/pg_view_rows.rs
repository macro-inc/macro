//! PostgreSQL reads in a view's global order, with keyset pagination.

mod query;

use database_sql_engine::{catalog::Table, resolve::SelectQuery};
use databases_core::models::EntityPropertySourceKind;
use databases_core::view_rows::{ViewRowsContext, ViewRowsError, ViewRowsRepository};
use databases_types::{RowId, TableVersion};
use sqlx::PgPool;
use tracing::Instrument;

use crate::viewer_access::load_viewer_source_ids;

/// The database-row read model, including the property values that determine
/// membership and order. Only the selected identities are hydrated afterward.
pub struct PgViewRows {
    pool: PgPool,
}

impl PgViewRows {
    /// Use the primary so accepted edits are visible on the following read.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn persistence(error: sqlx::Error) -> ViewRowsError {
    ViewRowsError::Infrastructure(rootcause::Report::new(error).into())
}

impl ViewRowsRepository for PgViewRows {
    #[tracing::instrument(
        name = "database.view_rows.page",
        skip_all,
        fields(
            database.table_id = %table.id,
            database.page_limit = i64::from(limit),
            database.rows = tracing::field::Empty,
            database.entity_property_joins = tracing::field::Empty,
            database.viewer_sources_count = tracing::field::Empty,
        ),
        err
    )]
    async fn page(
        &self,
        table: &Table,
        query: &SelectQuery,
        version: TableVersion,
        after: Option<RowId>,
        limit: u16,
        context: &ViewRowsContext,
    ) -> Result<Vec<RowId>, ViewRowsError> {
        let ep_plan = query::entity_property_join_plan(table, query, context)?;
        tracing::Span::current().record(
            "database.entity_property_joins",
            ep_plan.active_joins as i64,
        );
        let mut transaction = self
            .pool
            .begin()
            .instrument(tracing::info_span!("database.view_rows.pool.acquire"))
            .await
            .map_err(persistence)?;
        sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *transaction)
            .await
            .map_err(persistence)?;
        let actual = sqlx::query_scalar!(
            "SELECT version FROM database_tables WHERE id = $1 AND database_id = $2",
            table.id.into_uuid(),
            table.database_id.into_uuid(),
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(persistence)?;
        if actual != Some(version.0) {
            return Err(ViewRowsError::Stale);
        }
        let viewer_source_ids = if ep_plan.needs_viewer_sources {
            match &context.viewer_user_id {
                Some(user_id) => load_viewer_source_ids(&mut *transaction, user_id.as_ref())
                    .instrument(tracing::info_span!("database.view_rows.viewer_sources"))
                    .await
                    .map_err(persistence)?,
                None => Vec::new(),
            }
        } else {
            Vec::new()
        };
        tracing::Span::current().record(
            "database.viewer_sources_count",
            viewer_source_ids.len() as i64,
        );
        let mut sql = query::page(table, query, after, limit, context, &viewer_source_ids)?;
        let rows: Vec<uuid::Uuid> = sql
            .build_query_scalar()
            .fetch_all(&mut *transaction)
            .instrument(tracing::info_span!("database.view_rows.select"))
            .await
            .map_err(persistence)?;
        transaction.commit().await.map_err(persistence)?;
        tracing::Span::current().record("database.rows", rows.len() as i64);
        Ok(rows.into_iter().map(RowId::from_uuid).collect())
    }
}

pub(crate) fn needs_entity_access_sources(kind: EntityPropertySourceKind) -> bool {
    matches!(
        kind,
        EntityPropertySourceKind::Document
            | EntityPropertySourceKind::Task
            | EntityPropertySourceKind::Initiative
    )
}
