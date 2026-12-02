#![deny(missing_docs)]
// The end-to-end test's future, over the real databases service, is deep.
#![cfg_attr(test, recursion_limit = "256")]
//! Part of `database_syncs`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Driven adapters: Postgres for syncs, the databases service for their
//! tables, the call import for Granola meetings, and team rosters.

pub mod databases_tables;
pub mod granola_meetings;
pub mod pg_syncs_repo;
pub mod team_directory;
mod trace_context;

pub mod wiring;
