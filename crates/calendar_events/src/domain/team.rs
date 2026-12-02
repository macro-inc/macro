//! Source-scoped, read-only team calendar sharing.

/// Source-certified meeting facts for team CRM activity.
pub mod crm;

mod models;
mod ports;
mod service;

pub use models::*;
pub use ports::*;
pub use service::{CalendarTeamServiceImpl, TeamCalendarError};
