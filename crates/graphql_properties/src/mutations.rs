use async_graphql::{Context, ID, Object};
use entity_access::domain::models::{EditAccessLevel, ViewAccessLevel};
use entity_access::domain::ports::EntityAccessService;
use graphql_common::{GraphqlCacheDeletion, GraphqlPropertyEntityType, parse_id};
use macro_user_id::user_id::MacroUserIdStr;
use models_properties::api::requests::SetPropertyValue;
use models_properties::service::entity_property_with_definition::EntityPropertyWithDefinition;
use models_properties::shared::{DateRange, EntityReference};
use properties::domain::model::EntityPropertyOptionUpdate;
use properties::{ManagedTeamDefinitions, PropertiesService};
use std::{marker::PhantomData, sync::Arc};
use system_properties::SystemPropertyKey;
use uuid::Uuid;

use crate::catalog::PropertyCatalogWriter;
use crate::objects::GraphqlProperty;

#[cfg(test)]
mod delete_test;

/// Mutation root for entity property writes.
#[derive(Default)]
pub struct PropertiesMutationRoot<T>(PhantomData<T>);

impl<T> PropertiesMutationRoot<T> {
    /// Create a mutation root for the configured property writer.
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

/// One multi-select property's option delta within a selection update.
#[derive(Debug, Clone)]
pub struct EntityPropertyOptionDelta {
    /// The multi-select property definition being changed.
    pub property_definition_id: Uuid,
    /// Options to add to the currently stored value.
    pub add_option_ids: Vec<Uuid>,
    /// Options to strip from the currently stored value.
    pub remove_option_ids: Vec<Uuid>,
}

/// GraphQL boundary for setting an entity property.
pub trait EntityPropertyWriter: PropertyCatalogWriter + Send + Sync + 'static {
    /// Apply option deltas when a composed response will load the parent entity.
    fn apply_entity_property_options(
        &self,
        entity: model_entity::Entity<'static>,
        updates: Vec<EntityPropertyOptionDelta>,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;

    /// Delete one property assignment after checking edit access to its entity.
    fn delete_entity_property(
        &self,
        entity_type: model_entity::EntityType,
        entity_id: String,
        entity_property_id: Uuid,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;

    /// Set or attach one property on an entity.
    fn set_entity_property(
        &self,
        entity_type: model_entity::EntityType,
        entity_id: String,
        property_definition_id: Uuid,
        value: Option<SetPropertyValue>,
    ) -> impl Future<Output = Result<EntityPropertyWithDefinition, rootcause::Report>> + Send;

    /// Set a task property and return the transaction's actual reciprocal endpoints.
    fn set_task_property(
        &self,
        task_id: Uuid,
        property_definition_id: Uuid,
        value: Option<SetPropertyValue>,
    ) -> impl Future<
        Output = Result<properties::domain::model::EntityPropertyMutation, rootcause::Report>,
    > + Send;

    /// Apply a task dependency delta using the primary capability for its direction.
    fn apply_task_dependency_delta(
        &self,
        task_id: Uuid,
        property_definition_id: Uuid,
        delta: properties::domain::model::TaskDependencyDelta,
    ) -> impl Future<
        Output = Result<properties::domain::model::EntityPropertyMutation, rootcause::Report>,
    > + Send;

    /// Apply option add/remove deltas across one entity's multi-select
    /// properties, returning each touched property as committed.
    ///
    /// Deltas compose with concurrent edits instead of clobbering them, and the
    /// whole selection is one transaction.
    fn update_entity_property_options(
        &self,
        entity_type: model_entity::EntityType,
        entity_id: String,
        updates: Vec<EntityPropertyOptionDelta>,
    ) -> impl Future<Output = Result<Vec<EntityPropertyWithDefinition>, rootcause::Report>> + Send;
}

/// Property writer used by schema-only GraphQL construction.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoOpEntityPropertyWriter;

impl PropertyCatalogWriter for NoOpEntityPropertyWriter {}

impl EntityPropertyWriter for NoOpEntityPropertyWriter {
    async fn apply_entity_property_options(
        &self,
        _entity: model_entity::Entity<'static>,
        _updates: Vec<EntityPropertyOptionDelta>,
    ) -> Result<(), rootcause::Report> {
        Err(rootcause::report!("property writer is not configured"))
    }

    async fn delete_entity_property(
        &self,
        _entity_type: model_entity::EntityType,
        _entity_id: String,
        _entity_property_id: Uuid,
    ) -> Result<(), rootcause::Report> {
        Err(rootcause::report!("property writer is not configured"))
    }

    async fn set_entity_property(
        &self,
        _entity_type: model_entity::EntityType,
        _entity_id: String,
        _property_definition_id: Uuid,
        _value: Option<SetPropertyValue>,
    ) -> Result<EntityPropertyWithDefinition, rootcause::Report> {
        Err(rootcause::report!("property writer is not configured"))
    }

    async fn set_task_property(
        &self,
        _task_id: Uuid,
        _property_definition_id: Uuid,
        _value: Option<SetPropertyValue>,
    ) -> Result<properties::domain::model::EntityPropertyMutation, rootcause::Report> {
        Err(rootcause::report!("property writer is not configured"))
    }
    async fn apply_task_dependency_delta(
        &self,
        _task_id: Uuid,
        _property_definition_id: Uuid,
        _delta: properties::domain::model::TaskDependencyDelta,
    ) -> Result<properties::domain::model::EntityPropertyMutation, rootcause::Report> {
        Err(rootcause::report!("property writer is not configured"))
    }
    async fn update_entity_property_options(
        &self,
        _entity_type: model_entity::EntityType,
        _entity_id: String,
        _updates: Vec<EntityPropertyOptionDelta>,
    ) -> Result<Vec<EntityPropertyWithDefinition>, rootcause::Report> {
        Err(rootcause::report!("property writer is not configured"))
    }
}

/// Entity property writer backed by the properties and entity access services.
pub struct PropertiesEntityPropertyWriter<P, A> {
    /// Domain service used to write properties.
    pub(crate) properties_service: Arc<P>,
    /// Access service used to authorize writes.
    pub(crate) entity_access_service: Arc<A>,
    /// Authenticated user performing the write.
    pub(crate) user_id: MacroUserIdStr<'static>,
    /// Team definitions other features manage, which catalog writes refuse.
    pub(crate) managed_team_definitions: ManagedTeamDefinitions,
}

impl<P, A> PropertiesEntityPropertyWriter<P, A> {
    /// Create a writer for the authenticated caller.
    pub fn new(
        properties_service: Arc<P>,
        entity_access_service: Arc<A>,
        user_id: MacroUserIdStr<'static>,
    ) -> Self {
        Self {
            properties_service,
            entity_access_service,
            user_id,
            managed_team_definitions: ManagedTeamDefinitions::default(),
        }
    }

    /// Refuse catalog writes to these team definitions, as REST does.
    pub fn with_managed_team_definitions(mut self, managed: ManagedTeamDefinitions) -> Self {
        self.managed_team_definitions = managed;
        self
    }
}

impl<P: PropertiesService, A: EntityAccessService> PropertiesEntityPropertyWriter<P, A> {
    /// Commit the option deltas using the caller's entity edit receipt.
    async fn apply_option_deltas(
        &self,
        entity_type: model_entity::EntityType,
        entity_id: &str,
        updates: Vec<EntityPropertyOptionDelta>,
    ) -> Result<
        entity_access::domain::models::EntityAccessReceipt<EditAccessLevel>,
        rootcause::Report,
    > {
        let receipt = self
            .entity_access_service
            .generate_entity_access_receipt::<EditAccessLevel>(
                &self.user_id,
                None,
                entity_id,
                entity_type,
            )
            .await
            .map_err(|err| rootcause::report!(err))?;

        self.properties_service
            .bulk_update_entity_property_options(
                &receipt,
                updates
                    .into_iter()
                    .map(|update| EntityPropertyOptionUpdate {
                        property_definition_id: update.property_definition_id,
                        add_option_ids: update.add_option_ids,
                        remove_option_ids: update.remove_option_ids,
                    })
                    .collect(),
            )
            .await
            .map_err(|err| rootcause::report!(err))?;

        Ok(receipt)
    }
}

impl<P, A> EntityPropertyWriter for PropertiesEntityPropertyWriter<P, A>
where
    P: PropertiesService,
    A: EntityAccessService,
{
    async fn apply_entity_property_options(
        &self,
        entity: model_entity::Entity<'static>,
        updates: Vec<EntityPropertyOptionDelta>,
    ) -> Result<(), rootcause::Report> {
        self.apply_option_deltas(entity.entity_type, &entity.entity_id, updates)
            .await?;
        Ok(())
    }

    async fn delete_entity_property(
        &self,
        entity_type: model_entity::EntityType,
        entity_id: String,
        entity_property_id: Uuid,
    ) -> Result<(), rootcause::Report> {
        let access = self
            .entity_access_service
            .generate_entity_access_receipt::<EditAccessLevel>(
                &self.user_id,
                None,
                &entity_id,
                entity_type,
            )
            .await
            .map_err(|err| rootcause::report!(err))?;
        Ok(self
            .properties_service
            .delete_entity_property(&access, entity_property_id)
            .await
            .map_err(|err| rootcause::report!(err))?)
    }

    async fn set_entity_property(
        &self,
        entity_type: model_entity::EntityType,
        entity_id: String,
        property_definition_id: Uuid,
        value: Option<SetPropertyValue>,
    ) -> Result<EntityPropertyWithDefinition, rootcause::Report> {
        if property_definition_id == SystemPropertyKey::BLOCKING_UUID {
            let access = self
                .entity_access_service
                .generate_entity_access_receipt::<ViewAccessLevel>(
                    &self.user_id,
                    None,
                    &entity_id,
                    entity_type,
                )
                .await
                .map_err(|error| rootcause::report!(error))?;
            return Ok(self
                .properties_service
                .set_task_blocking_with_effects(&access, value, None)
                .await
                .map_err(|error| rootcause::report!(error))?
                .property);
        }
        let entity_access_receipt = self
            .entity_access_service
            .generate_entity_access_receipt::<EditAccessLevel>(
                &self.user_id,
                None,
                &entity_id,
                entity_type,
            )
            .await
            .map_err(|err| rootcause::report!(err))?;
        Ok(self
            .properties_service
            .set_entity_property(&entity_access_receipt, property_definition_id, value)
            .await
            .map_err(|err| rootcause::report!(err))?)
    }

    async fn set_task_property(
        &self,
        task_id: Uuid,
        property_definition_id: Uuid,
        value: Option<SetPropertyValue>,
    ) -> Result<properties::domain::model::EntityPropertyMutation, rootcause::Report> {
        if property_definition_id == SystemPropertyKey::BLOCKING_UUID {
            let access = self
                .entity_access_service
                .generate_entity_access_receipt::<ViewAccessLevel>(
                    &self.user_id,
                    None,
                    &task_id.to_string(),
                    model_entity::EntityType::Document,
                )
                .await
                .map_err(|error| rootcause::report!(error))?;
            return Ok(self
                .properties_service
                .set_task_blocking_with_effects(&access, value, None)
                .await
                .map_err(|error| rootcause::report!(error))?);
        }
        let access = self
            .entity_access_service
            .generate_entity_access_receipt::<EditAccessLevel>(
                &self.user_id,
                None,
                &task_id.to_string(),
                model_entity::EntityType::Document,
            )
            .await
            .map_err(|error| rootcause::report!(error))?;
        Ok(self
            .properties_service
            .set_entity_property_with_effects(&access, property_definition_id, value, None)
            .await
            .map_err(|error| rootcause::report!(error))?)
    }
    async fn apply_task_dependency_delta(
        &self,
        task_id: Uuid,
        property_definition_id: Uuid,
        delta: properties::domain::model::TaskDependencyDelta,
    ) -> Result<properties::domain::model::EntityPropertyMutation, rootcause::Report> {
        if property_definition_id == SystemPropertyKey::BLOCKING_UUID {
            let view = self
                .entity_access_service
                .generate_entity_access_receipt::<ViewAccessLevel>(
                    &self.user_id,
                    None,
                    &task_id.to_string(),
                    model_entity::EntityType::Document,
                )
                .await
                .map_err(|error| rootcause::report!(error))?;
            Ok(self
                .properties_service
                .apply_task_dependency_delta(&view, None, property_definition_id, delta, None)
                .await
                .map_err(|error| rootcause::report!(error))?)
        } else {
            let edit = self
                .entity_access_service
                .generate_entity_access_receipt::<EditAccessLevel>(
                    &self.user_id,
                    None,
                    &task_id.to_string(),
                    model_entity::EntityType::Document,
                )
                .await
                .map_err(|error| rootcause::report!(error))?;
            let view = edit
                .clone()
                .try_into_requirement::<ViewAccessLevel>()
                .map_err(|error| rootcause::report!(error))?;
            Ok(self
                .properties_service
                .apply_task_dependency_delta(
                    &view,
                    Some(&edit),
                    property_definition_id,
                    delta,
                    None,
                )
                .await
                .map_err(|error| rootcause::report!(error))?)
        }
    }

    async fn update_entity_property_options(
        &self,
        entity_type: model_entity::EntityType,
        entity_id: String,
        updates: Vec<EntityPropertyOptionDelta>,
    ) -> Result<Vec<EntityPropertyWithDefinition>, rootcause::Report> {
        let touched_definition_ids: Vec<Uuid> = updates
            .iter()
            .map(|update| update.property_definition_id)
            .collect();

        let entity_access_receipt = self
            .apply_option_deltas(entity_type, &entity_id, updates)
            .await?;

        // The domain returns reconciled option ids only. Re-read the committed
        // rows so the response carries whole property records: the client's
        // normalized cache keys on the assignment id and needs the definition
        // to render a property it has never seen on this entity before.
        let view_receipt = entity_access_receipt
            .try_into_requirement::<ViewAccessLevel>()
            .map_err(|err| rootcause::report!(err))?;
        let properties = self
            .properties_service
            .get_entity_properties_with_definitions(&view_receipt)
            .await
            .map_err(|err| rootcause::report!(err))?;

        Ok(properties
            .into_iter()
            .filter(|property| {
                touched_definition_ids.contains(&property.property.property_definition_id)
            })
            .collect())
    }
}

/// Canonical entity type accepted for property targets.
#[derive(async_graphql::Enum, Copy, Clone, Eq, PartialEq)]
pub enum GraphqlPropertyTargetEntityType {
    /// Call record target.
    CallRecord,
    /// Channel target.
    Channel,
    /// Chat target.
    Chat,
    /// CRM company target.
    Company,
    /// CRM contact target.
    Contact,
    /// Row of a Macro database table.
    DatabaseRow,
    /// Document target, including tasks and snippets.
    Document,
    /// Initiative target, displayed as a Project in the application.
    Initiative,
    /// Folder project target.
    Project,
    /// Email thread target.
    Thread,
    /// User target.
    User,
}

impl GraphqlPropertyTargetEntityType {
    /// Convert this GraphQL target type into the canonical entity model.
    pub fn into_model(self) -> model_entity::EntityType {
        match self {
            Self::CallRecord => model_entity::EntityType::Call,
            Self::Channel => model_entity::EntityType::Channel,
            Self::Chat => model_entity::EntityType::Chat,
            Self::Company => model_entity::EntityType::CrmCompany,
            Self::Contact => model_entity::EntityType::CrmContact,
            Self::DatabaseRow => model_entity::EntityType::DatabaseRow,
            Self::Document => model_entity::EntityType::Document,
            Self::Initiative => model_entity::EntityType::Initiative,
            Self::Project => model_entity::EntityType::Project,
            Self::Thread => model_entity::EntityType::EmailThread,
            Self::User => model_entity::EntityType::User,
        }
    }
}

/// Input for assigning or updating an entity property.
#[derive(async_graphql::InputObject)]
struct SetEntityPropertyInput {
    /// Type of entity receiving the property.
    entity_type: GraphqlPropertyTargetEntityType,
    /// Identifier of the entity receiving the property.
    entity_id: String,
    /// Identifier of the property definition to assign.
    property_definition_id: ID,
    /// Omit or pass null to attach the property without a value.
    value: Option<GraphqlSetPropertyValue>,
    /// Task IDs to add without replacing unrelated relationships.
    add_ids: Option<Vec<ID>>,
    /// Task IDs to remove without replacing unrelated relationships.
    remove_ids: Option<Vec<ID>>,
    /// IANA time zone the writer picked a date in, such as
    /// `America/Los_Angeles`. A whole-day Start or Due Date then compares with
    /// the other by calendar day there, so a start at any time on a whole
    /// day's due date is kept. Without it, the two compare by instant.
    time_zone: Option<String>,
}

/// Input for applying option deltas across one entity's properties.
#[derive(async_graphql::InputObject)]
pub struct UpdateEntityPropertyOptionsInput {
    /// Type of entity whose properties are changing.
    entity_type: GraphqlPropertyTargetEntityType,
    /// Identifier of the entity whose properties are changing.
    entity_id: String,
    /// Per-property option deltas applied in one transaction.
    properties: Vec<EntityPropertyOptionDeltaInput>,
}

impl UpdateEntityPropertyOptionsInput {
    /// Convert the target and deltas to domain types.
    pub fn into_model(
        self,
    ) -> async_graphql::Result<(
        model_entity::Entity<'static>,
        Vec<EntityPropertyOptionDelta>,
    )> {
        let entity = self
            .entity_type
            .into_model()
            .with_entity_string(self.entity_id);
        let updates = self
            .properties
            .into_iter()
            .map(EntityPropertyOptionDeltaInput::try_into_model)
            .collect::<async_graphql::Result<Vec<_>>>()?;
        Ok((entity, updates))
    }
}

/// One property's option delta within an options update.
#[derive(async_graphql::InputObject)]
struct EntityPropertyOptionDeltaInput {
    /// Identifier of the multi-select property definition being changed.
    property_definition_id: ID,
    /// Options to add to the currently stored value.
    add_option_ids: Vec<ID>,
    /// Options to strip from the currently stored value.
    remove_option_ids: Vec<ID>,
}

impl EntityPropertyOptionDeltaInput {
    /// Convert the GraphQL delta into its writer-port model.
    fn try_into_model(self) -> async_graphql::Result<EntityPropertyOptionDelta> {
        Ok(EntityPropertyOptionDelta {
            property_definition_id: parse_id(self.property_definition_id, "propertyDefinitionId")?,
            add_option_ids: self
                .add_option_ids
                .into_iter()
                .map(|id| parse_id(id, "addOptionIds"))
                .collect::<async_graphql::Result<_>>()?,
            remove_option_ids: self
                .remove_option_ids
                .into_iter()
                .map(|id| parse_id(id, "removeOptionIds"))
                .collect::<async_graphql::Result<_>>()?,
        })
    }
}

/// Input identifying an entity referenced by a property value.
#[derive(async_graphql::InputObject)]
pub struct GraphqlEntityReferenceInput {
    /// Type of the referenced entity.
    entity_type: GraphqlPropertyEntityType,
    /// Identifier of the referenced entity.
    entity_id: String,
    /// Specific message when the reference targets a thread message.
    specific_message_id: Option<ID>,
}

impl GraphqlEntityReferenceInput {
    /// Convert the GraphQL reference into its properties-domain model.
    fn try_into_model(self) -> async_graphql::Result<EntityReference> {
        Ok(EntityReference {
            entity_type: self.entity_type.into_model(),
            entity_id: self.entity_id,
            specific_message_id: self
                .specific_message_id
                .map(|id| parse_id(id, "specificMessageId"))
                .transpose()?,
        })
    }
}

/// A date range accepted when setting an entity property.
#[derive(async_graphql::InputObject)]
pub struct GraphqlDateRangeInput {
    /// Where the range starts, as an RFC 3339 date-time.
    start: String,
    /// Where the range ends, as an RFC 3339 date-time no earlier than the start.
    end: String,
}

impl GraphqlDateRangeInput {
    /// Convert the GraphQL range into its properties-domain model.
    fn try_into_model(self) -> async_graphql::Result<DateRange> {
        DateRange::new(parse_date(&self.start)?, parse_date(&self.end)?)
            .map_err(|err| async_graphql::Error::new(err.to_string()))
    }
}

/// An RFC 3339 date-time.
fn parse_date(value: &str) -> async_graphql::Result<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|date| date.with_timezone(&chrono::Utc))
        .map_err(|err| {
            async_graphql::Error::new(format!("invalid RFC3339 property date `{value}`: {err}"))
        })
}

