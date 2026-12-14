use macro_rpc::convert::{ConversionError, date_time, enumeration, invalid, required, timestamp};
use properties_types::service::property_definition::PropertyDefinition;
use properties_types::service::property_value::PropertyValue;
use properties_types::shared::{
    DataType, DateRange, DateValue, EntityReference, EntityType, PropertyOwner,
};
use soup_property::{SoupProperty, SoupSelectedOption};

use crate::convert::{optional_uuid, uuid};
use crate::generated as proto;

fn data_type_to_proto(value: DataType) -> i32 {
    match value {
        DataType::Boolean => proto::PropertyDataType::Boolean,
        DataType::Date => proto::PropertyDataType::Date,
        DataType::DateRange => proto::PropertyDataType::DateRange,
        DataType::Number => proto::PropertyDataType::Number,
        DataType::String => proto::PropertyDataType::String,
        DataType::SelectNumber => proto::PropertyDataType::SelectNumber,
        DataType::SelectString => proto::PropertyDataType::SelectString,
        DataType::Tag => proto::PropertyDataType::Tag,
        DataType::Entity => proto::PropertyDataType::Entity,
        DataType::Link => proto::PropertyDataType::Link,
    }
    .into()
}

fn data_type_from_proto(value: i32) -> Result<DataType, ConversionError> {
    enumeration(value, "data_type", |kind| match kind {
        proto::PropertyDataType::Unspecified => None,
        proto::PropertyDataType::Boolean => Some(DataType::Boolean),
        proto::PropertyDataType::Date => Some(DataType::Date),
        proto::PropertyDataType::DateRange => Some(DataType::DateRange),
        proto::PropertyDataType::Number => Some(DataType::Number),
        proto::PropertyDataType::String => Some(DataType::String),
        proto::PropertyDataType::SelectNumber => Some(DataType::SelectNumber),
        proto::PropertyDataType::SelectString => Some(DataType::SelectString),
        proto::PropertyDataType::Tag => Some(DataType::Tag),
        proto::PropertyDataType::Entity => Some(DataType::Entity),
        proto::PropertyDataType::Link => Some(DataType::Link),
    })
}

fn entity_type_to_proto(value: EntityType) -> i32 {
    match value {
        EntityType::CalendarEvent => proto::PropertyEntityType::CalendarEvent,
        EntityType::CallRecord => proto::PropertyEntityType::CallRecord,
        EntityType::Channel => proto::PropertyEntityType::Channel,
        EntityType::Chat => proto::PropertyEntityType::Chat,
        EntityType::Company => proto::PropertyEntityType::Company,
        EntityType::DatabaseRow => proto::PropertyEntityType::DatabaseRow,
        EntityType::Contact => proto::PropertyEntityType::Contact,
        EntityType::Document => proto::PropertyEntityType::Document,
        EntityType::Initiative => proto::PropertyEntityType::Initiative,
        EntityType::Project => proto::PropertyEntityType::Project,
        EntityType::Task => proto::PropertyEntityType::Task,
        EntityType::Thread => proto::PropertyEntityType::Thread,
        EntityType::User => proto::PropertyEntityType::User,
    }
    .into()
}

fn required_entity_type_from_proto(
    value: i32,
    field: &'static str,
) -> Result<EntityType, ConversionError> {
    enumeration(value, field, |kind| match kind {
        proto::PropertyEntityType::Unspecified => None,
        proto::PropertyEntityType::CalendarEvent => Some(EntityType::CalendarEvent),
        proto::PropertyEntityType::CallRecord => Some(EntityType::CallRecord),
        proto::PropertyEntityType::Channel => Some(EntityType::Channel),
        proto::PropertyEntityType::Chat => Some(EntityType::Chat),
        proto::PropertyEntityType::Company => Some(EntityType::Company),
        proto::PropertyEntityType::DatabaseRow => Some(EntityType::DatabaseRow),
        proto::PropertyEntityType::Contact => Some(EntityType::Contact),
        proto::PropertyEntityType::Document => Some(EntityType::Document),
        proto::PropertyEntityType::Initiative => Some(EntityType::Initiative),
        proto::PropertyEntityType::Project => Some(EntityType::Project),
        proto::PropertyEntityType::Task => Some(EntityType::Task),
        proto::PropertyEntityType::Thread => Some(EntityType::Thread),
        proto::PropertyEntityType::User => Some(EntityType::User),
    })
}

