#![deny(missing_docs)]
//! The Stripe event inbox: the webhook stores each verified event, and
//! per-consumer cursors apply them in order per customer, with retries and
//! dead-lettering, while a daily audit compares Stripe with what Macro
//! holds. See `docs/architecture/stripe-event-inbox.md`.
//!
//! The inbox's types, translation, ports and services.

pub mod audit;
pub mod customers;
pub mod model;
pub mod ports;
pub mod service;
pub mod translate;

pub mod telemetry;
