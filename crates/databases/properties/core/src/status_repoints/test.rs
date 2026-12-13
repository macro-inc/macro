use std::sync::Mutex;

use super::*;

/// Moves the first `fail_after` batches, then fails the next.
#[derive(Default)]
struct FakeRepository {
    tasks: Vec<Uuid>,
    fail_after: Option<usize>,
    batches: Mutex<Vec<usize>>,
    completed: Mutex<bool>,
    retried: Mutex<Option<String>>,
}

impl StatusRepointRepository for FakeRepository {
    async fn claim(&self) -> anyhow::Result<Option<RepointJob>> {
        Ok(None)
    }

    async fn tasks_to_move(&self, _owner: &RepointOwner) -> anyhow::Result<Vec<Uuid>> {
        Ok(self.tasks.clone())
    }

    async fn move_tasks(&self, _owner: &RepointOwner, status_ids: &[Uuid]) -> anyhow::Result<u64> {
        let mut batches = self.batches.lock().unwrap();
        if self.fail_after == Some(batches.len()) {
            anyhow::bail!("lock timeout");
        }
        batches.push(status_ids.len());
        Ok(u64::try_from(status_ids.len())?)
    }

    async fn complete(&self, _job: &RepointJob) -> anyhow::Result<()> {
        *self.completed.lock().unwrap() = true;
        Ok(())
    }

    async fn retry_later(&self, _job: &RepointJob, error: &str) -> anyhow::Result<()> {
        *self.retried.lock().unwrap() = Some(error.to_owned());
        Ok(())
    }
}

fn job() -> RepointJob {
    RepointJob {
        id: Uuid::now_v7(),
        owner: RepointOwner::Team(Uuid::now_v7()),
        attempt: 1,
        trace_parent: None,
    }
}

fn tasks(count: usize) -> Vec<Uuid> {
    (0..count).map(|_| Uuid::now_v7()).collect()
}

#[tokio::test]
async fn moves_tasks_in_small_batches_then_completes() {
    let service = StatusRepointService::new(FakeRepository {
        tasks: tasks(120),
        ..FakeRepository::default()
    });
    assert_eq!(service.run(&job()).await.unwrap(), 120);
    assert_eq!(
        *service.repository.batches.lock().unwrap(),
        vec![50, 50, 20]
    );
    assert!(*service.repository.completed.lock().unwrap());
    assert!(service.repository.retried.lock().unwrap().is_none());
}

#[tokio::test]
async fn a_catalog_with_nothing_to_move_completes() {
    let service = StatusRepointService::new(FakeRepository::default());
    assert_eq!(service.run(&job()).await.unwrap(), 0);
    assert!(*service.repository.completed.lock().unwrap());
}

#[tokio::test]
async fn a_failed_batch_keeps_the_job_for_a_retry() {
    let service = StatusRepointService::new(FakeRepository {
        tasks: tasks(120),
        fail_after: Some(1),
        ..FakeRepository::default()
    });
    assert!(service.run(&job()).await.is_err());
    assert_eq!(*service.repository.batches.lock().unwrap(), vec![50]);
    assert!(!*service.repository.completed.lock().unwrap());
    assert_eq!(
        service.repository.retried.lock().unwrap().as_deref(),
        Some("lock timeout")
    );
}
