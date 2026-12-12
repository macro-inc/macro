#![deny(missing_docs)]
//! The typed write surface of Macro databases: ops, the cast rule, views and
//! position keys, shared by the SQL engine, the HTTP API and the domain.

pub mod cast;
mod date_range;
pub mod formula;
mod ids;
mod ops;
pub mod position;
pub mod property;
pub mod views;

pub use date_range::DateRange;
pub use formula::{Formula, FormulaType, Operator};
pub use ids::{
    ChangeId, ColumnId, DatabaseId, OptionId, PropertyId, QueryId, RowId, TableId, TableVersion,
    ViewId,
};
pub use ops::{
    CellValue, CellWrite, ColumnChange, ColumnKind, ColumnResult, DatabaseOp, EntityKind,
    EntityPropertyTarget, EntityRef, NewColumn, NewOption, OpResult, OptionRef, RowChange,
    RowChanges, RowsChange, RowsResult, TableChange, TableResult, TakenId, VersionedTable,
    ViewChange, ViewResult,
};

/// Longest SQL statement, run or saved, anywhere a statement is accepted.
pub const MAX_STATEMENT_LENGTH: usize = 256 * 1024;

/// Longest accepted select-option label.
pub const MAX_OPTION_LABEL_LEN: usize = 200;
