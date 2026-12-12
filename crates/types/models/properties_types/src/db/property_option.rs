//! Database layer property option model.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::error::DbConversionError;
use crate::shared::PropertyOwner;

/// A selectable option for select-type properties (database representation).
///
/// The database stores number and string values in separate columns,
/// which are converted to the service layer's PropertyOptionValue enum.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PropertyOption {
    pub id: Uuid,
    pub property_definition_id: Uuid,
    pub display_order: i32,
    pub number_value: Option<f64>,
    pub string_value: Option<String>,
    pub color: Option<String>,
    pub option_group: Option<String>,
    pub owner_user_id: Option<String>,
    pub owner_team_id: Option<Uuid>,
    pub source_option_id: Option<Uuid>,
    /// When the option was archived; see the service model's `archived`.
    pub archived_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Read an option's owner columns; neither set means the option belongs to its
/// definition. The `property_options_owner_group_source` constraint forbids
/// both being set.
pub fn option_owner_from_columns(
    owner_user_id: Option<String>,
    owner_team_id: Option<Uuid>,
) -> Option<PropertyOwner> {
    match (owner_user_id, owner_team_id) {
        (Some(user_id), _) => Some(PropertyOwner::User { user_id }),
        (None, Some(team_id)) => Some(PropertyOwner::Team { team_id }),
        (None, None) => None,
    }
}

// ===== Conversions =====

impl std::convert::TryFrom<PropertyOption> for crate::service::property_option::PropertyOption {
    type Error = DbConversionError;

    fn try_from(db: PropertyOption) -> Result<Self, Self::Error> {
        let value = match (&db.number_value, &db.string_value) {
            (Some(n), None) => crate::service::property_option::PropertyOptionValue::Number(*n),
            (None, Some(s)) => {
                crate::service::property_option::PropertyOptionValue::String(s.clone())
            }
            (Some(_), Some(_)) => {
                return Err(DbConversionError::PropertyOptionBothValuesSet { id: db.id });
            }
            (None, None) => {
                return Err(DbConversionError::PropertyOptionNoValueSet { id: db.id });
            }
        };

        Ok(Self {
            id: db.id,
            property_definition_id: db.property_definition_id,
            display_order: db.display_order,
            value,
            color: db.color,
            group: db.option_group,
            owner: option_owner_from_columns(db.owner_user_id, db.owner_team_id),
            source_option_id: db.source_option_id,
            archived: db.archived_at.is_some(),
            created_at: db.created_at,
            updated_at: db.updated_at,
        })
    }
}
