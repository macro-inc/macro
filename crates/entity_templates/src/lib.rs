//! Shared policy, field configuration, and calendar rules for Macro entity templates.
#![deny(missing_docs)]

pub mod configuration;
pub mod dates;
pub mod policy;

/// Maximum number of Unicode characters in a task or project template name.
pub const MAX_NAME_CHARACTERS: usize = 120;
