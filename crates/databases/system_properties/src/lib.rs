//! Facade over the split `system_properties` crates, kept so imports such as
//! `system_properties::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `system_properties_core`: the domain: models, ports and services. No I/O.
//! - `system_properties_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Domain layer containing models, ports, and services.
pub use system_properties_core as domain;

/// Outbound adapters for database implementations.
pub use system_properties_outbound as outbound;

/// The Time logged total on a task, written inside the time tracking repository's transactions.
pub use system_properties_outbound::time_logged;

// Re-export commonly used types for convenience
pub use domain::model::PropertyRow;

pub use domain::model::{
    CrmRecordLink, EffortOption, EmailAttachmentInput, EmailAttachmentProperty, PriorityOption,
    SourceEntity, StageOption, StatusOption, SystemPropertyError, SystemPropertyKey,
};

pub use domain::port::SystemPropertiesRepository;

pub use system_properties_core::CRM_TEAM_STAGE_DEFINITION_NAME;

pub use domain::service::{SystemPropertiesService, SystemPropertiesServiceImpl};

pub use outbound::pgpool::PgSystemPropertiesRepository;
