#[cfg(test)]
mod test;

use std::{fmt, future::Future};

use serde::Serialize;
use source_items::{audit::Mismatches, backfill::Backfill};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AccessMode {
    ReadOnly,
    ReadWrite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackfillMode {
    DryRun,
    Execute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operation {
    Audit,
    Backfill(BackfillMode),
}

impl Operation {
    pub(crate) fn access_mode(self) -> AccessMode {
        match self {
            Self::Audit | Self::Backfill(BackfillMode::DryRun) => AccessMode::ReadOnly,
            Self::Backfill(BackfillMode::Execute) => AccessMode::ReadWrite,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "command", rename_all = "kebab-case")]
pub(crate) enum Summary {
    Audit {
        missing_or_wrong: i64,
        extra_or_wrong: i64,
        exact: bool,
    },
    Backfill(BackfillSummary),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub(crate) enum BackfillSummary {
    DryRun {
        missing_or_wrong: i64,
        extra_or_wrong: i64,
        exact: bool,
    },
    Execute {
        items: u64,
        readable: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OperationError {
    Audit,
    Preview,
    Backfill,
}

impl fmt::Display for OperationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Audit => f.write_str("could not audit source_items"),
            Self::Preview => f.write_str("could not preview source_items drift"),
            Self::Backfill => f.write_str("could not backfill source_items"),
        }
    }
}

impl std::error::Error for OperationError {}

pub(crate) trait SourceItemsStore: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;

    fn audit(&self) -> impl Future<Output = Result<Mismatches, Self::Error>> + Send;

    fn backfill(&self) -> impl Future<Output = Result<Backfill, Self::Error>> + Send;
}

#[tracing::instrument(name = "source_items.execute", skip_all, fields(operation = ?operation))]
pub(crate) async fn execute<S: SourceItemsStore>(
    store: &S,
    operation: Operation,
) -> Result<Summary, OperationError> {
    match operation {
        Operation::Audit => {
            let mismatches = store.audit().await.map_err(|_| OperationError::Audit)?;
            Ok(Summary::Audit {
                missing_or_wrong: mismatches.missing_or_wrong,
                extra_or_wrong: mismatches.extra_or_wrong,
                exact: mismatches.is_empty(),
            })
        }
        Operation::Backfill(BackfillMode::DryRun) => {
            let mismatches = store.audit().await.map_err(|_| OperationError::Preview)?;
            Ok(Summary::Backfill(BackfillSummary::DryRun {
                missing_or_wrong: mismatches.missing_or_wrong,
                extra_or_wrong: mismatches.extra_or_wrong,
                exact: mismatches.is_empty(),
            }))
        }
        Operation::Backfill(BackfillMode::Execute) => {
            let backfill = store
                .backfill()
                .await
                .map_err(|_| OperationError::Backfill)?;
            Ok(Summary::Backfill(BackfillSummary::Execute {
                items: backfill.items,
                readable: backfill.readable,
            }))
        }
    }
}
