#![deny(missing_docs)]
//! The connector catalog's composition: the one crate that names the
//! sources (`crates/integrations/sources`). It builds the services in
//! `integrations_core` over every source a process is configured for, keeps
//! the catalog tables in Postgres, and has the services' fake for tests.

/// Builds the services from configuration: the only constructor of the adapters.
pub mod composition;
/// What the composition is built from, read from the environment.
pub mod config;
/// A fake of the services over in-memory sources, for tests (feature `test-fakes`).
#[cfg(any(test, feature = "test-fakes"))]
pub mod fake;
/// The catalog tables in Postgres: the cached store and the one writer.
pub mod store;
