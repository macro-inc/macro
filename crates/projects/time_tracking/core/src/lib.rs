#![deny(missing_docs)]
//! Time tracking: the time people log on tasks, typed or with a running timer,
//! and each task's Time logged, following the hexagonal architecture pattern.
//!
//! - An entry is a day and a length in whole minutes, by one person on one
//!   task. Its day is the one the person chose, never derived on read.
//! - A person has at most one running timer; stopping it saves an entry under
//!   the timer's id, so a stop sent twice saves one entry.
//! - The task's Time logged system property is the sum of its entries,
//!   rewritten in each entry write's transaction under the task's lock.
//!
//! # Architecture
//!
//! - **domain**: models, ports, events, the activity mapping and the service
//!   (permission rules, timer semantics, the over-limit refusal).
//! - **inbound**: the Axum HTTP router (feature `inbound`), the AI tools
//!   (feature `toolset`) and the `macro.properties` consumer that releases a
//!   closed task's planned sessions (feature `consumer`).
//! - **outbound**: Postgres storage, the event broker publisher, the
//!   connection gateway hint to the person's open sessions and the rollout
//!   gate (feature `outbound`).
//!
//! Domain layer: models, ports, events, activity, the service, planned
//! sessions, and reports over logged time.

pub mod activity;
pub mod events;
pub mod models;
pub mod planned;
pub mod ports;
pub mod report;
pub mod report_service;
pub mod service;

/// Hand-written doubles of the domain's ports, for the family's tests.
#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
#[allow(missing_docs)]
pub mod test_support;
