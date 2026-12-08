use super::*;
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use scheduled_action_core::models::InProgressExecution;
use scheduled_action_core::ports::{ScheduledActionExecutor, ScheduledActionService};
use scheduled_action_core::service::ScheduledActionServiceImpl;
use std::sync::Arc;
use {entity_access_core::models::AccessError, entity_access_core::ports::ScheduledActionGrants};

struct UnusedGrants;
impl ScheduledActionGrants for UnusedGrants {
    async fn accessible_scheduled_action_ids(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> std::result::Result<Vec<macro_uuid::Uuid>, AccessError> {
        Ok(Vec::new())
    }
}

struct NeverExecutor;
impl ScheduledActionExecutor for NeverExecutor {
    async fn execute_action(&self, _: ScheduledAction) -> Result<InProgressExecution> {
        panic!("cleanup must not execute actions")
    }
}

/// Both User rows remain throughout, ruling out ON DELETE CASCADE entirely.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deletes_user_actions_without_cascade_and_preserves_other_users(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    insert_user(&pool, USER_B).await;
    let repo = Arc::new(super::test_repo(pool.clone()));
    let enabled = repo
        .create_action(sample_action(user_owner(USER_A), "enabled"), None)
        .await
        .unwrap();
    let disabled = repo
        .create_action(
            ScheduledAction {
                automated_runs: None,
                armed_by: None,
                enabled: false,
                ..sample_action(user_owner(USER_A), "disabled")
            },
            None,
        )
        .await
        .unwrap();
    repo.claim_action(
        &enabled.id.unwrap(),
        enabled.configuration_revision,
        enabled.next_run_at,
    )
    .await
    .unwrap();
    let event = repo.create_action(event_action(), None).await.unwrap();
    let other = repo
        .create_action(sample_action(user_owner(USER_B), "other"), None)
        .await
        .unwrap();
    let (tx, _rx) = tokio::sync::mpsc::channel(10);
    let service = ScheduledActionServiceImpl::new(
        repo.clone(),
        Arc::new(NeverExecutor),
        tx,
        Arc::new(UnusedGrants),
    );

    service.delete_user_actions(user(USER_A)).await.unwrap();
    service.delete_user_actions(user(USER_A)).await.unwrap();
    assert!(
        repo.get_owned_actions(&user(USER_A))
            .await
            .unwrap()
            .is_empty()
    );
    for id in [enabled.id.unwrap(), disabled.id.unwrap(), event.id.unwrap()] {
        assert_eq!(scheduled_action_row_count(&pool, id).await, 0);
        assert_eq!(entity_row_count(&pool, id).await, 0);
    }
    assert_eq!(
        scheduled_action_row_count(&pool, other.id.unwrap()).await,
        1
    );
}
