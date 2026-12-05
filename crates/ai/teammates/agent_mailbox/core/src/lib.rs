#![deny(missing_docs)]
//! Agent mailboxes: an email inbox and address of its own for each agent
//! teammate, which the agent reads, sends and replies from through tools
//! restricted to that inbox.
//!
//! Mail is hosted by a provider behind a provider-neutral port
//! ([`ports::MailProvider`]), called with one server-side credential.
//! Mail arriving wakes the agent through [`arrivals`]: the provider's
//! signed webhook, a screen in code, an outbox, `mail.received`, and a wake.
//!
//! # Architecture
//!
//! - **domain**: models, ports, and the service.
//! - **inbound**: the Axum routes (feature `inbound`).
//! - **outbound**: Postgres and provider adapters (feature `outbound`).
//!
//! Models, ports, and the agent mailbox service.

pub mod admin;
pub mod arrivals;
pub mod expectations;
pub mod models;
pub mod ports;
pub mod service;
pub mod snapshots;
pub mod trace_context;
#[cfg(feature = "wire")]
pub mod wire;
