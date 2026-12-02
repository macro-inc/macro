//! Typed property definition and option reads through the properties domain.

use std::marker::PhantomData;

use async_graphql::{Context, Enum, ErrorExtensions, ID, Object, SimpleObject, Union};
use graphql_common::{GraphqlPropertyEntityType, parse_id};
use models_properties::{
    PropertyOwner,
    service::{
        property_definition::PropertyDefinition,
        property_definition_with_options::PropertyDefinitionWithOptions,
        property_option::{PropertyOption, PropertyOptionValue},
    },
    shared::task_status::{EffectiveTaskStatus, TaskStatusCategory, TaskStatusLifecycle},
};

use crate::{EntityPropertiesDataLoader, EntityPropertyReader, GraphqlPropertyDataType};

/// Which authenticated-caller property definitions to list.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphqlPropertyDefinitionScope {
    /// Definitions owned by the viewer.
    User,
    /// Definitions owned by the viewer's team.
    Team,
    /// System definitions shared by all viewers.
    System,
    /// The viewer's personal, team, and system definitions.
    All,
}

/// The kind of principal owning a property definition.
#[derive(Enum, Clone, Copy, PartialEq, Eq)]
pub enum GraphqlPropertyOwnerScope {
    /// A personal definition.
    User,
    /// A team definition.
    Team,
    /// A system definition.
    System,
    /// A column of one database.
    Database,
}

/// Ownership facts embedded in a property definition.
#[derive(SimpleObject)]
pub struct GraphqlPropertyDefinitionOwner {
    /// Kind of owning principal.
    scope: GraphqlPropertyOwnerScope,
    /// User or team identifier; absent for system definitions.
    principal_id: Option<String>,
}

impl From<&PropertyOwner> for GraphqlPropertyDefinitionOwner {
    fn from(owner: &PropertyOwner) -> Self {
        let (scope, principal_id) = match owner {
            PropertyOwner::User { user_id } => {
                (GraphqlPropertyOwnerScope::User, Some(user_id.clone()))
            }
            PropertyOwner::Team { team_id } => {
                (GraphqlPropertyOwnerScope::Team, Some(team_id.to_string()))
            }
            PropertyOwner::System => (GraphqlPropertyOwnerScope::System, None),
            PropertyOwner::Database { database_id } => (
                GraphqlPropertyOwnerScope::Database,
                Some(database_id.to_string()),
            ),
        };
        Self {
            scope,
            principal_id,
        }
    }
}

/// A globally identified property definition, independent of any assignment.
pub struct GraphqlPropertyDefinition<R> {
    /// Definition returned by the owning domain service.
    definition: PropertyDefinition,
    /// Options read with the definition, when the selection asked for them;
    /// otherwise the options edge loads them on demand.
    options: Option<Vec<PropertyOption>>,
    /// Reader used only if the options edge is selected.
    reader: PhantomData<R>,
}

impl<R> GraphqlPropertyDefinition<R> {
    /// Wrap a definition returned by the properties domain.
    pub(crate) fn new(definition: PropertyDefinition) -> Self {
        Self {
            definition,
            options: None,
            reader: PhantomData,
        }
    }
}

impl<R> From<PropertyDefinitionWithOptions> for GraphqlPropertyDefinition<R> {
    fn from(read: PropertyDefinitionWithOptions) -> Self {
        Self {
            definition: read.definition,
            options: Some(read.property_options),
            reader: PhantomData,
        }
    }
}

/// A globally identified property definition, independent of any assignment.
#[Object(name = "GraphqlPropertyDefinition")]
impl<R: EntityPropertyReader> GraphqlPropertyDefinition<R> {
    /// Global identity of the shared definition, not an entity assignment.
    async fn id(&self) -> ID {
        ID(self.definition.id.to_string())
    }

    /// Principal owning the definition.
    async fn owner(&self) -> GraphqlPropertyDefinitionOwner {
        (&self.definition.owner).into()
    }

    /// User-visible property name.
    async fn display_name(&self) -> &str {
        &self.definition.display_name
    }

