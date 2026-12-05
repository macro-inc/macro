use chrono::{DateTime, Utc};
use model_owner::Owner;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A Macro database in the Soup feed: a collection of tables, shared and
/// filed into folders like a document. Databases have no view history.
#[derive(Serialize, Clone, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct SoupDatabase<T = ()> {
    /// Database identifier.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// Entity-owned icon and color overrides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<model_entity::EntityAppearance>,
    /// The database's owner.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub owner_id: Owner,
    /// The folder the database is filed in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<Uuid>,
    /// Whether a form kept out of Drive, such as a channel poll, writes to
    /// this database, which then stays out of Drive with it.
    pub is_hidden_in_drive: bool,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last modification timestamp.
    pub updated_at: DateTime<Utc>,
    /// When the database was moved to the trash.
    pub trashed_at: Option<DateTime<Utc>>,
    /// Enrichment attached by the caller.
    #[serde(flatten)]
    pub extra: T,
}
