#![deny(missing_docs)]
//! Billing agent teammates on Macro's native time tracking.
//!
//! - The Anthropic gateway stamps each of a teammate's model calls on its
//!   wake, by the server's clock; the runtime marks the wake finished.
//! - A worker settles ended wakes into segments: the wall-clock union of the
//!   teammate's wakes, a job's span on its task and a reply's leftover on the
//!   teammate's standing task, never one stretch twice.
//! - Each segment becomes a runtime time entry through `time_tracking`'s
//!   `RuntimeTimeLog`, which nobody can change afterwards.
//!
//! # Architecture
//!
//! - **domain**: wakes and segments, the settling rule, ports and the service.
//! - **outbound**: the Postgres wake ledger (feature `outbound`).
//!
//! The HTTP routes and the gateway hook live in `agent_harness_service`,
//! which authenticates teammates by their own API key.

pub mod domain;

#[cfg(feature = "outbound")]
pub mod outbound;
