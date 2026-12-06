use std::collections::HashSet;
use std::convert::Infallible;

use super::*;
use crate::domain::ports::create::TaskCreationLeases;
use crate::inbound::axum_router::create_task::{TaskCreateOnce, create_task_once};

fn request() -> CreateTaskRequest {
    CreateTaskRequest {
        task_name: "Ship it".into(),
        markdown: None,
        project_id: None,
        team_id: None,
        property_values: None,
        pinned_property_definition_ids: None,
        share_with_team: false,
    }
}

/// In-memory leases: one holder per id, released when the lease drops.
#[derive(Clone, Default)]
struct FakeLeases(Arc<Mutex<HashSet<Uuid>>>);

struct FakeLease {
    held: Arc<Mutex<HashSet<Uuid>>>,
    id: Uuid,
}

impl Drop for FakeLease {
    fn drop(&mut self) {
        self.held.lock().unwrap().remove(&self.id);
    }
}

impl TaskCreationLeases for FakeLeases {
    type Err = Infallible;
    type Lease = FakeLease;

    async fn try_acquire(&self, id: Uuid) -> Result<Option<FakeLease>, Infallible> {
        Ok(self.0.lock().unwrap().insert(id).then(|| FakeLease {
            held: self.0.clone(),
            id,
        }))
    }
}

/// A state whose task id already names `task`, if anything.
fn state_with(task: Option<FakeTask>) -> (TestState, Arc<FakeDocumentService>) {
    let (state, service, _, _) = test_state(NonUserOwners::Disabled);
    *service.task.lock().unwrap() = task;
    (state, service)
}

async fn create(
    state: &TestState,
    leases: &FakeLeases,
    id: Uuid,
) -> Result<TaskCreateOnce, DocumentError> {
    let principal = CreationPrincipal::User(user(JWT_USER_ID));
    create_task_once(state, leases, &principal, None, id, request()).await
}

fn steps(service: &FakeDocumentService) -> Vec<&'static str> {
    service.task_steps.lock().unwrap().clone()
}

#[tokio::test]
async fn a_retried_create_returns_the_task_it_made() {
    let (state, service) = state_with(Some(FakeTask::Ready));

    let outcome = create(&state, &FakeLeases::default(), Uuid::now_v7()).await;

    assert_eq!(outcome.unwrap(), TaskCreateOnce::Replayed);
    assert!(service.create_calls().is_empty());
    assert!(
        steps(&service).is_empty(),
        "a finished task is not rewritten"
    );
}

/// A retry that arrives while the first create is writing the task's
/// properties is not answered with the task: it is told the create is still
/// running, writes nothing, and finds the finished task once the first is done.
#[tokio::test]
async fn a_retry_during_the_property_writes_is_not_given_a_task_without_them() {
    let (state, service) = state_with(Some(FakeTask::Pending));
    let gate = Arc::new(PropertiesGate::default());
    *service.properties_gate.lock().unwrap() = Some(gate.clone());
    let leases = FakeLeases::default();
    let id = Uuid::now_v7();

    let first = create(&state, &leases, id);
    tokio::pin!(first);
    tokio::select! {
        biased;
        outcome = &mut first => panic!("the create finished before its properties: {outcome:?}"),
        () = gate.entered.notified() => {}
    }

    let retry = create(&state, &leases, id).await;
    assert_eq!(retry.unwrap(), TaskCreateOnce::StillRunning);
    assert_eq!(steps(&service), ["properties"], "the retry wrote nothing");
    assert_eq!(*service.task.lock().unwrap(), Some(FakeTask::Pending));

    gate.release.notify_one();
    first.await.unwrap();
    assert_eq!(steps(&service), ["properties", "ready"]);

    let later = create(&state, &leases, id).await;
    assert_eq!(later.unwrap(), TaskCreateOnce::Replayed);
    assert_eq!(steps(&service), ["properties", "ready"]);
}

/// A create whose process stopped left the task pending and holds no lease.
/// The retry writes the properties and only then marks the task ready.
#[tokio::test]
async fn a_retry_finishes_a_create_that_stopped_part_way() {
    let (state, service) = state_with(Some(FakeTask::Pending));

    let outcome = create(&state, &FakeLeases::default(), Uuid::now_v7()).await;

    outcome.unwrap();
    assert_eq!(steps(&service), ["properties", "ready"]);
    assert!(
        service.create_calls().is_empty(),
        "no second document is made"
    );
}

/// Another create's lease on a different id does not hold this one up.
#[tokio::test]
async fn creates_under_different_ids_do_not_wait_for_each_other() {
    let (state, _) = state_with(Some(FakeTask::Ready));
    let leases = FakeLeases::default();
    let _other = leases.try_acquire(Uuid::now_v7()).await.unwrap();

    let outcome = create(&state, &leases, Uuid::now_v7()).await;

    assert_eq!(outcome.unwrap(), TaskCreateOnce::Replayed);
}

/// Another owner's document, one that is not a task and a deleted task all
/// refuse the id, and the refusal gives the lease back.
#[tokio::test]
async fn an_id_held_by_anything_else_is_a_conflict() {
    let (state, service) = state_with(Some(FakeTask::Foreign));
    let leases = FakeLeases::default();
    let id = Uuid::now_v7();

    for _ in 0..2 {
        let outcome = create(&state, &leases, id).await;

        assert!(
            matches!(outcome, Err(DocumentError::Conflict(_))),
            "{outcome:?}"
        );
    }
    assert!(steps(&service).is_empty());
}

#[tokio::test]
async fn only_a_uuid_v7_names_a_task() {
    let (state, service) = state_with(None);
    let leases = FakeLeases::default();

    let outcome = create(&state, &leases, Uuid::new_v4()).await;

    assert!(
        matches!(outcome, Err(DocumentError::BadRequest(_))),
        "{outcome:?}"
    );
    assert!(service.create_calls().is_empty());
    assert!(leases.0.lock().unwrap().is_empty());
}
