use chrono::{DateTime, Utc};
use model_owner::Owner;
pub use models_forms::{Audience, FormStatus};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A Macro form in the Soup feed: a questionnaire whose answers land as rows
/// of one database table. Forms have no view history.
#[derive(Serialize, Clone, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct SoupForm<T = ()> {
    /// Form identifier.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// The form's introduction, shown above its questions.
    pub description: String,
    /// Entity-owned icon and color overrides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<model_entity::EntityAppearance>,
    /// The form's owner.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub owner_id: Owner,
    /// The database its responses are written to.
    pub database_id: Uuid,
    /// The table its responses are written to.
    pub table_id: Uuid,
    /// Whether the form takes responses, as its owner set it.
    pub status: FormStatus,
    /// Who may respond.
    pub audience: Audience,
    /// Whether the form was made in passing, such as a channel poll, and
    /// stays out of Drive.
    pub is_hidden_in_drive: bool,
    /// The folder the form is filed in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<Uuid>,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last modification timestamp.
    pub updated_at: DateTime<Utc>,
    /// When the form was moved to the trash.
    pub trashed_at: Option<DateTime<Utc>>,
    /// Enrichment attached by the caller.
    #[serde(flatten)]
    pub extra: T,
}
