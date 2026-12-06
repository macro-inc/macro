#![deny(missing_docs)]
//! Part of `teammate_billing`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters.

pub mod pg_credit_pauses;
pub mod pg_wake_ledger;
