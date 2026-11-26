//! Facade over the split `properties` crates, kept so imports such as
//! `properties::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `properties_core`: the domain: models, ports and services. No I/O.
//! - `properties_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`properties_core`).
pub use properties_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`properties_outbound`).
#[cfg(feature = "outbound")]
pub use properties_outbound as outbound;

pub use properties_core::tag_color;

pub use domain::error::PropertiesErr;
pub use domain::managed::ManagedTeamDefinitions;
pub use domain::model::{
    CRM_TEAM_STAGE_DEFINITION_NAME, EditReceipt, EntityPropertiesKey, EntityPropertyInfo,
    PropertyAccessReceiptExt, PropertyOptionInfo, PropertyTargetKey, ViewReceipt,
    canonical_entity_type,
};

pub use domain::ports::{
    InitiativeAssigneeService, NotificationService, PermissionService, PropertiesRepo,
};

pub use domain::service::{PropertiesService, TeamReceipt};

pub use domain::service_impl::PropertiesServiceImpl;

#[cfg(feature = "outbound")]
pub use outbound::notification_service::NotificationServiceImpl;

#[cfg(feature = "outbound")]
pub use outbound::permission_service::PermissionServiceImpl;

#[cfg(feature = "outbound")]
pub use outbound::properties_pg_repo::PropertiesPgRepo;

pub use tag_color::TagColor;

/// The inbound adapters.
#[cfg(feature = "inbound")]
pub use properties_inbound as inbound;
