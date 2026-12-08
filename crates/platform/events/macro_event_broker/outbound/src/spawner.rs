//! Tokio task-spawning adapters.

use tokio::task::JoinHandle;
use tokio_util::task::TaskTracker;

use macro_event_broker_core::ports::Spawner;

#[cfg(test)]
mod test;

/// A [`Spawner`] that uses the current Tokio runtime without tracking tasks.
#[derive(Debug, Clone, Copy, Default)]
pub struct GlobalSpawner;

impl Spawner for GlobalSpawner {
    fn spawn<F>(&self, future: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        tokio::spawn(future)
    }
}

/// A [`Spawner`] using the composition root's existing task tracker.
#[derive(Debug, Clone)]
pub struct TrackedSpawner(TaskTracker);

impl TrackedSpawner {
    /// Track publishes on this tracker so its owner can close and drain them.
    pub fn new(tracker: TaskTracker) -> Self {
        Self(tracker)
    }
}

impl Spawner for TrackedSpawner {
    fn spawn<F>(&self, future: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.0.spawn(future)
    }
}
