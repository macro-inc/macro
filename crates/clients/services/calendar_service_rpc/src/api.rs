//! The internal API's own types: what callers send and get back. Events and
//! bookings carry private meeting content and user ids carry email addresses,
//! so none of these is ever logged.
//!
//! These types mirror `calendar_events_core`'s and `calendar_scheduling_core`'s,
//! which this crate (a client) may not depend on: `calendar_service` converts
//! its domain values to them, and each caller to its own.

mod mutations;
mod scheduling;

pub use macro_user_id::user_id::MacroUserIdStr;
pub use mutations::*;
pub use scheduling::*;
