#![deny(missing_docs)]
//! SQL over Macro databases for authenticated HTTP clients and agents: the `database_sql_engine` engine run over
//! Soup, contacts and the databases service's ops, as the viewer.

mod catalog;

mod ops_sink;

mod outcome;

mod row_source;

mod service;

/// Fakes of the ports this crate drives, and a shared fixture, for tests.
#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
pub mod test_support;

mod view_only;

pub mod view_rows;

pub use outcome::{ResultColumn, ResultSet, SavedQueryResult, SqlOutcome, SqlStatement};
pub use row_source::RowPropertyHydrator;
pub use service::{ChartColumns, DatabasesSql, SqlError, SqlRequest};
pub use view_only::ViewOnlyAccess;
