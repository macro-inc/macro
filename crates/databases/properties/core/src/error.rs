//! Domain error types for properties.

use properties_types::service::property_option::PropertyOption;
use thiserror::Error;

/// A stored property value cannot be decoded or used for the requested mutation.
#[derive(Debug, Error)]
#[error("Stored property value is invalid for this operation")]
#[doc(hidden)]
pub struct InvalidStoredPropertyValue;

/// Domain error type for property operations.
#[derive(Debug, Error)]
pub enum PropertiesErr {
    /// Concurrent dependency work rolled back; retry the idempotent request.
    #[error("Task dependencies changed; retry")]
    DependencyContended,

    /// A direct dependency cycle would be introduced.
    #[error("Task dependency cycle")]
    DependencyCycle,

    /// A task cannot reference itself as a dependency.
    #[error("A task cannot depend on itself")]
    DependencySelfReference,

    /// A changed dependency endpoint is not accessible to the caller.
    #[error("Access denied to task dependency endpoint")]
    DependencyAccessDenied,

    /// Generic option deltas cannot write the canonical task dependency graph.
    #[error(
        "DEPENDENCY_OPTION_DELTA_UNSUPPORTED: Use PUT /properties/entities/{{entity_type}}/{{entity_id}}/{{property_id}} with add_ids/remove_ids for task dependencies"
    )]
    DependencyOptionDeltaUnsupported,

    /// Atomic storage admission rejected a blocked task's completion.
    #[error("Task is blocked")]
    TaskCompletionBlocked,

    /// Validation errors (includes property not found) - maps to 400
    #[error("{0}")]
    Validation(String),

    /// Permission denied - maps to 403
    #[error("Access denied")]
    PermissionDenied,

    /// Requested resource not found - maps to 404
    #[error("Property definition not found")]
    NotFound,

    /// Property option not found - maps to 404
    #[error("Property option not found")]
    OptionNotFound,

    /// The option exists under another definition than the one named, one the
    /// caller can see (a promoted tag keeps its id) - maps to 404 like
    /// [`Self::OptionNotFound`], but the option is not gone.
    #[error("Property option not found")]
    OptionInAnotherDefinition,

    /// Entity property not found - maps to 404
    #[error("Entity property not found")]
    EntityPropertyNotFound,

    /// The property is required for the entity type - maps to 403
    #[error("This property is required and cannot be removed from this entity")]
    RequiredProperty,

    /// The owner already has a property with the requested name - maps to 409
    #[error("A property with that name already exists")]
    DuplicateDefinitionName,

    /// An option with the requested value already exists - maps to 409
    #[error("An option with that value already exists")]
    DuplicateOptionValue,

    /// Promoting a personal label would collide with an existing team label -
    /// maps to 409. Carries the team label so the caller can offer to merge
    /// into it instead.
    #[error("A team label with that name already exists")]
    ConflictingTeamLabel(Box<PropertyOption>),

    /// System properties cannot be modified - maps to 403
    #[error("Cannot modify system properties")]
    SystemPropertyNotModifiable,

    /// The name belongs to a built-in property, named here as that property
    /// spells it - maps to 409
    #[error("\"{0}\" is a built-in property, so another property can't use its name")]
    ReservedName(&'static str),

    /// Team scope was requested by a caller with no team - maps to 403
    #[error("You must be on a team to use team-scoped properties")]
    TeamMembershipRequired,

    /// The team definition is owned by another feature's settings - maps to 403
    #[error("This property is managed from its feature's settings and cannot be edited here")]
    ManagedDefinition,

    /// A semantic task action has no selectable target in its catalog.
    #[error("Task status action is unavailable")]
    StatusActionUnavailable,

    /// Repository/database errors - maps to 500
    #[error(transparent)]
    Repo(anyhow::Error),

    /// Permission service is not configured
    #[error("permission service is not configured")]
    PermissionServiceNotConfigured,
}

impl From<anyhow::Error> for PropertiesErr {
    fn from(error: anyhow::Error) -> Self {
        match error.downcast::<Self>() {
            Ok(error) => error,
            Err(error) => Self::Repo(error),
        }
    }
}
