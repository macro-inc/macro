#![deny(missing_docs)]
//! One ledger for metered use that is not a model call, starting with a
//! teammate's mail calls.
//!
//! - A producer records each use (`UsageLedger::record`) under its own
//!   idempotency key; repeating the key records nothing new.
//! - Each event is priced once, when recorded, from the price in effect at
//!   its `occurred_at` (the team's own, else the list price), in integer
//!   micro-dollars, and never changed afterwards. A wrong price is fixed
//!   going forward by a new price.
//! - Each SKU names the bill that pays for it (`Pool`), fixed on the event
//!   when it is recorded; an event is billable only when its price is set,
//!   its SKU resellable and its pool not `Absorbed` ([`models::billable`]).
//!
//! Domain layer: the models and ports. The Postgres ledger is
//! `usage_ledger_outbound`.

pub mod models;
pub mod ports;
