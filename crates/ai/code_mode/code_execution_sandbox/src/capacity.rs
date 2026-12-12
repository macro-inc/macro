//! [`Capacity`]: one host's admission, as an [`ExecutionEnvironment`]
//! decorator. Runs past the cap are refused as busy at once (the caller
//! retries another host); checks wait in a short queue, then are refused.

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use async_trait::async_trait;
use code_execution_environment_core::{
    CheckError, CheckReport, CheckRequest, ExecutionEnvironment, Frame, Frames, RunRequest,
    StartError,
};
use futures::Stream;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio_util::sync::CancellationToken;

/// Most runs one host takes at once (sized for c7i.2xlarge); fewer when
/// its memory can't hold them ([`max_runs`]).
pub const MAX_RUNS: usize = 32;
/// The memory cap of one run's sandbox (`launcher::limits`).
pub const RUN_MEMORY: u64 = 512 << 20;

/// Runs to admit when the sandboxes' aggregate `memory.max` is
/// `sandbox_memory` (`None`: no cap): as many as fit at [`RUN_MEMORY`]
/// each, at least one, at most [`MAX_RUNS`]. Admitting more would let the
/// kernel OOM-kill one run for its neighbours' memory and report it as that
/// run's own limit. Checks and the warm pool aren't counted, so with every
/// one at its limit that can still happen.
pub fn max_runs(sandbox_memory: Option<u64>) -> usize {
    sandbox_memory.map_or(MAX_RUNS, |memory| {
        usize::try_from(memory / RUN_MEMORY)
            .unwrap_or(MAX_RUNS)
            .clamp(1, MAX_RUNS)
    })
}
/// Checks running at once; each is a type checker in its own sandbox.
pub const CHECK_CONCURRENCY: usize = 4;
/// Checks waiting for a slot; one more is refused as busy.
pub const CHECK_QUEUE: usize = 48;

/// Caps the runs and checks `inner` takes.
pub struct Capacity {
    inner: Arc<dyn ExecutionEnvironment>,
    runs: Arc<Semaphore>,
    checks_admitted: Arc<Semaphore>,
    checks_running: Arc<Semaphore>,
}

impl Capacity {
    /// `inner` behind `max_runs` runs and `check_concurrency` checks with
    /// `check_queue` more waiting.
    pub fn new(
        inner: Arc<dyn ExecutionEnvironment>,
        max_runs: usize,
        check_concurrency: usize,
        check_queue: usize,
    ) -> Self {
        Self {
            inner,
            runs: Arc::new(Semaphore::new(max_runs)),
            checks_admitted: Arc::new(Semaphore::new(check_concurrency + check_queue)),
            checks_running: Arc::new(Semaphore::new(check_concurrency)),
        }
    }

    /// Runs in progress now.
    pub fn runs_in_progress(&self, max_runs: usize) -> usize {
        max_runs.saturating_sub(self.runs.available_permits())
    }
}

/// A run's frames, holding its run slot until the stream ends or is dropped.
struct Held {
    frames: Frames,
    _permit: OwnedSemaphorePermit,
}

impl Stream for Held {
    type Item = Frame;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Frame>> {
        self.frames.as_mut().poll_next(context)
    }
}

#[async_trait]
impl ExecutionEnvironment for Capacity {
    async fn run(
        &self,
        request: RunRequest,
        cancel: CancellationToken,
    ) -> Result<Frames, StartError> {
        let permit = Arc::clone(&self.runs)
            .try_acquire_owned()
            .map_err(|_| StartError::Busy)?;
        let frames = self.inner.run(request, cancel).await?;
        Ok(Box::pin(Held {
            frames,
            _permit: permit,
        }))
    }

    async fn check(&self, request: CheckRequest) -> Result<CheckReport, CheckError> {
        let _admitted = Arc::clone(&self.checks_admitted)
            .try_acquire_owned()
            .map_err(|_| CheckError::Busy)?;
        let _running = Arc::clone(&self.checks_running)
            .acquire_owned()
            .await
            .map_err(|_| CheckError::Unavailable)?;
        self.inner.check(request).await
    }
}

#[cfg(test)]
mod test;
