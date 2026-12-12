//! GraphQL inbound adapter for the properties domain: property object types,
//! property filter inputs, and the DataLoader-backed entity property edge.
#![deny(missing_docs)]
#![deny(clippy::missing_docs_in_private_items)]

/// GraphQL writes to property definitions, options, and tag sets.
mod catalog;
/// Shared property definitions and selectable options.
mod definitions;
/// DataLoader implementations for entity property edges.
mod loaders;
/// GraphQL mutations for assigning entity properties.
mod mutations;
/// GraphQL property objects, values, and edge resolver.
mod objects;
/// The viewer's tag sets.
mod tags;
/// Authorized task dependency read model and loader.
mod task_dependencies;

pub use catalog::{
    AddPropertyOptionInput, CreatePropertyDefinitionInput, GraphqlCreatePropertyScope,
    GraphqlPromotedTag, GraphqlPropertyOptionSeedInput, GraphqlPropertyOptionValueInput,
    GraphqlTagMerge, GraphqlTagPromotion, GraphqlTagPromotionConflict, PropertyCatalogMutationRoot,
    PropertyCatalogWriter, UpdatePropertyOptionInput,
};
pub use definitions::{
    GraphqlNumberPropertyOptionValue, GraphqlPropertyDefinition, GraphqlPropertyDefinitionOwner,
    GraphqlPropertyDefinitionScope, GraphqlPropertyOption, GraphqlPropertyOptionValue,
    GraphqlPropertyOwnerScope, GraphqlStringPropertyOptionValue, load_property_definitions,
    load_property_options,
};
pub use graphql_common::{
    GraphqlPropertiesBinaryExpr, GraphqlPropertiesExpr, GraphqlPropertyEntityType,
};
pub use loaders::{
    DatabaseRowPropertyHydrator, EntityPropertiesDataLoader, EntityPropertiesLoader,
    EntityPropertyReader, NoOpEntityPropertyReader, PropertiesEntityPropertyReader,
    entity_properties_loader,
};
pub use mutations::{
    EntityPropertyOptionDelta, EntityPropertyWriter, GraphqlEntityReferenceInput,
    GraphqlPropertyTargetEntityType, GraphqlSetPropertyValue, NoOpEntityPropertyWriter,
    PropertiesEntityPropertyWriter, PropertiesMutationRoot, UpdateEntityPropertyOptionsInput,
};
pub use objects::{
    GraphqlBooleanPropertyValue, GraphqlDatePropertyValue, GraphqlEntityReferencePropertyValue,
    GraphqlLinkPropertyValue, GraphqlNumberPropertyValue, GraphqlProperty, GraphqlPropertyDataType,
    GraphqlPropertyEntityReference, GraphqlPropertyValue, GraphqlSelectOptionPropertyValue,
    GraphqlStringPropertyValue, load_entity_properties,
};
pub use tags::{GraphqlTagScope, GraphqlTagSet, load_tag_sets};
pub use task_dependencies::{
    GraphqlTaskDependencyState, PropertiesTaskDependencyReader, TaskDependencyDataLoader,
    TaskDependencyLoader, TaskDependencyReader, TaskStatePropertyLoader, load_blocker_tasks,
    load_dependent_tasks, load_task_dependencies, load_task_dependency_batch,
    prefetch_task_dependencies, task_dependency_loader, task_state_property_loader,
};
