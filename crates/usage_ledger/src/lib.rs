#![deny(missing_docs)]
//! One ledger for metered use that is not a model call, starting with a
//! teammate's computer time and mail.
//!
//! - A producer records each use (`UsageLedger::record`) under its own
//!   idempotency key; repeating the key records nothing new.
//! - Each event is priced once, when recorded, from the `usage_price` row in
//!   effect at its `occurred_at` (the team's own, else the list price), in
//!   integer micro-dollars, and never changed afterwards. A wrong price is
//!   fixed going forward by a new price row.
//! - Each SKU names the bill that pays for it (`Pool`); an event is billable
//!   only when its price is set and its SKU resellable.
//! - The event's hour is summed into `usage_rollup_hour` in the same
//!   transaction, from the first event, so the readers to come (month to
//!   date, the Costs tab, spending limits) scan hours, not events, and need
//!   no backfill.
//!
//! # Architecture
//!
//! - **domain**: the models and ports.
//! - **outbound**: the Postgres ledger (feature `outbound`).

pub mod domain;

#[cfg(feature = "outbound")]
pub mod outbound;
