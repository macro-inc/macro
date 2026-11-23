//! PostgreSQL representations of the canonical property enums.
//!
//! Storage adapters convert these wrappers at query boundaries. Domain models,
//! service ports and response DTOs continue to use `properties_types` directly.

use properties_types::{DataType, EntityType};
use sqlx::error::BoxDynError;
use sqlx::postgres::{PgArgumentBuffer, PgHasArrayType, PgTypeInfo, PgValueRef};
use sqlx::{Decode, Encode, Postgres, Type, encode::IsNull};

#[cfg(test)]
mod test;

/// The storage representation of the original property data type.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PgDataType(pub DataType);

impl PgDataType {
    fn label(self) -> &'static str {
        match self.0 {
            DataType::Boolean => "BOOLEAN",
            DataType::Date => "DATE",
            DataType::DateRange => "DATE_RANGE",
            DataType::Number => "NUMBER",
            DataType::String => "STRING",
            DataType::SelectNumber => "SELECT_NUMBER",
            DataType::SelectString => "SELECT_STRING",
            DataType::Tag => "TAG",
            DataType::Entity => "ENTITY",
            DataType::Link => "LINK",
        }
    }

    fn from_label(value: &str) -> Result<Self, BoxDynError> {
        let value = match value {
            "BOOLEAN" => DataType::Boolean,
            "DATE" => DataType::Date,
            "DATE_RANGE" => DataType::DateRange,
            "NUMBER" => DataType::Number,
            "STRING" => DataType::String,
            "SELECT_NUMBER" => DataType::SelectNumber,
            "SELECT_STRING" => DataType::SelectString,
            "TAG" => DataType::Tag,
            "ENTITY" => DataType::Entity,
            "LINK" => DataType::Link,
            _ => return Err(format!("invalid value {value:?} for enum DataType").into()),
        };
        Ok(Self(value))
    }
}

impl From<DataType> for PgDataType {
    fn from(value: DataType) -> Self {
        Self(value)
    }
}

impl From<PgDataType> for DataType {
    fn from(value: PgDataType) -> Self {
        value.0
    }
}

impl Type<Postgres> for PgDataType {
    fn type_info() -> PgTypeInfo {
        PgTypeInfo::with_name("property_data_type")
    }
}

impl PgHasArrayType for PgDataType {
    fn array_type_info() -> PgTypeInfo {
        PgTypeInfo::array_of("property_data_type")
    }
}

impl<'q> Encode<'q, Postgres> for PgDataType {
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        <&str as Encode<'q, Postgres>>::encode(self.label(), buf)
    }

    fn size_hint(&self) -> usize {
        <&str as Encode<'q, Postgres>>::size_hint(&self.label())
    }
}

impl<'r> Decode<'r, Postgres> for PgDataType {
    fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
        Self::from_label(<&str as Decode<'r, Postgres>>::decode(value)?)
    }
}

/// The storage representation of the original property entity type.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PgEntityType(pub EntityType);

impl PgEntityType {
    fn label(self) -> &'static str {
        match self.0 {
            EntityType::CalendarEvent => "CALENDAR_EVENT",
            EntityType::CallRecord => "CALL_RECORD",
            EntityType::Channel => "CHANNEL",
            EntityType::Chat => "CHAT",
            EntityType::Company => "COMPANY",
            EntityType::DatabaseRow => "DATABASE_ROW",
            EntityType::Contact => "CONTACT",
            EntityType::Document => "DOCUMENT",
            EntityType::Initiative => "INITIATIVE",
            EntityType::Project => "PROJECT",
            EntityType::Task => "TASK",
            EntityType::Thread => "THREAD",
            EntityType::User => "USER",
        }
    }

    fn from_label(value: &str) -> Result<Self, BoxDynError> {
        let value = match value {
            "CALENDAR_EVENT" => EntityType::CalendarEvent,
            "CALL_RECORD" => EntityType::CallRecord,
            "CHANNEL" => EntityType::Channel,
            "CHAT" => EntityType::Chat,
            "COMPANY" => EntityType::Company,
            "DATABASE_ROW" => EntityType::DatabaseRow,
            "CONTACT" => EntityType::Contact,
            "DOCUMENT" => EntityType::Document,
            "INITIATIVE" => EntityType::Initiative,
            "PROJECT" => EntityType::Project,
            "TASK" => EntityType::Task,
            "THREAD" => EntityType::Thread,
            "USER" => EntityType::User,
            _ => return Err(format!("invalid value {value:?} for enum EntityType").into()),
        };
        Ok(Self(value))
    }
}

impl From<EntityType> for PgEntityType {
    fn from(value: EntityType) -> Self {
        Self(value)
    }
}

impl From<PgEntityType> for EntityType {
    fn from(value: PgEntityType) -> Self {
        value.0
    }
}

impl Type<Postgres> for PgEntityType {
    fn type_info() -> PgTypeInfo {
        PgTypeInfo::with_name("property_entity_type")
    }
}

impl PgHasArrayType for PgEntityType {
    fn array_type_info() -> PgTypeInfo {
        PgTypeInfo::array_of("property_entity_type")
    }
}

impl<'q> Encode<'q, Postgres> for PgEntityType {
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        <&str as Encode<'q, Postgres>>::encode(self.label(), buf)
    }

    fn size_hint(&self) -> usize {
        <&str as Encode<'q, Postgres>>::size_hint(&self.label())
    }
}

impl<'r> Decode<'r, Postgres> for PgEntityType {
    fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
        Self::from_label(<&str as Decode<'r, Postgres>>::decode(value)?)
    }
}
