//! Moving a switched catalog's tasks from the built-in Status options to the
//! catalog's copies. Readers already show the copies, so this is cleanup that
//! no request waits on: one queued job per catalog, claimed by one worker,
//! moved in small batches, retried later on failure, and safe to rerun since
//! only tasks still on a built-in move.

#[cfg(test)]
mod test;

use std::future::Future;
use std::time::Duration;

use uuid::Uuid;

/// Tasks moved per transaction. Each moved task holds one of the shared task
/// dependency lock keys until commit, so a catalog-wide transaction would
/// make unrelated task writes fail.
pub const TASKS_PER_TRANSACTION: usize = 50;

/// The pause between transactions.
const PAUSE: Duration = Duration::from_millis(50);

/// The catalog a job switches: a user's own or a team's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepointOwner {
    User(String),
    Team(Uuid),
}

/// A claimed repoint.
#[derive(Clone, Debug)]
pub struct RepointJob {
    pub id: Uuid,
    pub owner: RepointOwner,
    /// This claim's attempt, from 1.
    pub attempt: u32,
    /// The W3C trace context of the edit that queued it.
    pub trace_parent: Option<String>,
}

/// Storage for repoint jobs and the tasks they move.
pub trait StatusRepointRepository: Send + Sync + 'static {
    /// Claims the next due job, if any.
    fn claim(&self) -> impl Future<Output = anyhow::Result<Option<RepointJob>>> + Send;

    /// The Status rows of the catalog's tasks still on a built-in option.
    fn tasks_to_move(
        &self,
        owner: &RepointOwner,
    ) -> impl Future<Output = anyhow::Result<Vec<Uuid>>> + Send;

    /// Moves the given Status rows still on a built-in to the catalog's copy,
    /// in one transaction. Returns the rows moved.
    fn move_tasks(
        &self,
        owner: &RepointOwner,
        status_ids: &[Uuid],
    ) -> impl Future<Output = anyhow::Result<u64>> + Send;

    /// Removes a finished job.
    fn complete(&self, job: &RepointJob) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Releases a failed job to run again after a backoff.
    fn retry_later(
        &self,
        job: &RepointJob,
        error: &str,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;
}

/// Runs repoint jobs.
pub struct StatusRepointService<R> {
    repository: R,
}

impl<R: StatusRepointRepository> StatusRepointService<R> {
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    /// Claims the next due job, if any.
    pub async fn claim(&self) -> anyhow::Result<Option<RepointJob>> {
        self.repository.claim().await
    }

    /// Moves the job's tasks, then removes it; on failure, schedules a retry.
    /// Records `tasks`, `moved` and `outcome` on the current span. Returns the
    /// tasks moved.
    pub async fn run(&self, job: &RepointJob) -> anyhow::Result<u64> {
        let span = tracing::Span::current();
        let mut moved = 0;
        let result = async {
            let tasks = self.repository.tasks_to_move(&job.owner).await?;
            span.record("tasks", tasks.len());
            for (index, batch) in tasks.chunks(TASKS_PER_TRANSACTION).enumerate() {
                if index > 0 {
                    tokio::time::sleep(PAUSE).await;
                }
                moved += self.repository.move_tasks(&job.owner, batch).await?;
            }
            self.repository.complete(job).await
        }
        .await;
        span.record("moved", moved);
        match result {
            Ok(()) => {
                span.record("outcome", "done");
                Ok(moved)
            }
            Err(error) => {
                span.record("outcome", "retry");
                tracing::warn!(error = ?error, attempt = job.attempt, "status catalog repoint failed; it will retry");
                self.repository
                    .retry_later(job, &format!("{error:#}"))
                    .await?;
                Err(error)
            }
        }
    }
}