    /// The type of value accepted by this property.
    async fn data_type(&self) -> GraphqlPropertyDataType {
        GraphqlPropertyDataType::new(self.definition.data_type)
    }

    /// Whether more than one selected value is supported.
    async fn is_multi_select(&self) -> bool {
        self.definition.is_multi_select
    }

    /// Entity-reference type constraint, if any.
    async fn specific_entity_type(&self) -> Option<GraphqlPropertyEntityType> {
        self.definition
            .specific_entity_type
            .map(GraphqlPropertyEntityType::new)
    }

    /// Whether the system manages this definition.
    async fn is_system(&self) -> bool {
        self.definition.is_system
    }

    /// Whether the property represents generated entity metadata.
    async fn is_metadata(&self) -> bool {
        self.definition.is_metadata
    }

    /// When this definition was created, as RFC 3339.
    async fn created_at(&self) -> String {
        self.definition.created_at.to_rfc3339()
    }

    /// When this definition last changed, as RFC 3339.
    async fn updated_at(&self) -> String {
        self.definition.updated_at.to_rfc3339()
    }

    /// Selectable options, loaded only when requested.
    async fn options(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Vec<GraphqlPropertyOption>> {
        if let Some(options) = &self.options {
            return Ok(options.iter().cloned().map(Into::into).collect());
        }
        load_property_options::<R>(ctx, ID(self.definition.id.to_string())).await
    }
}

/// A globally identified selectable option belonging to one property definition.
#[derive(SimpleObject)]
pub struct GraphqlPropertyOption {
    /// Stable global identity of this selectable option.
    id: ID,
    /// Definition to which the option belongs.
    property_definition_id: ID,
    /// Ordering within the definition's available options.
    display_order: i32,
    /// Typed option value.
    value: GraphqlPropertyOptionValue,
    /// Optional display color.
    color: Option<String>,
    /// Known task status metadata, absent when the option has no known category.
    status_metadata: Option<GraphqlTaskStatusMetadata>,
    /// Creation time as RFC 3339.
    created_at: String,
    /// Last update time as RFC 3339.
    updated_at: String,
}

impl From<PropertyOption> for GraphqlPropertyOption {
    fn from(option: PropertyOption) -> Self {
        let status_metadata = option.status_metadata.map(Into::into);
        Self {
            id: ID(option.id.to_string()),
            property_definition_id: ID(option.property_definition_id.to_string()),
            display_order: option.display_order,
            value: match option.value {
                PropertyOptionValue::String(value) => {
                    GraphqlPropertyOptionValue::String(GraphqlStringPropertyOptionValue { value })
                }
                PropertyOptionValue::Number(value) => {
                    GraphqlPropertyOptionValue::Number(GraphqlNumberPropertyOptionValue { value })
                }
            },
            color: option.color,
            status_metadata,
            created_at: option.created_at.to_rfc3339(),
            updated_at: option.updated_at.to_rfc3339(),
        }
    }
}

/// The stable semantic category of a task status.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphqlTaskStatusCategory {
    /// Work not yet scheduled.
    Backlog,
    /// Work not yet begun.
    Unstarted,
    /// Work in progress.
    Started,
    /// Work awaiting review.
    InReview,
    /// Successfully finished work.
    Completed,
    /// Canceled work.
    Canceled,
}

impl From<TaskStatusCategory> for GraphqlTaskStatusCategory {
    fn from(category: TaskStatusCategory) -> Self {
        match category {
            TaskStatusCategory::Backlog => Self::Backlog,
            TaskStatusCategory::Unstarted => Self::Unstarted,
            TaskStatusCategory::Started => Self::Started,
            TaskStatusCategory::InReview => Self::InReview,
            TaskStatusCategory::Completed => Self::Completed,
            TaskStatusCategory::Canceled => Self::Canceled,
        }
    }
}

/// Lifecycle of a task status.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphqlTaskStatusLifecycle {
    /// Available for new selections when visible.
    Active,
    /// Retained only for existing selections.
    Retired,
}

impl From<TaskStatusLifecycle> for GraphqlTaskStatusLifecycle {
    fn from(lifecycle: TaskStatusLifecycle) -> Self {
        match lifecycle {
            TaskStatusLifecycle::Active => Self::Active,
            TaskStatusLifecycle::Retired => Self::Retired,
        }
    }
}

