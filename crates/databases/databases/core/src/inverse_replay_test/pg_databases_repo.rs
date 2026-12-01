//! Postgres repository for databases, tables, columns and row identities;
//! cells are entity properties, written through the properties adapter.

/// The change journal's statements, shared with the cell store's batches.
#[path = "../../../outbound/src/pg_databases_repo/creation.rs"]
mod creation;
#[path = "../../../outbound/src/pg_databases_repo/move_database.rs"]
mod folders;
#[path = "../../../outbound/src/pg_databases_repo/journal.rs"]
pub(crate) mod journal;
#[path = "../../../outbound/src/pg_databases_repo/references.rs"]
mod references;
/// Row identity statements, shared with the cell store's batches.
#[path = "../../../outbound/src/pg_databases_repo/rows.rs"]
pub(crate) mod rows;
#[path = "../../../outbound/src/pg_databases_repo/saved_queries.rs"]
mod saved_queries;
/// Schema statements of the cell store's batches.
#[path = "../../../outbound/src/pg_databases_repo/schema.rs"]
pub(crate) mod schema;
#[path = "../../../outbound/src/pg_databases_repo/sharing.rs"]
mod sharing;
#[path = "../../../outbound/src/pg_databases_repo/stored_body.rs"]
mod stored;
/// View and card-place statements, shared with the cell store's batches.
#[path = "../../../outbound/src/pg_databases_repo/views_body.rs"]
pub(crate) mod views;

include!("../../../outbound/src/pg_databases_repo_body.rs");