fn optional_entity_type_from_proto(
    value: i32,
    field: &'static str,
) -> Result<Option<EntityType>, ConversionError> {
    match proto::PropertyEntityType::try_from(value) {
        Ok(proto::PropertyEntityType::Unspecified) => Ok(None),
        Ok(_) => required_entity_type_from_proto(value, field).map(Some),
        Err(_) => Err(invalid(field, format!("unknown value {value}"))),
    }
}

impl From<PropertyOwner> for proto::PropertyOwner {
    fn from(value: PropertyOwner) -> Self {
        let owner = match value {
            PropertyOwner::User { user_id } => proto::property_owner::Owner::UserId(user_id),
            PropertyOwner::Team { team_id } => {
                proto::property_owner::Owner::TeamId(team_id.to_string())
            }
            PropertyOwner::Database { database_id } => {
                proto::property_owner::Owner::DatabaseId(database_id.to_string())
            }
            PropertyOwner::System => proto::property_owner::Owner::System(proto::Empty {}),
        };
        Self { owner: Some(owner) }
    }
}

impl TryFrom<proto::PropertyOwner> for PropertyOwner {
    type Error = ConversionError;

    fn try_from(value: proto::PropertyOwner) -> Result<Self, Self::Error> {
        match required(value.owner, "owner")? {
            proto::property_owner::Owner::UserId(user_id) => Ok(Self::User { user_id }),
            proto::property_owner::Owner::TeamId(team_id) => Ok(Self::Team {
                team_id: uuid(&team_id, "team_id")?,
            }),
            proto::property_owner::Owner::DatabaseId(database_id) => Ok(Self::Database {
                database_id: uuid(&database_id, "database_id")?,
            }),
            proto::property_owner::Owner::System(_) => Ok(Self::System),
        }
    }
}

impl From<PropertyDefinition> for proto::PropertyDefinition {
    fn from(value: PropertyDefinition) -> Self {
        Self {
            id: value.id.to_string(),
            owner: Some(value.owner.into()),
            display_name: value.display_name,
            data_type: data_type_to_proto(value.data_type),
            is_multi_select: value.is_multi_select,
            specific_entity_type: value
                .specific_entity_type
                .map(entity_type_to_proto)
                .unwrap_or(proto::PropertyEntityType::Unspecified.into()),
            created_at: Some(timestamp(value.created_at)),
            updated_at: Some(timestamp(value.updated_at)),
            is_system: value.is_system,
            is_metadata: value.is_metadata,
        }
    }
}

impl TryFrom<proto::PropertyDefinition> for PropertyDefinition {
    type Error = ConversionError;

    fn try_from(value: proto::PropertyDefinition) -> Result<Self, Self::Error> {
        Ok(Self {
            id: uuid(&value.id, "id")?,
            owner: required(value.owner, "owner")?.try_into()?,
            display_name: value.display_name,
            data_type: data_type_from_proto(value.data_type)?,
            is_multi_select: value.is_multi_select,
            specific_entity_type: optional_entity_type_from_proto(
                value.specific_entity_type,
                "specific_entity_type",
            )?,
            created_at: date_time(value.created_at, "created_at")?,
            updated_at: date_time(value.updated_at, "updated_at")?,
            is_system: value.is_system,
            is_metadata: value.is_metadata,
        })
    }
}

impl From<EntityReference> for proto::PropertyEntityReference {
    fn from(value: EntityReference) -> Self {
        Self {
            entity_id: value.entity_id,
            entity_type: entity_type_to_proto(value.entity_type),
            specific_message_id: value.specific_message_id.map(|id| id.to_string()),
        }
    }
}

impl TryFrom<proto::PropertyEntityReference> for EntityReference {
    type Error = ConversionError;

    fn try_from(value: proto::PropertyEntityReference) -> Result<Self, Self::Error> {
        Ok(Self {
            entity_id: value.entity_id,
            entity_type: required_entity_type_from_proto(value.entity_type, "entity_type")?,
            specific_message_id: optional_uuid(value.specific_message_id, "specific_message_id")?,
        })
    }
}

