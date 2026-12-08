//! Email labels: the label catalog, which labels each message carries, and
//! the Gmail label writes Macro has staged but Gmail has not confirmed. The
//! rules here run over statement-sized ports; `email_labels_outbound`
//! implements them on Postgres, on a connection or transaction the caller
//! owns, so a caller's label writes commit or roll back with its other writes.

#![deny(missing_docs)]

/// Label reads that run on their own connection.
pub mod reads;
/// Which of Gmail's labels a write of a stored message's labels keeps.
pub mod resync;
/// Gmail label-write rules and label relation and catalog writes.
pub mod state;
/// Label statements on a caller-owned connection or transaction.
pub mod statements;
