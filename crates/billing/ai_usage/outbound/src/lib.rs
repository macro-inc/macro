#![deny(missing_docs)]
//! Part of `ai_usage`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters.

/// The Postgres usage recorder and journal.
pub mod composition;
/// Startup flags read from the process environment.
pub mod config;
pub mod pg_financial_usage_repo;
pub mod pg_tracking_repo;
pub mod pg_usage_repo;
pub mod usage_changes;

pub use pg_financial_usage_repo::PgFinancialUsageRepo;
pub use pg_usage_repo::PgUsageRepo;
