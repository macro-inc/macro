#![deny(missing_docs)]
//! Part of `imap_engine`, the link-scoped IMAP and SMTP engine: mailbox policy,
//! identities, contracts, durable operations and the typed inbound ports
//! (`inbound_ports`) that hosts call in process.
pub mod account_settings;
pub mod adaptive_idle;
pub mod bounce;
pub mod discovery;
pub mod fingerprint;
pub mod folder_health;
pub mod ids;
pub mod inbound_ports;
pub mod models;
pub mod ports;
pub mod server_features;
pub mod service;
pub mod sync_core;