/// A typed value accepted when setting an entity property.
#[derive(async_graphql::OneofObject)]
pub enum GraphqlSetPropertyValue {
    /// A Boolean value.
    Boolean(bool),
    /// An RFC 3339 date-time value standing for a whole day, shown as the day
    /// it falls on in the viewer's time zone.
    Date(String),
    /// An RFC 3339 date-time whose time of day was set.
    DateWithTime(String),
    /// A span from a start date-time to an end one.
    DateRange(GraphqlDateRangeInput),
    /// A numeric value.
    Number(f64),
    /// A string value.
    String(String),
    /// A single selected option identifier.
    SelectOption(ID),
    /// Multiple selected option identifiers.
    MultiSelectOption(Vec<ID>),
    /// A single entity reference.
    EntityReference(GraphqlEntityReferenceInput),
    /// Multiple entity references.
    MultiEntityReference(Vec<GraphqlEntityReferenceInput>),
    /// A single URL value.
    Link(String),
    /// Multiple URL values.
    MultiLink(Vec<String>),
}

impl GraphqlSetPropertyValue {
    /// Convert the GraphQL value into its properties-domain request model.
    pub fn try_into_model(self) -> async_graphql::Result<SetPropertyValue> {
        Ok(match self {
            Self::Boolean(value) => SetPropertyValue::Boolean { value },
            Self::Date(value) => SetPropertyValue::Date {
                value: parse_date(&value)?,
                has_time: false,
                time_zone: None,
            },
            Self::DateWithTime(value) => SetPropertyValue::Date {
                value: parse_date(&value)?,
                has_time: true,
                time_zone: None,
            },
            Self::DateRange(range) => SetPropertyValue::DateRange {
                value: range.try_into_model()?,
            },
            Self::Number(value) => SetPropertyValue::Number { value },
            Self::String(value) => SetPropertyValue::String { value },
            Self::SelectOption(option_id) => SetPropertyValue::SelectOption {
                option_id: parse_id(option_id, "selectOption")?,
            },
            Self::MultiSelectOption(option_ids) => SetPropertyValue::MultiSelectOption {
                option_ids: option_ids
                    .into_iter()
                    .map(|id| parse_id(id, "multiSelectOption"))
                    .collect::<async_graphql::Result<_>>()?,
            },
            Self::EntityReference(reference) => SetPropertyValue::EntityReference {
                reference: reference.try_into_model()?,
            },
            Self::MultiEntityReference(references) => SetPropertyValue::MultiEntityReference {
                references: references
                    .into_iter()
                    .map(GraphqlEntityReferenceInput::try_into_model)
                    .collect::<async_graphql::Result<_>>()?,
            },
            Self::Link(url) => SetPropertyValue::Link { url },
            Self::MultiLink(urls) => SetPropertyValue::MultiLink { urls },
        })
    }
}

