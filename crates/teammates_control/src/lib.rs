#![deny(missing_docs)]

//! The teammates control plane: one typed command, [`domain::AdminCommand`],
//! for everything an operator changes about agent teammates' infrastructure,
//! served by agent_harness_service at `POST /internal/admin` and sent by
//! `teammates_admin`. Each area's command and handler belong to the crate
//! that owns the area; this crate holds the root type, the dispatch, its
//! span and the route.

pub mod domain;
#[cfg(feature = "inbound")]
pub mod inbound;
#[cfg(feature = "outbound")]
pub mod outbound;
pub mod wire;
