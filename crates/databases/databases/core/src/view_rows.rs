//! The ordered read model for a validated view of one authorized table.

use std::future::Future;

use database_sql_engine::{catalog::Table, resolve::SelectQuery};
use databases_types::{RowId, TableVersion};
use macro_user_id::user_id::MacroUserIdStr;
use serde::Serialize;

use crate::models::{EntityPropertySourceKind, PropertyDefinitionId};

/// Resolved metadata `ViewRowsRepository` needs to join an entity-property
/// column in PostgreSQL with full viewer access gating.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ViewEntityProperty {
    /// Placeholder definition id (matches `catalog::Column.id`).
    pub column_definition_id: PropertyDefinitionId,
    /// Source entity column's stored definition id on `DATABASE_ROW`.
    pub source_definition_id: PropertyDefinitionId,
    /// Supported entity kind the source column holds.
    #[serde(skip)]
    pub source_entity_type: EntityPropertySourceKind,
    /// Target property definition id on the referenced entity; `None` when
    /// restricted or deleted for this viewer (emit `NULL` with zero joins).
    pub target_property_id: Option<PropertyDefinitionId>,
}

/// Viewer access context threaded into view-row queries that reference
/// entity-property columns.
#[derive(Debug, Clone, Default)]
pub struct ViewRowsContext {
    /// Authenticated user id for access-gated joins; `None` yields no entity access.
    pub viewer_user_id: Option<MacroUserIdStr<'static>>,
    /// Every entity-property column on the queried table.
    pub entity_properties: Vec<ViewEntityProperty>,
}

/// A view read failed before a page could be returned.
#[derive(Debug, thiserror::Error)]
pub enum ViewRowsError {
    /// The caller must restart pagination against the current table.
    #[error("the table changed; refresh the view before continuing")]
    Stale,
    /// The compiled view is not a supported single-table read.
    #[error("invalid database view query")]
    InvalidQuery,
    /// Persistence failed.
    #[error("could not read database rows")]
    Infrastructure(rootcause::Report),
}

/// Read row identities after applying all of a view's filters and ordering.
/// The adapter checks the table version and reads the rows in one snapshot.
pub trait ViewRowsRepository: Send + Sync + 'static {
    /// At most `limit` matching row identities, strictly after `after`.
    fn page(
        &self,
        table: &Table,
        query: &SelectQuery,
        version: TableVersion,
        after: Option<RowId>,
        limit: u16,
        context: &ViewRowsContext,
    ) -> impl Future<Output = Result<Vec<RowId>, ViewRowsError>> + Send;
}
