//! Postgres repository for databases, tables, columns and row identities;
//! cells are entity properties, written through the properties adapter.

mod creation;
mod folders;
/// The change journal's statements, shared with the cell store's batches.
pub(crate) mod journal;
/// Row identity statements, shared with the cell store's batches.
pub(crate) mod rows;
mod saved_queries;
/// Schema statements of the cell store's batches.
pub(crate) mod schema;
mod sharing;
mod stored;
#[cfg(test)]
mod test;
/// View and card-place statements, shared with the cell store's batches.
pub(crate) mod views;

include!("pg_databases_repo_body.rs");
