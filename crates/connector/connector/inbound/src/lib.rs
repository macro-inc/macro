//! Transport adapters that drive the core: the axum edge (private API, proxy
//! route, hosted connect pages, OAuth callback) and the housekeeping trigger.
//! Built in phase 1 against `connector_core::ports::inbound`.
pub use connector_core as core;
