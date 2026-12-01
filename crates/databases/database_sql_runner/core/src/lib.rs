#![deny(missing_docs)]
//! SQL over Macro databases for authenticated HTTP clients and agents: the `database_sql_engine` engine run over
//! Soup, contacts and the databases service's ops, as the viewer.

mod catalog;

mod ops_sink;

mod outcome;

mod row_source;

mod service;

#[cfg(test)]
mod test_support;

mod view_only;

pub mod view_rows;
