//! Domain models for system properties.

mod constants;
mod error;
mod inbound;
mod repository;
mod task_status_write;

pub use constants::{EffortOption, PriorityOption, StageOption, StatusOption, SystemPropertyKey};
pub use error::SystemPropertyError;
pub use inbound::{CrmRecordLink, EmailAttachmentInput, EmailAttachmentProperty, SourceEntity};
pub use repository::PropertyRow;
pub(crate) use task_status_write::validate_task_status_copy_value;
