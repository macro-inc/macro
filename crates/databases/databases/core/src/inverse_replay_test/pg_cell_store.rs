//! Cells as entity properties through the properties crate's adapter; a batch
//! shares one transaction across the schema, row identities, cells and
//! options.

#[path = "../../../outbound/src/pg_cell_store/core.rs"]
mod core;
#[path = "../../../outbound/src/pg_cell_store/derive.rs"]
mod derive;
#[path = "../../../outbound/src/pg_cell_store/duplicate.rs"]
mod duplicate;
#[path = "../../../outbound/src/pg_cell_store/provisioning.rs"]
mod provisioning;
#[path = "../../../outbound/src/pg_cell_store/required.rs"]
mod required;
#[path = "../../../outbound/src/pg_cell_store/transfer.rs"]
mod transfer;

include!("../../../outbound/src/pg_cell_store_body.rs");
