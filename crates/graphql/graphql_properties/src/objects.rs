use async_graphql::{Context, Enum, ID, Object, SimpleObject, Union};
use graphql_common::GraphqlPropertyEntityType;
use properties_types::service::{
    entity_property_with_definition::EntityPropertyWithDefinition, property_value::PropertyValue,
};

use crate::definitions::GraphqlPropertyOption;
use crate::loaders::{EntityPropertiesDataLoader, EntityPropertyReader};

/// A property definition's supported value type.
#[derive(Enum, Clone, Copy, PartialEq, Eq)]
pub enum GraphqlPropertyDataType {
    /// Boolean true/false values.
    Boolean,
    /// Date and time values.
    Date,
    /// A span from a start date-time to an end one.
    DateRange,
    /// Numeric values.
    Number,
    /// String or text values.
    String,
    /// A select property with numeric options.
    SelectNumber,
    /// A select property with string options.
    SelectString,
    /// User- or team-scoped colored labels.
    Tag,
    /// References to other entities.
    Entity,
    /// URL values.
    Link,
}

impl GraphqlPropertyDataType {
    /// Construct a GraphQL data type from the properties-domain model.
    pub fn new(data_type: properties_types::DataType) -> Self {
        match data_type {
            properties_types::DataType::Boolean => Self::Boolean,
            properties_types::DataType::Date => Self::Date,
            properties_types::DataType::DateRange => Self::DateRange,
            properties_types::DataType::Number => Self::Number,
            properties_types::DataType::String => Self::String,
            properties_types::DataType::SelectNumber => Self::SelectNumber,
            properties_types::DataType::SelectString => Self::SelectString,
            properties_types::DataType::Tag => Self::Tag,
            properties_types::DataType::Entity => Self::Entity,
            properties_types::DataType::Link => Self::Link,
        }
    }
}

/// Load the properties attached to an entity through the request-scoped loader.
pub async fn load_entity_properties<R>(
    ctx: &Context<'_>,
    entity: entity_kind::Entity<'static>,
) -> async_graphql::Result<Vec<GraphqlProperty>>
where
    R: EntityPropertyReader,
{
    let loader = ctx.data::<EntityPropertiesDataLoader<R>>()?;
    let properties = loader
        .load_one(entity_kind::OwnedEntity::from(entity))
        .await
        .map_err(|err| async_graphql::Error::new(err.to_string()))?
        .unwrap_or_default();
    Ok(properties.into_iter().map(GraphqlProperty::new).collect())
}

/// A property definition assigned to an entity, together with its current value.
pub struct GraphqlProperty(EntityPropertyWithDefinition);

impl GraphqlProperty {
    /// Construct a GraphQL property from its properties-domain model.
    pub fn new(value: EntityPropertyWithDefinition) -> Self {
        Self(value)
    }
}

/// A property assignment and its current value.
#[Object]
impl GraphqlProperty {
    /// The globally unique identifier of this entity-property assignment.
    async fn id(&self) -> ID {
        ID(self.0.property.id.to_string())
    }

    /// The identifier of the shared property definition.
    async fn property_definition_id(&self) -> ID {
        ID(self.0.definition.id.to_string())
    }

    /// The user-facing name of the property.
    async fn display_name(&self) -> &str {
        &self.0.definition.display_name
    }

    /// The type of value accepted by the property.
    async fn data_type(&self) -> GraphqlPropertyDataType {
        GraphqlPropertyDataType::new(self.0.definition.data_type)
    }

    /// Whether the property can contain more than one value.
    async fn is_multi_select(&self) -> bool {
        self.0.definition.is_multi_select
    }

    /// The required entity type for entity-reference properties, when constrained.
    async fn specific_entity_type(&self) -> Option<GraphqlPropertyEntityType> {
        self.0
            .definition
            .specific_entity_type
            .map(GraphqlPropertyEntityType::new)
    }

    /// Whether this property is managed by the system.
    async fn is_system(&self) -> bool {
        self.0.definition.is_system
    }

    /// Whether this property describes entity metadata.
    async fn is_metadata(&self) -> bool {
        self.0.definition.is_metadata
    }

    /// The current value, represented by exactly one typed union variant.
    async fn value(&self) -> Option<GraphqlPropertyValue> {
        let mut value = GraphqlPropertyValue::new(self.0.value.as_ref()?);
        if let GraphqlPropertyValue::SelectOption(select) = &mut value {
            select.selected_options = self
                .0
                .selected_options()
                .map(|options| options.into_iter().cloned().map(Into::into).collect());
        }
        Some(value)
    }
}

