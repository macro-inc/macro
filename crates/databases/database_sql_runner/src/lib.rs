#![deny(missing_docs)]
//! The `database_sql_runner` family: re-exports its layer as `inbound`. Depend
//! on a layer crate directly when you need only one:
//! - `database_sql_runner_core`: the domain: models, ports and services. No I/O.
//! - `database_sql_runner_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`database_sql_runner_inbound`).
#[cfg(feature = "inbound")]
pub use database_sql_runner_inbound as inbound;
#[cfg(feature = "ai_tools")]
pub use database_sql_runner_inbound::toolset;

pub use database_sql_runner_core::view_rows;

pub use database_sql_runner_core::{
    ChartColumns, DatabasesSql, ResultColumn, ResultSet, SqlError, SqlOutcome, SqlRequest,
    SqlStatement, ViewOnlyAccess,
};
