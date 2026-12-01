//! The rows that reference an entity, for the entity's own page.

use super::*;
use crate::domain::models::{MAX_REFERENCING_CANDIDATES, MAX_REFERENCING_ROWS, ReferencingRow};
use crate::domain::ports::DatabaseReferenceReads;
use models_databases::EntityKind;

impl<Repository, Definitions, Cells, Events, Access, Broker> DatabaseReferenceReads
    for DatabasesServiceImpl<Repository, Definitions, Cells, Events, Access, Broker>
where
    Repository: DatabasesRepo,
    Definitions: ColumnDefinitionStore,
    Cells: CellStore,
    Events: TableEventPublisher,
    Access: AccessDirectory,
    Broker: MacroEventBroker,
{
    #[tracing::instrument(
        name = "databases.rows_referencing",
        skip_all,
        fields(
            kind = kind.name(),
            entities = entity_ids.len(),
            databases = tracing::field::Empty,
            rows = tracing::field::Empty,
        ),
        err
    )]
    async fn rows_referencing(
        &self,
        viewer: &Viewer,
        kind: EntityKind,
        entity_ids: &[String],
    ) -> Result<Vec<ReferencingRow>, DatabaseError> {
        if entity_ids.is_empty() {
            return Ok(Vec::new());
        }

        // Starts from the references, so an entity no row names costs one
        // index probe, and only the databases holding a match are checked.
        let rows = self
            .repository
            .rows_referencing(kind, entity_ids, MAX_REFERENCING_CANDIDATES)
            .await
            .map_err(repository_error)?;
        let holders: HashSet<DatabaseId> = rows.iter().map(|row| row.database_id).collect();
        tracing::Span::current().record("databases", holders.len());

        let mut readable = HashSet::with_capacity(holders.len());
        for database_id in holders {
            let grant = self
                .access
                .database_access(viewer, database_id)
                .await
                .map_err(repository_error)?;
            if grant.is_some() {
                readable.insert(database_id);
            }
        }

        // The cap counts only rows the viewer can read, in the repository's
        // order, for each referenced entity.
        let mut listed: HashMap<String, usize> = HashMap::new();
        let rows: Vec<ReferencingRow> = rows
            .into_iter()
            .filter(|row| readable.contains(&row.database_id))
            .filter(|row| {
                let count = listed.entry(row.referenced_id.clone()).or_default();
                *count += 1;
                *count <= MAX_REFERENCING_ROWS
            })
            .collect();
        tracing::Span::current().record("rows", rows.len());
        Ok(rows)
    }
}
