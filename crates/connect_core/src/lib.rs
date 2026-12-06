//! Macro Connect's shared kernel: the domain error, the values and ports
//! that cross contexts, the vendor retry policy, and the route patterns the
//! meter keys on. Every other Connect crate depends on it; it depends on no
//! other Connect crate but the public client's wire types.
#![deny(missing_docs)]

pub mod domain;
#[cfg(feature = "inbound")]
pub mod inbound;
#[cfg(feature = "outbound")]
pub mod outbound;
