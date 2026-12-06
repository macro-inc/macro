#![deny(missing_docs)]
//! Agent mailboxes: an email inbox and address of its own for each agent
//! teammate, which the agent reads, sends and replies from through tools
//! restricted to that inbox.
//!
//! Mail is hosted by a provider behind a provider-neutral port
//! ([`domain::ports::MailProvider`]), called with one server-side credential.
//! Mail arriving wakes the agent through [`domain::arrivals`]: the provider's
//! signed webhook, a screen in code, and the agent's `mail.received` teammate
//! event (with its computer's wake) in the transaction that records it; an
//! outbox then publishes the Kafka `mail.received`.
//!
//! # Architecture
//!
//! - **domain**: models, ports, and the service.
//! - **inbound**: the Axum routes (feature `inbound`).
//! - **outbound**: Postgres and provider adapters (feature `outbound`).

pub mod domain;
#[cfg(feature = "inbound")]
pub mod inbound;
#[cfg(feature = "outbound")]
pub mod outbound;
mod trace_context;
#[cfg(feature = "wire")]
pub mod wire;
