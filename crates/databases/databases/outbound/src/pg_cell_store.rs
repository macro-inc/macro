//! Cells as entity properties through the properties crate's adapter; a batch
//! shares one transaction across the schema, row identities, cells and
//! options.

mod core;
mod derive;
mod duplicate;
mod provisioning;
mod required;
mod transfer;

include!("pg_cell_store_body.rs");
