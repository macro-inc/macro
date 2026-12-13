//! Property models, ports and domain services.
//!
//! `ports` and `service` define the domain contracts; `service_impl` owns
//! property policy and post-commit orchestration. The storage and notification
//! adapters live in `properties_outbound`, and HTTP and AI adapters live in
//! `properties_inbound`. `tag_color::TagColor` is the shared canonical enum.

/// Event-to-activity mappings for this domain.
pub mod activity;
pub mod error;
pub mod events;
pub mod managed;
pub mod metadata;
pub mod model;
pub mod ports;
pub mod service;
pub mod service_impl;
pub mod status_options;
pub mod status_repoints;
pub mod task_dependency_state;
pub mod task_settings;
#[cfg(test)]
mod test;

/// Atomic schema composition for database-owned definitions.
pub mod database_definition_writer;

/// Atomic cell writes for database rows, and the transaction they share.
pub mod database_cell_writer;

/// Atomic option writes for database select and tag properties.
pub mod database_option_writer;

pub mod tag_color;

pub use crate::error::PropertiesErr;

pub use crate::model::{
    EditReceipt, EntityPropertiesKey, EntityPropertyInfo, PropertyAccessReceiptExt,
    PropertyOptionInfo, PropertyTargetKey, ViewReceipt, canonical_entity_type,
};

pub use crate::ports::{
    AgentAssignees, AssigneeAgent, InitiativeAssigneeService, NotificationService,
    PermissionService, PropertiesRepo,
};

pub use crate::service::{PropertiesService, TeamReceipt};

pub use crate::service_impl::{
    PropertiesServiceImpl, is_company_deal_property, is_property_applicable_to,
};

pub use tag_color::TagColor;
