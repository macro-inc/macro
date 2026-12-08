use std::{
    fmt,
    sync::atomic::{AtomicUsize, Ordering},
};

use super::*;

#[derive(Debug)]
struct FakeError(&'static str);

impl fmt::Display for FakeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for FakeError {}

struct FakeStore {
    audit_result: Result<Mismatches, &'static str>,
    backfill_result: Result<Backfill, &'static str>,
    audit_calls: AtomicUsize,
    backfill_calls: AtomicUsize,
}

impl FakeStore {
    fn new(
        audit_result: Result<Mismatches, &'static str>,
        backfill_result: Result<Backfill, &'static str>,
    ) -> Self {
        Self {
            audit_result,
            backfill_result,
            audit_calls: AtomicUsize::new(0),
            backfill_calls: AtomicUsize::new(0),
        }
    }
}

impl SourceItemsStore for FakeStore {
    type Error = FakeError;

    async fn audit(&self) -> Result<Mismatches, Self::Error> {
        self.audit_calls.fetch_add(1, Ordering::SeqCst);
        self.audit_result.map_err(FakeError)
    }

    async fn backfill(&self) -> Result<Backfill, Self::Error> {
        self.backfill_calls.fetch_add(1, Ordering::SeqCst);
        self.backfill_result.map_err(FakeError)
    }
}

#[test]
fn read_only_access_applies_to_audit_and_dry_run_backfill() {
    assert_eq!(Operation::Audit.access_mode(), AccessMode::ReadOnly);
    assert_eq!(
        Operation::Backfill(BackfillMode::DryRun).access_mode(),
        AccessMode::ReadOnly
    );
    assert_eq!(
        Operation::Backfill(BackfillMode::Execute).access_mode(),
        AccessMode::ReadWrite
    );
}

#[tokio::test]
async fn audit_dispatches_read_only_and_reports_exactness() {
    let exact_store = FakeStore::new(
        Ok(Mismatches {
            missing_or_wrong: 0,
            extra_or_wrong: 0,
        }),
        Err("backfill must not be called"),
    );
    let summary = execute(&exact_store, Operation::Audit)
        .await
        .expect("exact audit");
    assert_eq!(
        summary,
        Summary::Audit {
            missing_or_wrong: 0,
            extra_or_wrong: 0,
            exact: true,
        }
    );
    assert_eq!(exact_store.audit_calls.load(Ordering::SeqCst), 1);
    assert_eq!(exact_store.backfill_calls.load(Ordering::SeqCst), 0);

    let drifted_store = FakeStore::new(
        Ok(Mismatches {
            missing_or_wrong: 4,
            extra_or_wrong: 2,
        }),
        Err("backfill must not be called"),
    );
    let summary = execute(&drifted_store, Operation::Audit)
        .await
        .expect("drifted audit");
    assert_eq!(
        summary,
        Summary::Audit {
            missing_or_wrong: 4,
            extra_or_wrong: 2,
            exact: false,
        }
    );
    assert_eq!(drifted_store.audit_calls.load(Ordering::SeqCst), 1);
    assert_eq!(drifted_store.backfill_calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn dry_run_backfill_previews_drift_without_calling_backfill() {
    let store = FakeStore::new(
        Ok(Mismatches {
            missing_or_wrong: 7,
            extra_or_wrong: 1,
        }),
        Err("backfill must not be called in dry-run"),
    );
    let summary = execute(&store, Operation::Backfill(BackfillMode::DryRun))
        .await
        .expect("dry-run preview");
    assert_eq!(
        summary,
        Summary::Backfill(BackfillSummary::DryRun {
            missing_or_wrong: 7,
            extra_or_wrong: 1,
            exact: false,
        })
    );
    assert_eq!(store.audit_calls.load(Ordering::SeqCst), 1);
    assert_eq!(store.backfill_calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn execute_backfill_dispatches_mutating_port_and_reports_readability() {
    let store = FakeStore::new(
        Err("audit must not be called during execute"),
        Ok(Backfill {
            items: 512,
            readable: true,
        }),
    );
    let summary = execute(&store, Operation::Backfill(BackfillMode::Execute))
        .await
        .expect("backfill execute");
    assert_eq!(
        summary,
        Summary::Backfill(BackfillSummary::Execute {
            items: 512,
            readable: true,
        })
    );
    assert_eq!(store.audit_calls.load(Ordering::SeqCst), 0);
    assert_eq!(store.backfill_calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn store_errors_map_without_leaking_backend_details() {
    let store = FakeStore::new(
        Err("sensitive-db-row-value"),
        Err("sensitive-password-in-error"),
    );
    let audit_err = execute(&store, Operation::Audit)
        .await
        .expect_err("audit failure");
    assert_eq!(audit_err, OperationError::Audit);
    assert!(!audit_err.to_string().contains("sensitive"));

    let preview_err = execute(&store, Operation::Backfill(BackfillMode::DryRun))
        .await
        .expect_err("preview failure");
    assert_eq!(preview_err, OperationError::Preview);
    assert!(!preview_err.to_string().contains("sensitive"));

    let backfill_err = execute(&store, Operation::Backfill(BackfillMode::Execute))
        .await
        .expect_err("backfill failure");
    assert_eq!(backfill_err, OperationError::Backfill);
    assert!(!backfill_err.to_string().contains("sensitive"));
}
