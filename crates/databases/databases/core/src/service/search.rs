//! Cross-database row search: resolves the viewer's readable databases through
//! the owning access directory first, then queries only those live databases.

use super::*;
use crate::models::{DatabaseRowSearchHit, DatabaseRowSearchRequest, MAX_ROW_SEARCH_LIMIT};
use crate::ports::{DatabaseRowSearchRepo, DatabaseRowSearchService};

impl<Repository, Definitions, Cells, Events, Access, Broker> DatabaseRowSearchService
    for DatabasesServiceImpl<Repository, Definitions, Cells, Events, Access, Broker>
where
    Repository: DatabasesRepo + DatabaseRowSearchRepo,
    Definitions: ColumnDefinitionStore,
    Cells: CellStore,
    Events: TableEventPublisher,
    Access: AccessDirectory,
    Broker: MacroEventBroker,
{
    #[tracing::instrument(
        name = "databases.search_rows",
        skip_all,
        fields(
            query_len = request.query.trim().len(),
            limit = tracing::field::Empty,
            databases = tracing::field::Empty,
            hits = tracing::field::Empty,
        ),
        err
    )]
    async fn search_rows(
        &self,
        viewer: &Viewer,
        request: DatabaseRowSearchRequest,
    ) -> Result<Vec<DatabaseRowSearchHit>, DatabaseError> {
        let query = request.query.trim();
        let limit = request.limit.clamp(1, MAX_ROW_SEARCH_LIMIT);
        tracing::Span::current().record("limit", limit);

        let grants = self
            .access
            .accessible_databases(viewer)
            .await
            .map_err(repository_error)?;
        let database_ids: Vec<DatabaseId> = grants.into_iter().map(|(id, _)| id).collect();
        tracing::Span::current().record("databases", database_ids.len());

        if database_ids.is_empty() {
            tracing::Span::current().record("hits", 0usize);
            return Ok(Vec::new());
        }

        let hits = self
            .repository
            .search_rows(&database_ids, query, limit)
            .await
            .map_err(repository_error)?;
        tracing::Span::current().record("hits", hits.len());
        Ok(hits)
    }
}