/// Committed task properties and dependency facts for every affected endpoint.
#[derive(async_graphql::SimpleObject)]
struct TaskPropertyEffects {
    /// The assignment directly edited by the caller.
    property: GraphqlProperty,
    /// Authoritative normalized task facts, including reciprocal assignments.
    tasks: Vec<crate::task_dependencies::GraphqlTaskDependencyState>,
    /// False means the write committed but dependency facts need a scoped reload.
    effects_complete: bool,
}
/// Mutations for assigning and updating entity properties.
#[Object]
impl<T> PropertiesMutationRoot<T>
where
    T: EntityPropertyWriter,
{
    /// Remove a property assignment and identify its normalized cache record.
    #[tracing::instrument(skip_all, err(Debug))]
    async fn delete_entity_property(
        &self,
        ctx: &Context<'_>,
        entity_type: GraphqlPropertyTargetEntityType,
        entity_id: String,
        entity_property_id: ID,
    ) -> async_graphql::Result<GraphqlCacheDeletion> {
        let writer = ctx.data::<T>()?;
        let assignment_id = parse_id(entity_property_id.clone(), "entityPropertyId")?;
        writer
            .delete_entity_property(entity_type.into_model(), entity_id, assignment_id)
            .await
            .map_err(|err| async_graphql::Error::new(err.to_string()))?;
        Ok(GraphqlCacheDeletion::new(
            "GraphqlProperty",
            entity_property_id,
        ))
    }

    /// Set or attach one property on an entity.
    #[tracing::instrument(skip_all, err(Debug))]
    async fn set_entity_property(
        &self,
        ctx: &Context<'_>,
        input: SetEntityPropertyInput,
    ) -> async_graphql::Result<GraphqlProperty> {
        let writer = ctx.data::<T>()?;
        let task_id = Uuid::parse_str(&input.entity_id).ok();
        let property_definition_id =
            parse_id(input.property_definition_id, "propertyDefinitionId")?;
        let time_zone = input
            .time_zone
            .map(|name| {
                name.parse::<chrono_tz::Tz>()
                    .map_err(|_| async_graphql::Error::new("timeZone is not an IANA time zone"))
            })
            .transpose()?;
        let value = input
            .value
            .map(GraphqlSetPropertyValue::try_into_model)
            .transpose()?
            .map(|value| match value {
                SetPropertyValue::Date {
                    value, has_time, ..
                } => SetPropertyValue::Date {
                    value,
                    has_time,
                    time_zone,
                },
                other => other,
            });

        let property = if input.add_ids.is_some() || input.remove_ids.is_some() {
            if input.entity_type != GraphqlPropertyTargetEntityType::Document
                || !matches!(
                    property_definition_id,
                    SystemPropertyKey::DEPENDS_ON_UUID | SystemPropertyKey::BLOCKING_UUID
                )
                || value.is_some()
            {
                return Err(async_graphql::Error::new(
                    "Dependency deltas require a task dependency property and no value",
                ));
            }
            let task_id = task_id.ok_or_else(|| async_graphql::Error::new("Invalid task ID"))?;
            writer
                .apply_task_dependency_delta(
                    task_id,
                    property_definition_id,
                    properties::domain::model::TaskDependencyDelta {
                        add_ids: input
                            .add_ids
                            .unwrap_or_default()
                            .into_iter()
                            .map(|id| parse_id(id, "addIds"))
                            .collect::<async_graphql::Result<Vec<_>>>()?,
                        remove_ids: input
                            .remove_ids
                            .unwrap_or_default()
                            .into_iter()
                            .map(|id| parse_id(id, "removeIds"))
                            .collect::<async_graphql::Result<Vec<_>>>()?,
                    },
                )
                .await
                .map(|outcome| outcome.property)
        } else {
            writer
                .set_entity_property(
                    input.entity_type.into_model(),
                    input.entity_id,
                    property_definition_id,
                    value,
                )
                .await
        }
        .map_err(|error| crate::task_dependencies::task_property_error(error, task_id))?;

        Ok(GraphqlProperty::new(property))
    }

    /// Set a task property and return all dependency effects in one cache transaction.
    #[tracing::instrument(name = "tasks.property.set", skip_all, fields(task_id = tracing::field::Empty), err(Debug))]
    async fn set_task_property(
        &self,
        ctx: &Context<'_>,
        input: SetEntityPropertyInput,
    ) -> async_graphql::Result<TaskPropertyEffects> {
        use crate::task_dependencies::TaskDependencyLoader;
        use async_graphql::dataloader::DataLoader;
        if input.entity_type != GraphqlPropertyTargetEntityType::Document {
            return Err(async_graphql::Error::new("Expected a task document"));
        }
        let task_id = Uuid::parse_str(&input.entity_id)
            .map_err(|_| async_graphql::Error::new("Invalid task ID"))?;
        tracing::Span::current().record("task_id", tracing::field::display(task_id));
        let definition_id = parse_id(input.property_definition_id, "propertyDefinitionId")?;
        if !matches!(
            definition_id,
            system_properties::SystemPropertyKey::STATUS_UUID
                | system_properties::SystemPropertyKey::DEPENDS_ON_UUID
                | system_properties::SystemPropertyKey::BLOCKING_UUID
        ) {
            return Err(async_graphql::Error::new(
                "Expected a task dependency or Status property",
            ));
        }
        let loader = ctx.data::<DataLoader<TaskDependencyLoader>>()?;
        let before = loader
            .load_one(task_id)
            .await
            .map_err(|error| async_graphql::Error::new(error.to_string()))?;
        let value = input
            .value
            .map(GraphqlSetPropertyValue::try_into_model)
            .transpose()?;
        let delta = if input.add_ids.is_some() || input.remove_ids.is_some() {
            if value.is_some() || definition_id == SystemPropertyKey::STATUS_UUID {
                return Err(async_graphql::Error::new(
                    "Dependency deltas require a dependency property and no value",
                ));
            }
            Some(properties::domain::model::TaskDependencyDelta {
                add_ids: input
                    .add_ids
                    .unwrap_or_default()
                    .into_iter()
                    .map(|id| parse_id(id, "addIds"))
                    .collect::<async_graphql::Result<Vec<_>>>()?,
                remove_ids: input
                    .remove_ids
                    .unwrap_or_default()
                    .into_iter()
                    .map(|id| parse_id(id, "removeIds"))
                    .collect::<async_graphql::Result<Vec<_>>>()?,
            })
        } else {
            None
        };
        let mut ids = vec![task_id];
        if let Some(before) = before {
            ids.extend(before.facts.blocker_ids);
            ids.extend(before.facts.dependent_ids);
        }
        if let Some(SetPropertyValue::MultiEntityReference { references }) = &value {
            ids.extend(
                references
                    .iter()
                    .filter_map(|reference| Uuid::parse_str(&reference.entity_id).ok()),
            );
        }
        let writer = ctx.data::<T>()?;
        if let Some(delta) = &delta {
            ids.extend(delta.add_ids.iter().chain(&delta.remove_ids).copied());
        }
        let mutation = if let Some(delta) = delta {
            writer
                .apply_task_dependency_delta(task_id, definition_id, delta)
                .await
        } else {
            writer
                .set_task_property(task_id, definition_id, value)
                .await
        }
        .map_err(|error| crate::task_dependencies::task_property_error(error, Some(task_id)))?;
        ids.extend(mutation.affected_task_ids);
        let property = mutation.property;
        let effects =
            crate::task_dependencies::load_task_property_effects(loader, task_id, ids).await;
        let (tasks, effects_complete) = match effects {
            Ok(tasks) => (tasks, true),
            Err(error) => {
                tracing::warn!(task_id = %task_id, error = ?error, "task property committed; dependency hydration failed");
                (Vec::new(), false)
            }
        };
        Ok(TaskPropertyEffects {
            property: GraphqlProperty::new(property),
            tasks,
            effects_complete,
        })
    }

    /// Add and remove options across one entity's multi-select properties.
    #[tracing::instrument(
        skip_all,
        err(Debug),
        fields(property_count = input.properties.len())
    )]
    async fn update_entity_property_options(
        &self,
        ctx: &Context<'_>,
        input: UpdateEntityPropertyOptionsInput,
    ) -> async_graphql::Result<Vec<GraphqlProperty>> {
        let writer = ctx.data::<T>()?;
        let (entity, updates) = input.into_model()?;
        let task_id = Uuid::parse_str(entity.entity_id.as_ref()).ok();

        let properties = writer
            .update_entity_property_options(
                entity.entity_type,
                entity.entity_id.into_owned(),
                updates,
            )
            .await
            .map_err(|error| crate::task_dependencies::task_property_error(error, task_id))?;

        Ok(properties.into_iter().map(GraphqlProperty::new).collect())
    }
}

