use document_sub_type::DocumentSubType;

use super::*;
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

/// A state whose document creates answer that the id is in use, as a retry
/// of a create that already happened does, and whose id reads as `existing`.
fn replaying(existing: impl FnOnce(&FakeDocumentService)) -> (TestState, Arc<FakeDocumentService>) {
    let (state, service, _, _) = test_state(NonUserOwners::Disabled);
    *service.create_conflict.lock().unwrap() = true;
    *service.document_sub_type.lock().unwrap() = Some(DocumentSubType::Task);
    existing(&service);
    (state, service)
}

async fn create(
    state: &TestState,
    principal: CreationPrincipal,
) -> Result<TaskCreateOnce, DocumentError> {
    create_task_once(state, &principal, None, Uuid::now_v7(), request()).await
}

#[tokio::test]
async fn a_retried_create_returns_the_task_it_made() {
    let (state, service) = replaying(|_| {});

    let outcome = create(&state, CreationPrincipal::User(user(JWT_USER_ID))).await;

    assert_eq!(outcome.unwrap(), TaskCreateOnce::Replayed);
    assert_eq!(service.create_calls().len(), 1);
    assert_eq!(service.internal_get_calls().len(), 1);
}

#[tokio::test]
async fn an_agent_retrying_for_its_user_gets_the_users_task() {
    let (state, _) = replaying(|_| {});
    let principal = CreationPrincipal::BotForUser {
        bot: bot_id::BotId::TEST_A,
        user: user(JWT_USER_ID),
    };

    assert_eq!(
        create(&state, principal).await.unwrap(),
        TaskCreateOnce::Replayed
    );
}

#[tokio::test(start_paused = true)]
async fn a_retry_waits_for_the_create_it_repeats_to_finish() {
    let (state, service) = replaying(|service| {
        *service.pending_content_reads.lock().unwrap() = 3;
    });

    let outcome = create(&state, CreationPrincipal::User(user(JWT_USER_ID))).await;

    assert_eq!(outcome.unwrap(), TaskCreateOnce::Replayed);
    assert_eq!(service.internal_get_calls().len(), 4);
}

#[tokio::test(start_paused = true)]
async fn a_retry_of_a_create_that_then_fails_is_a_conflict() {
    let (state, _) = replaying(|service| {
        *service.pending_content_reads.lock().unwrap() = 2;
        *service.vanishes_while_pending.lock().unwrap() = true;
    });

    let outcome = create(&state, CreationPrincipal::User(user(JWT_USER_ID))).await;

    assert!(
        matches!(outcome, Err(DocumentError::Conflict(_))),
        "{outcome:?}"
    );
}

/// A create still running when the retry stops waiting is not a conflict: the
/// id stays usable, and a later retry returns the task.
#[tokio::test(start_paused = true)]
async fn a_retry_stops_waiting_without_spending_the_id() {
    let (state, _) = replaying(|service| {
        *service.pending_content_reads.lock().unwrap() = u32::MAX;
    });

    let outcome = create(&state, CreationPrincipal::User(user(JWT_USER_ID))).await;

    assert!(
        matches!(outcome, Err(DocumentError::Internal(_))),
        "{outcome:?}"
    );
}

/// Puts the fake service in the state a case starts from.
type Arrange = fn(&FakeDocumentService);

#[tokio::test]
async fn an_id_held_by_anything_else_is_a_conflict() {
    let cases: [(&str, Arrange); 4] = [
        ("another owner's task", |service| {
            *service.document_owner.lock().unwrap() =
                Some(Owner::from_principal_str("macro|someone-else@example.com").unwrap());
        }),
        ("a document that is not a task", |service| {
            *service.document_sub_type.lock().unwrap() = None;
        }),
        ("a deleted task", |service| {
            *service.document_deleted_at.lock().unwrap() = Some(chrono::Utc::now());
        }),
        ("a session left by a failed create", |service| {
            *service.document_missing.lock().unwrap() = true;
        }),
    ];
    for (case, existing) in cases {
        let (state, _) = replaying(existing);

        let outcome = create(&state, CreationPrincipal::User(user(JWT_USER_ID))).await;

        assert!(
            matches!(outcome, Err(DocumentError::Conflict(_))),
            "{case}: {outcome:?}"
        );
    }
}

#[tokio::test]
async fn only_a_uuid_v7_names_a_task() {
    let (state, service, _, _) = test_state(NonUserOwners::Disabled);

    let outcome = create_task_once(
        &state,
        &CreationPrincipal::User(user(JWT_USER_ID)),
        None,
        Uuid::new_v4(),
        request(),
    )
    .await;

    assert!(
        matches!(outcome, Err(DocumentError::BadRequest(_))),
        "{outcome:?}"
    );
    assert!(service.create_calls().is_empty());
}
