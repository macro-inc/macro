#![deny(missing_docs)]
//! Facade over the split `database_sql_runner` crates, kept so imports such as
//! `database_sql_runner::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `database_sql_runner_core`: the domain: models, ports and services. No I/O.
//! - `database_sql_runner_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

use database_sql_runner_core::outcome;
use database_sql_runner_core::service;
/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`database_sql_runner_inbound`).
#[cfg(feature = "inbound")]
pub use database_sql_runner_inbound as inbound;
#[cfg(all(feature = "ai_tools", any(feature = "inbound")))]
pub use database_sql_runner_inbound::toolset;

use database_sql_runner_core::view_only;

pub use database_sql_runner_core::view_rows;

pub use outcome::{ResultColumn, ResultSet, SqlOutcome, SqlStatement};

pub use service::{ChartColumns, DatabasesSql, SqlError, SqlRequest};

pub use view_only::ViewOnlyAccess;