#[cfg(test)]
mod test;

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use async_graphql::{EmptySubscription, Object, Schema};

    use super::*;

    #[derive(Default)]
    struct QueryRoot;

    #[Object]
    impl QueryRoot {
        async fn health(&self) -> bool {
            true
        }
    }

    type CapturedWrite = (
        model_entity::EntityType,
        String,
        Uuid,
        Option<SetPropertyValue>,
    );

    type CapturedOptionsWrite = (
        model_entity::EntityType,
        String,
        Vec<(Uuid, Vec<Uuid>, Vec<Uuid>)>,
    );

    #[derive(Clone)]
    struct CapturingWriter {
        write: Arc<Mutex<Option<CapturedWrite>>>,
        options_write: Arc<Mutex<Option<CapturedOptionsWrite>>>,
        property: EntityPropertyWithDefinition,
    }

    impl crate::catalog::PropertyCatalogWriter for CapturingWriter {}

    impl EntityPropertyWriter for CapturingWriter {
        async fn apply_entity_property_options(
            &self,
            _entity: model_entity::Entity<'static>,
            _updates: Vec<EntityPropertyOptionDelta>,
        ) -> Result<(), rootcause::Report> {
            unreachable!("this test does not request composed option updates")
        }

        async fn delete_entity_property(
            &self,
            _entity_type: model_entity::EntityType,
            _entity_id: String,
            _entity_property_id: Uuid,
        ) -> Result<(), rootcause::Report> {
            Ok(())
        }

        async fn set_entity_property(
            &self,
            entity_type: model_entity::EntityType,
            entity_id: String,
            property_definition_id: Uuid,
            value: Option<SetPropertyValue>,
        ) -> Result<EntityPropertyWithDefinition, rootcause::Report> {
            *self.write.lock().expect("capture mutex poisoned") =
                Some((entity_type, entity_id, property_definition_id, value));
            Ok(self.property.clone())
        }

        async fn set_task_property(
            &self,
            task_id: Uuid,
            property_definition_id: Uuid,
            value: Option<SetPropertyValue>,
        ) -> Result<properties::domain::model::EntityPropertyMutation, rootcause::Report> {
            let property = self
                .set_entity_property(
                    model_entity::EntityType::Document,
                    task_id.to_string(),
                    property_definition_id,
                    value,
                )
                .await?;
            Ok(properties::domain::model::EntityPropertyMutation {
                property,
                affected_task_ids: Vec::new(),
            })
        }

        async fn apply_task_dependency_delta(
            &self,
            _task_id: Uuid,
            _property_definition_id: Uuid,
            _delta: properties::domain::model::TaskDependencyDelta,
        ) -> Result<properties::domain::model::EntityPropertyMutation, rootcause::Report> {
            Err(rootcause::report!("unexpected dependency delta"))
        }

        async fn update_entity_property_options(
            &self,
            entity_type: model_entity::EntityType,
            entity_id: String,
            updates: Vec<EntityPropertyOptionDelta>,
        ) -> Result<Vec<EntityPropertyWithDefinition>, rootcause::Report> {
            *self.options_write.lock().expect("capture mutex poisoned") = Some((
                entity_type,
                entity_id,
                updates
                    .into_iter()
                    .map(|update| {
                        (
                            update.property_definition_id,
                            update.add_option_ids,
                            update.remove_option_ids,
                        )
                    })
                    .collect(),
            ));
            Ok(vec![self.property.clone()])
        }
    }

    #[tokio::test]
    async fn set_entity_property_forwards_to_writer() {
        let property_assignment_id = Uuid::from_u128(3);
        let property_definition_id = Uuid::from_u128(1);
        let option_id = Uuid::from_u128(2);
        let now = chrono::Utc::now();
        let writer = CapturingWriter {
            write: Arc::default(),
            options_write: Arc::default(),
            property: EntityPropertyWithDefinition {
                property: models_properties::service::entity_property::EntityProperty {
                    id: property_assignment_id,
                    entity_id: "task-1".to_owned(),
                    entity_type: models_properties::EntityType::Task,
                    property_definition_id,
                    created_at: now,
                    updated_at: now,
                },
                definition: models_properties::service::property_definition::PropertyDefinition {
                    id: property_definition_id,
                    owner: models_properties::PropertyOwner::System,
                    display_name: "Status".to_owned(),
                    data_type: models_properties::DataType::SelectString,
                    is_multi_select: false,
                    specific_entity_type: Some(models_properties::EntityType::Task),
                    created_at: now,
                    updated_at: now,
                    is_system: true,
                    is_metadata: false,
                },
                value: Some(
                    models_properties::service::property_value::PropertyValue::SelectOption(vec![
                        option_id,
                    ]),
                ),
                options: None,
            },
        };
        let writer_data = writer.clone();
        let schema = Schema::build(
            QueryRoot,
            PropertiesMutationRoot::<CapturingWriter>::new(),
            EmptySubscription,
        )
        .data(writer_data)
        .finish();
        let response = schema
            .execute(format!(
                r#"
                mutation {{
                    setEntityProperty(input: {{
                        entityType: DOCUMENT,
                        entityId: "task-1",
                        propertyDefinitionId: "{property_definition_id}",
                        value: {{ selectOption: "{option_id}" }}
                    }}) {{
                        id
                        propertyDefinitionId
                        displayName
                        dataType
                        isMultiSelect
                        specificEntityType
                        isSystem
                        isMetadata
                        value {{
                            __typename
                            ... on GraphqlSelectOptionPropertyValue {{
                                optionIds
                            }}
                        }}
                    }}
                }}
                "#
            ))
            .await;

        assert!(response.errors.is_empty(), "{:?}", response.errors);
        assert_eq!(
            response.data,
            async_graphql::value!({
                "setEntityProperty": {
                    "id": property_assignment_id.to_string(),
                    "propertyDefinitionId": property_definition_id.to_string(),
                    "displayName": "Status",
                    "dataType": "SELECT_STRING",
                    "isMultiSelect": false,
                    "specificEntityType": "TASK",
                    "isSystem": true,
                    "isMetadata": false,
                    "value": {
                        "__typename": "GraphqlSelectOptionPropertyValue",
                        "optionIds": [option_id.to_string()],
                    },
                }
            })
        );
        assert_eq!(
            writer.write.lock().expect("capture mutex poisoned").clone(),
            Some((
                model_entity::EntityType::Document,
                "task-1".to_string(),
                property_definition_id,
                Some(SetPropertyValue::SelectOption { option_id }),
            ))
        );
    }

    #[tokio::test]
    async fn set_entity_property_keeps_whether_a_date_has_a_time() {
        let property_definition_id = Uuid::from_u128(4);
        let at = chrono::DateTime::parse_from_rfc3339("2026-11-24T21:00:00Z")
            .expect("valid instant")
            .with_timezone(&chrono::Utc);
        for (input, has_time, time_zone) in [
            ("date", false, None),
            ("dateWithTime", true, None),
            ("date", false, Some(chrono_tz::America::Los_Angeles)),
            ("dateWithTime", true, Some(chrono_tz::Pacific::Auckland)),
        ] {
            let zone_argument = time_zone
                .map(|zone| format!(r#", timeZone: "{}""#, zone.name()))
                .unwrap_or_default();
            let stored = if has_time {
                models_properties::shared::DateValue::with_time(at)
            } else {
                models_properties::shared::DateValue::new(at)
            };
            let writer = CapturingWriter {
                write: Arc::default(),
                options_write: Arc::default(),
                property: EntityPropertyWithDefinition {
                    property: models_properties::service::entity_property::EntityProperty {
                        id: Uuid::from_u128(5),
                        entity_id: "task-1".to_owned(),
                        entity_type: models_properties::EntityType::Task,
                        property_definition_id,
                        created_at: at,
                        updated_at: at,
                    },
                    definition:
                        models_properties::service::property_definition::PropertyDefinition {
                            id: property_definition_id,
                            owner: models_properties::PropertyOwner::System,
                            display_name: "Start Date".to_owned(),
                            data_type: models_properties::DataType::Date,
                            is_multi_select: false,
                            specific_entity_type: None,
                            created_at: at,
                            updated_at: at,
                            is_system: true,
                            is_metadata: false,
                        },
                    value: Some(
                        models_properties::service::property_value::PropertyValue::Date(stored),
                    ),
                    options: None,
                },
            };
            let schema = Schema::build(
                QueryRoot,
                PropertiesMutationRoot::<CapturingWriter>::new(),
                EmptySubscription,
            )
            .data(writer.clone())
            .finish();

            let response = schema
                .execute(format!(
                    r#"
                    mutation {{
                        setEntityProperty(input: {{
                            entityType: DOCUMENT,
                            entityId: "task-1",
                            propertyDefinitionId: "{property_definition_id}",
                            value: {{ {input}: "2026-11-24T21:00:00Z" }}{zone_argument}
                        }}) {{
                            value {{
                                ... on GraphqlDatePropertyValue {{
                                    value
                                    hasTime
                                }}
                            }}
                        }}
                    }}
                    "#
                ))
                .await;

            assert!(response.errors.is_empty(), "{:?}", response.errors);
            assert_eq!(
                response.data,
                async_graphql::value!({
                    "setEntityProperty": {
                        "value": { "value": "2026-11-24T21:00:00+00:00", "hasTime": has_time },
                    }
                })
            );
            assert_eq!(
                writer.write.lock().expect("capture mutex poisoned").clone(),
                Some((
                    model_entity::EntityType::Document,
                    "task-1".to_string(),
                    property_definition_id,
                    Some(SetPropertyValue::Date {
                        value: at,
                        has_time,
                        time_zone,
                    }),
                ))
            );
        }
    }

    #[tokio::test]
    async fn set_entity_property_refuses_a_time_zone_the_tz_database_does_not_know() {
        let schema = Schema::build(
            QueryRoot,
            PropertiesMutationRoot::<CapturingWriter>::new(),
            EmptySubscription,
        )
        .data(CapturingWriter {
            write: Arc::default(),
            options_write: Arc::default(),
            property: tag_property(Uuid::from_u128(5), Uuid::from_u128(4), vec![]),
        })
        .finish();
        let response = schema
            .execute(
                r#"mutation {
                    setEntityProperty(input: {
                        entityType: DOCUMENT,
                        entityId: "task-1",
                        propertyDefinitionId: "00000000-0000-0000-0000-000000000004",
                        value: { date: "2026-11-24T00:00:00Z" },
                        timeZone: "Mars/Olympus_Mons"
                    }) { id }
                }"#,
            )
            .await;
        assert_eq!(response.errors.len(), 1, "{:?}", response.errors);
    }

    /// A user-owned multi-select tag property carrying `option_ids`.
    fn tag_property(
        property_assignment_id: Uuid,
        property_definition_id: Uuid,
        option_ids: Vec<Uuid>,
    ) -> EntityPropertyWithDefinition {
        let now = chrono::Utc::now();
        EntityPropertyWithDefinition {
            property: models_properties::service::entity_property::EntityProperty {
                id: property_assignment_id,
                entity_id: "doc-1".to_owned(),
                entity_type: models_properties::EntityType::Document,
                property_definition_id,
                created_at: now,
                updated_at: now,
            },
            definition: models_properties::service::property_definition::PropertyDefinition {
                id: property_definition_id,
                owner: models_properties::PropertyOwner::User {
                    user_id: "macro|austin@macro.com".to_owned(),
                },
                display_name: "Tags".to_owned(),
                data_type: models_properties::DataType::Tag,
                is_multi_select: true,
                specific_entity_type: None,
                created_at: now,
                updated_at: now,
                is_system: false,
                is_metadata: false,
            },
            value: Some(
                models_properties::service::property_value::PropertyValue::SelectOption(option_ids),
            ),
            options: None,
        }
    }

    #[tokio::test]
    async fn update_entity_property_options_forwards_deltas_and_returns_properties() {
        let property_assignment_id = Uuid::from_u128(7);
        let property_definition_id = Uuid::from_u128(4);
        let added_option_id = Uuid::from_u128(5);
        let removed_option_id = Uuid::from_u128(6);
        let writer = CapturingWriter {
            write: Arc::default(),
            options_write: Arc::default(),
            property: tag_property(
                property_assignment_id,
                property_definition_id,
                vec![added_option_id],
            ),
        };
        let writer_data = writer.clone();
        let schema = Schema::build(
            QueryRoot,
            PropertiesMutationRoot::<CapturingWriter>::new(),
            EmptySubscription,
        )
        .data(writer_data)
        .finish();
        let response = schema
            .execute(format!(
                r#"
                mutation {{
                    updateEntityPropertyOptions(input: {{
                        entityType: DOCUMENT,
                        entityId: "doc-1",
                        properties: [{{
                            propertyDefinitionId: "{property_definition_id}",
                            addOptionIds: ["{added_option_id}"],
                            removeOptionIds: ["{removed_option_id}"]
                        }}]
                    }}) {{
                        id
                        propertyDefinitionId
                        dataType
                        isMultiSelect
                        value {{
                            __typename
                            ... on GraphqlSelectOptionPropertyValue {{
                                optionIds
                            }}
                        }}
                    }}
                }}
                "#
            ))
            .await;

        assert!(response.errors.is_empty(), "{:?}", response.errors);
        assert_eq!(
            response.data,
            async_graphql::value!({
                "updateEntityPropertyOptions": [{
                    "id": property_assignment_id.to_string(),
                    "propertyDefinitionId": property_definition_id.to_string(),
                    "dataType": "TAG",
                    "isMultiSelect": true,
                    "value": {
                        "__typename": "GraphqlSelectOptionPropertyValue",
                        "optionIds": [added_option_id.to_string()],
                    },
                }]
            })
        );
        assert_eq!(
            writer
                .options_write
                .lock()
                .expect("capture mutex poisoned")
                .clone(),
            Some((
                model_entity::EntityType::Document,
                "doc-1".to_string(),
                vec![(
                    property_definition_id,
                    vec![added_option_id],
                    vec![removed_option_id],
                )],
            ))
        );
    }
}
