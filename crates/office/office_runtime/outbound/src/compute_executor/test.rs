use std::sync::{Arc, Barrier};
use std::time::Duration;

use office_runtime_core::{OfficeComputeExecutorPort, OfficeRuntimeError};

use super::TokioBlockingComputeExecutor;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn runs_work_off_async_worker_and_enforces_concurrency_limit() {
    let executor = TokioBlockingComputeExecutor::new(1, Duration::from_millis(50));

    let value = executor
        .run_blocking(|| Ok(42_u32))
        .await
        .expect("blocking task succeeds");
    assert_eq!(value, 42);
    assert_eq!(executor.available_permits(), 1);

    // Occupy the single permit using a real synchronization barrier (no sleeps).
    let entered = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    let entered_worker = Arc::clone(&entered);
    let release_worker = Arc::clone(&release);

    let exec_clone = executor.clone();
    let holder = tokio::spawn(async move {
        exec_clone
            .run_blocking(move || {
                entered_worker.wait();
                release_worker.wait();
                Ok(())
            })
            .await
    });

    // Wait until the first task actually holds the permit on the blocking pool.
    tokio::task::spawn_blocking(move || entered.wait())
        .await
        .expect("join entered");
    assert_eq!(executor.available_permits(), 0);

    // Second concurrent call times out waiting for a permit -> ConflictBusy.
    let err = executor
        .run_blocking(|| Ok(()))
        .await
        .expect_err("saturated executor must fail with ConflictBusy");
    assert!(matches!(err, OfficeRuntimeError::ConflictBusy));

    // Release the holder and verify permit is restored.
    tokio::task::spawn_blocking(move || release.wait())
        .await
        .expect("join release");
    holder.await.expect("holder join").expect("holder ok");
    assert_eq!(executor.available_permits(), 1);
}
