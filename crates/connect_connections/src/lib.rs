//! Macro Connect's connections: the catalog, connect sessions, vendor OAuth
//! and its callbacks, encrypted grants and their refresh, a customer's
//! connections and users, and the connect funnel.

#![deny(missing_docs)]

pub mod domain;
#[cfg(feature = "inbound")]
pub mod inbound;
#[cfg(feature = "outbound")]
pub mod outbound;
#[cfg(feature = "test-support")]
pub mod test_support;
