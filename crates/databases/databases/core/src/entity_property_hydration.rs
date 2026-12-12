//! Live batched hydration of entity-property columns onto database rows.

use std::collections::HashMap;
use std::fmt::Debug;
use std::future::Future;
use std::pin::Pin;

use databases_types::RowId;
use macro_user_id::user_id::MacroUserIdStr;
use properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition;
use properties_types::service::property_value::PropertyValue;

use crate::models::PropertyDefinitionId;

/// Hydrates live entity-property column values onto a batch of already-authorized
/// `DATABASE_ROW` property lists, enforcing per-viewer entity access and `#13983`
/// property definition visibility.
pub trait EntityPropertyRowHydrator: Send + Sync + 'static {
    /// Inject visible, access-checked entity-property values under each
    /// entity-property column's placeholder `property_definition_id`.
    fn hydrate_rows(
        &self,
        user_id: &MacroUserIdStr<'static>,
        rows: &mut HashMap<RowId, Vec<EntityPropertyWithDefinition>>,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;
}

/// Object-safe storage-row hydrator used by [`crate::service::DatabasesServiceImpl`]
/// for storage consumers (such as CRM pipelines) that read raw cell maps.
/// Enforces identical per-viewer entity access and `#13983` property definition
/// visibility as [`EntityPropertyRowHydrator`].
pub trait EntityPropertyCellHydrator: Debug + Send + Sync + 'static {
    /// Inject visible, access-checked entity-property values directly into each
    /// row's cell map under the column's placeholder `property_definition_id`.
    fn hydrate_storage_cells<'a>(
        &'a self,
        user_id: &'a MacroUserIdStr<'static>,
        rows: &'a mut HashMap<RowId, HashMap<PropertyDefinitionId, PropertyValue>>,
    ) -> Pin<Box<dyn Future<Output = Result<(), rootcause::Report>> + Send + 'a>>;
}
