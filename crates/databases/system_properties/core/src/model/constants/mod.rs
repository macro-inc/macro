//! Domain constants - enums and constants used by the service layer.

mod options;
mod system_property_key;

pub use options::{EffortOption, PriorityOption, StageOption, StatusCategory, StatusOption};
pub use system_property_key::SystemPropertyKey;