/// A property value represented by a type-safe GraphQL union.
#[derive(Union)]
pub enum GraphqlPropertyValue {
    /// A Boolean value.
    Boolean(GraphqlBooleanPropertyValue),
    /// A numeric value.
    Number(GraphqlNumberPropertyValue),
    /// A string value.
    String(GraphqlStringPropertyValue),
    /// An RFC 3339 date-time value.
    Date(GraphqlDatePropertyValue),
    /// A span from an RFC 3339 start to an RFC 3339 end.
    DateRange(GraphqlDateRangePropertyValue),
    /// One or more selected option identifiers.
    SelectOption(GraphqlSelectOptionPropertyValue),
    /// One or more entity references.
    EntityReference(GraphqlEntityReferencePropertyValue),
    /// One or more URL values.
    Link(GraphqlLinkPropertyValue),
}

/// A Boolean property value.
#[derive(SimpleObject)]
pub struct GraphqlBooleanPropertyValue {
    /// The stored Boolean.
    value: bool,
}

/// A numeric property value.
#[derive(SimpleObject)]
pub struct GraphqlNumberPropertyValue {
    /// The stored number.
    value: f64,
}

/// A string property value.
#[derive(SimpleObject)]
pub struct GraphqlStringPropertyValue {
    /// The stored string.
    value: String,
}

/// A date property value.
#[derive(SimpleObject)]
pub struct GraphqlDatePropertyValue {
    /// The stored instant formatted as RFC 3339.
    value: String,
    /// Whether its time of day was set. Without one the value stands for a
    /// whole day, shown as the day its instant falls on in the viewer's time
    /// zone.
    has_time: bool,
}

/// A date-range property value.
#[derive(SimpleObject)]
pub struct GraphqlDateRangePropertyValue {
    /// Where the range starts, formatted as RFC 3339.
    start: String,
    /// Where the range ends, formatted as RFC 3339; never before the start.
    end: String,
}

/// A select-option property value.
#[derive(SimpleObject)]
pub struct GraphqlSelectOptionPropertyValue {
    /// The selected option identifiers.
    option_ids: Vec<ID>,
    /// The selected options with their group, owner and source, in
    /// `optionIds` order, so a reader needs no option list; null when the
    /// property was read without its options.
    selected_options: Option<Vec<GraphqlPropertyOption>>,
}

/// An entity-reference property value.
#[derive(SimpleObject)]
pub struct GraphqlEntityReferencePropertyValue {
    /// The referenced entities.
    references: Vec<GraphqlPropertyEntityReference>,
}

/// A link property value.
#[derive(SimpleObject)]
pub struct GraphqlLinkPropertyValue {
    /// The stored URLs.
    urls: Vec<String>,
}

impl GraphqlPropertyValue {
    /// Construct a GraphQL property value from its properties-domain model.
    pub fn new(value: &PropertyValue) -> Self {
        match value {
            PropertyValue::Bool(value) => {
                Self::Boolean(GraphqlBooleanPropertyValue { value: *value })
            }
            PropertyValue::Num(value) => Self::Number(GraphqlNumberPropertyValue { value: *value }),
            PropertyValue::Str(value) => Self::String(GraphqlStringPropertyValue {
                value: value.clone(),
            }),
            PropertyValue::Date(value) => Self::Date(GraphqlDatePropertyValue {
                value: value.at().to_rfc3339(),
                has_time: value.has_time(),
            }),
            PropertyValue::DateRange(range) => Self::DateRange(GraphqlDateRangePropertyValue {
                start: range.start().to_rfc3339(),
                end: range.end().to_rfc3339(),
            }),
            PropertyValue::SelectOption(values) => {
                Self::SelectOption(GraphqlSelectOptionPropertyValue {
                    option_ids: values.iter().map(|id| ID(id.to_string())).collect(),
                    selected_options: None,
                })
            }
            PropertyValue::EntityRef(values) => {
                Self::EntityReference(GraphqlEntityReferencePropertyValue {
                    references: values
                        .iter()
                        .map(GraphqlPropertyEntityReference::new)
                        .collect(),
                })
            }
            PropertyValue::Link(values) => Self::Link(GraphqlLinkPropertyValue {
                urls: values.clone(),
            }),
        }
    }
}

/// An entity reference stored in a property value.
#[derive(SimpleObject)]
pub struct GraphqlPropertyEntityReference {
    /// The referenced entity's identifier.
    entity_id: String,
    /// The referenced entity's property-domain type.
    entity_type: GraphqlPropertyEntityType,
    /// The specific message identifier when the reference targets a thread message.
    specific_message_id: Option<ID>,
}

impl GraphqlPropertyEntityReference {
    /// Construct a GraphQL entity reference from its properties-domain model.
    pub fn new(value: &properties_types::EntityReference) -> Self {
        Self {
            entity_id: value.entity_id.clone(),
            entity_type: GraphqlPropertyEntityType::new(value.entity_type),
            specific_message_id: value
                .specific_message_id
                .map(|message_id| ID(message_id.to_string())),
        }
    }
}
