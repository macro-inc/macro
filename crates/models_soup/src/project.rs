use chrono::Utc;
use model_owner::Owner;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A project as displayed in Soup.
#[derive(Serialize, Clone, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct SoupProject<T = ()> {
    /// The id of the project
    pub id: Uuid,

    /// The name of the project
    pub name: String,

    /// The owner of the project
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub owner_id: Owner,

    /// The parent project id
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<Uuid>,

    /// Linked initiative (user-facing Project) id when this folder backs a Project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initiative_id: Option<Uuid>,

    /// Entity-owned icon and color overrides (populated from the linked initiative for backing folders).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<model_entity::EntityAppearance>,

    /// The time the project was created
    pub created_at: chrono::DateTime<Utc>,

    /// The time the project was updated
    pub updated_at: chrono::DateTime<Utc>,

    /// The time the document was last viewed
    pub viewed_at: Option<chrono::DateTime<Utc>>,

    /// The time the project was deleted
    pub deleted_at: Option<chrono::DateTime<Utc>>,

    /// Extra fields passed from above
    #[serde(flatten)]
    pub extra: T,
}
