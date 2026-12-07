//! I/O adapters for `connector_core::ports::outbound`: reqwest transport,
//! Postgres repositories, the vault on `macro_kms`, Secrets Manager, Macro user
//! tokens, signed webhooks.
pub use connector_core as core;

pub mod seal;

// Keys, secrets, tokens and system.
pub mod secrets;
pub mod system;
pub mod tokens;
pub mod vault;

// Postgres repositories and webhook events.
pub mod events;
pub mod postgres;

// The reqwest transport.
pub mod transport;
