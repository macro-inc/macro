//! Domain models for system properties.

mod constants;
mod error;
mod inbound;
mod repository;

pub use constants::{EffortOption, PriorityOption, StageOption, StatusOption, SystemPropertyKey};
pub use error::SystemPropertyError;
pub use inbound::{CrmRecordLink, EmailAttachmentInput, EmailAttachmentProperty, SourceEntity};
pub use repository::{EmailSourceTask, PropertyRow};