/// Effective task status metadata for a known option.
#[derive(SimpleObject)]
pub struct GraphqlTaskStatusMetadata {
    /// Semantic category, not derived from the label.
    category: GraphqlTaskStatusCategory,
    /// Active or retired lifecycle.
    lifecycle: GraphqlTaskStatusLifecycle,
    /// Whether this status is visible for new selections.
    status_visible: bool,
    /// Whether the category is enabled for new selections.
    category_visible: bool,
    /// Whether new selections accept this status.
    is_selectable: bool,
    /// Whether this is a system status.
    is_builtin: bool,
}

impl From<EffectiveTaskStatus> for GraphqlTaskStatusMetadata {
    fn from(status: EffectiveTaskStatus) -> Self {
        Self {
            category: status.category.into(),
            lifecycle: status.lifecycle.into(),
            status_visible: status.status_visible,
            category_visible: status.category_visible,
            is_selectable: status.is_selectable,
            is_builtin: status.is_builtin,
        }
    }
}

/// Exactly one of the supported option value types.
#[derive(Union)]
pub enum GraphqlPropertyOptionValue {
    /// String select option.
    String(GraphqlStringPropertyOptionValue),
    /// Numeric select option.
    Number(GraphqlNumberPropertyOptionValue),
}

/// Text stored by a string select option.
#[derive(SimpleObject)]
pub struct GraphqlStringPropertyOptionValue {
    /// Stored text.
    value: String,
}

/// Number stored by a numeric select option.
#[derive(SimpleObject)]
pub struct GraphqlNumberPropertyOptionValue {
    /// Stored number.
    value: f64,
}

/// Resolve a viewer's definitions through the request-scoped authenticated reader.
pub async fn load_property_definitions<R: EntityPropertyReader>(
    ctx: &Context<'_>,
    scope: GraphqlPropertyDefinitionScope,
    for_entity_type: Option<GraphqlPropertyEntityType>,
) -> async_graphql::Result<Vec<GraphqlPropertyDefinition<R>>> {
    let loader = ctx.data::<EntityPropertiesDataLoader<R>>()?.loader();
    let for_entity_type = for_entity_type.map(GraphqlPropertyEntityType::into_model);
    // A selection that wants options gets them from the same read as the
    // definitions, instead of a second, per-definition options batch.
    if ctx.look_ahead().field("options").exists() {
        let definitions = loader
            .definitions_with_options(scope, for_entity_type)
            .await
            .map_err(catalog_read_error)?;
        return Ok(definitions.into_iter().map(Into::into).collect());
    }
    let definitions = loader
        .definitions(scope, for_entity_type)
        .await
        .map_err(catalog_read_error)?;
    Ok(definitions
        .into_iter()
        .map(GraphqlPropertyDefinition::new)
        .collect())
}

/// A failed catalog read, logged here and answered with a generic error coded
/// `INTERNAL`, so the reader's diagnostics never reach the client.
pub(crate) fn catalog_read_error(err: rootcause::Report) -> async_graphql::Error {
    tracing::error!(error = ?err, "property catalog read failed");
    async_graphql::Error::new("property catalog read failed")
        .extend_with(|_, extensions| extensions.set("code", "INTERNAL"))
}

/// Resolve options after the owning domain checks definition visibility.
pub async fn load_property_options<R: EntityPropertyReader>(
    ctx: &Context<'_>,
    property_definition_id: ID,
) -> async_graphql::Result<Vec<GraphqlPropertyOption>> {
    let definition_id = parse_id(property_definition_id, "propertyDefinitionId")?;
    let loader = ctx.data::<EntityPropertiesDataLoader<R>>()?;
    let options = loader
        .load_one(definition_id)
        .await
        .map_err(|err| async_graphql::Error::new(err.to_string()))?
        .ok_or_else(|| async_graphql::Error::new("property definition is not visible"))?;
    Ok(options.into_iter().map(Into::into).collect())
}

#[cfg(test)]
mod test;
