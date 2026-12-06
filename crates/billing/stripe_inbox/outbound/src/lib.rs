#![deny(missing_docs)]
//! Part of `stripe_inbox`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Postgres storage, the Postgres wake-up listener, and Stripe reads.

pub mod pg;
pub mod pg_wake;
pub mod sdk;
pub mod stripe_api;
