//! Bounded `tokio::task::spawn_blocking` executor for CPU-intensive Office engine operations.

use std::sync::Arc;
use std::time::Duration;

use office_runtime_core::{OfficeComputeExecutorPort, OfficeRuntimeError};
use tokio::sync::Semaphore;

/// Default maximum concurrent CPU-heavy Office engine builds/imports/edits per service process.
pub const DEFAULT_MAX_CONCURRENT_COMPUTE: usize = 4;

/// Default wait timeout before returning [`OfficeRuntimeError::ConflictBusy`] (HTTP 409 +
/// `Retry-After`) when all compute permits are saturated.
pub const DEFAULT_COMPUTE_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(20);

/// Production [`OfficeComputeExecutorPort`] offloading synchronous ZIP/XML/Loro engine work
/// onto `tokio::task::spawn_blocking` bounded by a concurrency [`Semaphore`].
///
/// The acquired semaphore permit is moved into the blocking task so it remains held until the
/// CPU work completes, even if the outer HTTP request future is dropped.
#[derive(Clone, Debug)]
pub struct TokioBlockingComputeExecutor {
    semaphore: Arc<Semaphore>,
    acquire_timeout: Duration,
}

impl Default for TokioBlockingComputeExecutor {
    fn default() -> Self {
        Self::new(
            DEFAULT_MAX_CONCURRENT_COMPUTE,
            DEFAULT_COMPUTE_ACQUIRE_TIMEOUT,
        )
    }
}

impl TokioBlockingComputeExecutor {
    /// Creates an executor permitting up to `max_concurrent` parallel blocking tasks (clamped to
    /// at least `1`) and waiting at most `acquire_timeout` for a permit.
    pub fn new(max_concurrent: usize, acquire_timeout: Duration) -> Self {
        Self {
            semaphore: Arc::new(Semaphore::new(max_concurrent.max(1))),
            acquire_timeout,
        }
    }

    /// Returns the number of currently available compute permits.
    pub fn available_permits(&self) -> usize {
        self.semaphore.available_permits()
    }
}

impl OfficeComputeExecutorPort for TokioBlockingComputeExecutor {
    async fn run_blocking<T, F>(&self, work: F) -> Result<T, OfficeRuntimeError>
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T, OfficeRuntimeError> + Send + 'static,
    {
        let permit = tokio::time::timeout(
            self.acquire_timeout,
            Arc::clone(&self.semaphore).acquire_owned(),
        )
        .await
        .map_err(|_| {
            tracing::warn!("office compute executor saturated; returning ConflictBusy");
            OfficeRuntimeError::ConflictBusy
        })?
        .map_err(|_| {
            OfficeRuntimeError::Backend("office compute semaphore unexpectedly closed".to_owned())
        })?;

        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work()
        })
        .await
        .map_err(|err| {
            OfficeRuntimeError::Backend(format!("office compute blocking task failed: {err}"))
        })?
    }
}

#[cfg(test)]
mod test;
