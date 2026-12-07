//! I/O adapters for `connector_core::ports::outbound`: reqwest transport,
//! Postgres repositories, the vault on `macro_kms`, Secrets Manager, Macro user
//! tokens, signed webhooks.
pub use connector_core as core;

pub mod seal;

// Postgres repositories and webhook events.
pub mod events;
pub mod postgres;
