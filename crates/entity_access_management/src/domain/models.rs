//! Domain models for entity access management.

use model_entity::EntityType;

pub use models_entity_access_management::EntityAccessSourceType;

/// Current parent-container access inheritance state for an entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessInheritanceState {
    /// Whether this entity currently inherits grants from its parent container chain.
    pub inherits_parent_access: bool,
    /// Immediate parent container (`"Project".id`) if the entity is filed in one.
    pub parent_container_id: Option<uuid::Uuid>,
    /// Display name of the immediate parent container, if any.
    pub parent_container_name: Option<String>,
    /// Initiative identifier if the immediate parent container backs a Project.
    pub parent_initiative_id: Option<uuid::Uuid>,
}

/// Errors that can occur in entity_access_management crate.
#[derive(Debug, thiserror::Error)]
pub enum EntityAccessManagementError {
    /// Unsupported entity type provided
    #[error("unsupported entity type provided {0}")]
    UnsupportedEntityType(EntityType),
    /// Database error occured
    #[error(transparent)]
    DatabaseError(#[from] anyhow::Error),
    /// Invalid project move configuration
    #[error("invalid project move configuration")]
    InvalidProjectMove,
}
