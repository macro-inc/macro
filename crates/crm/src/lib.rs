#![deny(missing_docs)]
// A company merge's commit, spawned by its tests, folds each group's people
// merge and moves pipeline cells through the databases service: its future
// is deep.
#![cfg_attr(test, recursion_limit = "256")]
//! CRM hexagonal architecture crate.
//!
//! Encapsulates CRM-style records (external organizations, their domains and
//! contacts) tracked by a team, using a ports-and-adapters pattern.
//!
//! # Architecture
//!
//! - **domain**: Contains domain models, ports (traits), and the service implementation
//! - **inbound**: Contains adapters for incoming requests (Axum handlers, Kafka)
//! - **outbound**: Contains adapters for external dependencies (PostgreSQL)

/// The domain module contains the domain logic for CRM
pub mod domain;

/// The inbound module contains the inbound adapters for CRM
#[cfg(any(
    feature = "inbound",
    feature = "ai_tools",
    feature = "call_link",
    all(test, feature = "axum")
))]
pub mod inbound;

/// The outbound module contains the outbound adapters for CRM
#[cfg(any(
    feature = "outbound",
    feature = "search",
    feature = "lookup",
    feature = "email_discovery",
    feature = "call_link",
    feature = "trash_purge"
))]
pub mod outbound;
