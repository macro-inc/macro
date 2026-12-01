//! Postgres repository for databases, tables, columns and row identities;
//! cells are entity properties, written through the properties adapter.

mod creation;
mod folders;
/// The change journal's statements, shared with the cell store's batches.
pub(crate) mod journal;
mod references;
/// Row identity statements, shared with the cell store's batches.
pub(crate) mod rows;
mod saved_queries;
/// Schema statements of the cell store's batches.
pub(crate) mod schema;
mod sharing;
mod stored;
#[cfg(test)]
mod test;
/// View and card-place statements, shared with the cell store's batches.
pub(crate) mod views;

include!("pg_databases_repo_body.rs");

/// The databases filed in folders, for a folder trash to return to the root.
#[derive(Debug, Clone)]
pub struct PgDatabaseFolders {
    pool: PgPool,
}

impl PgDatabaseFolders {
    /// Unfile databases over the pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Return the databases filed directly in any of `project_ids` to the
    /// root, without the grants those folders passed down. A database is not
    /// trashed with its folder, so trashing the folder files it at the root,
    /// as purging the folder does.
    pub async fn unfile_from_projects(
        &self,
        project_ids: &[String],
    ) -> Result<(), PgDatabasesRepoError> {
        folders::unfile_from_projects(&self.pool, project_ids).await
    }
}

impl<Properties> PgDatabasesRepo<Properties> {
    /// Every table of a live database with a derived column, ordered by
    /// database and table.
    pub async fn tables_with_derived_columns(
        &self,
    ) -> Result<Vec<(DatabaseId, TableId)>, PgDatabasesRepoError> {
        let rows = sqlx::query!(
            r#"
            SELECT DISTINCT t.database_id, t.id
            FROM database_columns c
            JOIN database_tables t ON t.id = c.table_id
            JOIN database_entities d ON d.database_id = t.database_id
            WHERE c.config ->> 'kind' = 'derived' AND d.trashed_at IS NULL
            ORDER BY t.database_id, t.id
            "#
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                (
                    DatabaseId::from_uuid(row.database_id),
                    TableId::from_uuid(row.id),
                )
            })
            .collect())
    }
}