impl From<PropertyValue> for proto::PropertyValue {
    fn from(value: PropertyValue) -> Self {
        let value = match value {
            PropertyValue::Bool(v) => proto::property_value::Value::BoolValue(v),
            PropertyValue::Num(v) => proto::property_value::Value::NumValue(v),
            PropertyValue::Str(v) => proto::property_value::Value::StrValue(v),
            PropertyValue::Date(v) => {
                proto::property_value::Value::DateValue(proto::PropertyDateValue {
                    at: Some(timestamp(v.at())),
                    has_time: v.has_time(),
                })
            }
            PropertyValue::DateRange(v) => {
                proto::property_value::Value::DateRangeValue(proto::PropertyDateRangeValue {
                    start: Some(timestamp(v.start())),
                    end: Some(timestamp(v.end())),
                })
            }
            PropertyValue::SelectOption(ids) => {
                proto::property_value::Value::SelectOptionIds(proto::UuidList {
                    values: ids.into_iter().map(|id| id.to_string()).collect(),
                })
            }
            PropertyValue::EntityRef(refs) => {
                proto::property_value::Value::EntityRefs(proto::PropertyEntityReferenceList {
                    values: refs.into_iter().map(Into::into).collect(),
                })
            }
            PropertyValue::Link(links) => {
                proto::property_value::Value::Links(proto::StringList { values: links })
            }
        };
        Self { value: Some(value) }
    }
}

impl TryFrom<proto::PropertyValue> for PropertyValue {
    type Error = ConversionError;

    fn try_from(value: proto::PropertyValue) -> Result<Self, Self::Error> {
        match required(value.value, "value")? {
            proto::property_value::Value::BoolValue(v) => Ok(Self::Bool(v)),
            proto::property_value::Value::NumValue(v) => Ok(Self::Num(v)),
            proto::property_value::Value::StrValue(v) => Ok(Self::Str(v)),
            proto::property_value::Value::DateValue(v) => {
                let at = date_time(v.at, "at")?;
                Ok(Self::Date(if v.has_time {
                    DateValue::with_time(at)
                } else {
                    DateValue::new(at)
                }))
            }
            proto::property_value::Value::DateRangeValue(v) => {
                let start = date_time(v.start, "start")?;
                let end = date_time(v.end, "end")?;
                let range = DateRange::new(start, end)
                    .map_err(|_| invalid("end", "date range cannot end before it starts"))?;
                Ok(Self::DateRange(range))
            }
            proto::property_value::Value::SelectOptionIds(ids) => Ok(Self::SelectOption(
                ids.values
                    .iter()
                    .map(|raw| uuid(raw, "select_option_ids"))
                    .collect::<Result<Vec<_>, _>>()?,
            )),
            proto::property_value::Value::EntityRefs(refs) => Ok(Self::EntityRef(
                refs.values
                    .into_iter()
                    .map(TryInto::try_into)
                    .collect::<Result<Vec<_>, _>>()?,
            )),
            proto::property_value::Value::Links(links) => Ok(Self::Link(links.values)),
        }
    }
}

impl From<SoupProperty> for proto::SoupProperty {
    fn from(value: SoupProperty) -> Self {
        Self {
            id: value.id.to_string(),
            definition: Some(value.definition.into()),
            value: value.value.map(Into::into),
            selected_options: value.selected_options.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<SoupSelectedOption> for proto::SoupSelectedOption {
    fn from(value: SoupSelectedOption) -> Self {
        Self {
            id: value.id.to_string(),
            group: value.group,
            source_option_id: value.source_option_id.map(|id| id.to_string()),
            display_order: value.display_order,
            color: value.color,
        }
    }
}

impl TryFrom<proto::SoupSelectedOption> for SoupSelectedOption {
    type Error = ConversionError;

    fn try_from(value: proto::SoupSelectedOption) -> Result<Self, Self::Error> {
        Ok(Self {
            id: uuid(&value.id, "selected_options.id")?,
            group: value.group,
            source_option_id: value
                .source_option_id
                .map(|id| uuid(&id, "selected_options.source_option_id"))
                .transpose()?,
            display_order: value.display_order,
            color: value.color,
        })
    }
}

impl TryFrom<proto::SoupProperty> for SoupProperty {
    type Error = ConversionError;

    fn try_from(value: proto::SoupProperty) -> Result<Self, Self::Error> {
        Ok(Self {
            id: uuid(&value.id, "id")?,
            definition: required(value.definition, "definition")?.try_into()?,
            value: value.value.map(TryInto::try_into).transpose()?,
            selected_options: value
                .selected_options
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
        })
    }
}

pub(crate) fn properties_to_proto(
    properties: Option<Vec<SoupProperty>>,
) -> Option<proto::SoupPropertyList> {
    properties.map(|items| proto::SoupPropertyList {
        items: items.into_iter().map(Into::into).collect(),
    })
}

pub(crate) fn properties_from_proto(
    properties: Option<proto::SoupPropertyList>,
) -> Result<Option<Vec<SoupProperty>>, ConversionError> {
    properties
        .map(|list| {
            list.items
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()
}
