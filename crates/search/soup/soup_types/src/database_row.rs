use chrono::{DateTime, Utc};
use model_owner::Owner;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A row of a Macro database table in the Soup feed. Its cells are its
/// entity properties; access is its database's.
#[derive(Serialize, Clone, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct SoupDatabaseRow<T = ()> {
    /// Row identifier.
    pub id: Uuid,
    /// The table the row belongs to.
    pub table_id: Uuid,
    /// The database the table belongs to.
    pub database_id: Uuid,
    /// Trimmed non-empty value from the table's first column, when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The display name of the table the row belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table_name: Option<String>,
    /// The display name of the database the row belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub database_name: Option<String>,
    /// The parent database's icon and color overrides, when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub database_appearance: Option<entity_kind::EntityAppearance>,
    /// Fractional index ordering the row within its table.
    pub position: String,
    /// The database's owner, which owns every row in it.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub owner_id: Owner,
    /// Who created the row, when they still exist.
    pub created_by: Option<String>,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last modification timestamp.
    pub updated_at: DateTime<Utc>,
    /// Enrichment attached by the caller.
    #[serde(flatten)]
    pub extra: T,
}
