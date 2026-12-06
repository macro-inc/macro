//! A task's running assignment sessions, for stopping an agent it no longer has.

use super::*;
use crate::domain::assignment_sessions::{AssignmentSessionRepo, RunningAssignmentSession};
use trigger_context::TriggerOrigin;
use trigger_context::origin::Caller;

const TASK: &str = "assignment-task";

/// A top-level message in the task's discussion, where an assignment roots
/// its session.
async fn discussion(pool: &PgPool, task: &str) -> Uuid {
    let id = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO comms_messages (id, parent_entity_type, parent_entity_id, sender_id, content) VALUES ($1, 'document', $2, $3, '')",
        id,
        task,
        OWNER,
    )
    .execute(pool)
    .await
    .expect("create discussion");
    id
}

async fn assigned_session(
    pool: &PgPool,
    repo: &PgAgentSessionRepo<PgBotsRepo>,
    bot: BotId,
    task: &str,
    origin: TriggerOrigin,
    turn_state: &str,
) -> AgentSessionId {
    let thread = discussion(pool, task).await;
    let session = create_session(
        repo,
        CreateAgentSessionParams {
            origin,
            ..new_session(bot, Some(thread), None)
        },
    )
    .await;
    sqlx::query!(
        "UPDATE agent_session SET turn_state = $2 WHERE id = $1",
        session.id.as_uuid(),
        turn_state,
    )
    .execute(pool)
    .await
    .expect("set turn state");
    session.id
}

fn assigned(task: &str) -> TriggerOrigin {
    TriggerOrigin::TaskAssigned {
        by: Caller::Person {
            user: user_id(OWNER),
        },
        task: task.to_owned(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_running_assignment_sessions_of_other_agents_are_found(pool: PgPool) {
    let repo = test_repo(&pool);
    let old = create_test_bot(&pool).await;
    let new = create_test_bot(&pool).await;
    let running = assigned_session(&pool, &repo, old, TASK, assigned(TASK), "running").await;
    let inherited = assigned_session(
        &pool,
        &repo,
        old,
        TASK,
        TriggerOrigin::ProjectInherited {
            by: Caller::Person {
                user: user_id(OWNER),
            },
            task: TASK.to_owned(),
            project: macro_uuid::generate_uuid_v7(),
        },
        "blocked",
    )
    .await;
    // Finished, the new agent's own, another task's, and one a mention in
    // the task's discussion opened: none is stopped.
    assigned_session(&pool, &repo, old, TASK, assigned(TASK), "idle").await;
    assigned_session(&pool, &repo, new, TASK, assigned(TASK), "running").await;
    assigned_session(
        &pool,
        &repo,
        old,
        "other-task",
        assigned("other-task"),
        "running",
    )
    .await;
    assigned_session(
        &pool,
        &repo,
        old,
        TASK,
        TriggerOrigin::Requested { by: user_id(OWNER) },
        "running",
    )
    .await;

    let found = repo
        .running_assignment_sessions(TASK, Some(new))
        .await
        .unwrap();
    let owner = Owner::User(user_id(OWNER));
    assert_eq!(
        found,
        [
            RunningAssignmentSession {
                id: running,
                bot_id: old,
                owner: owner.clone(),
            },
            RunningAssignmentSession {
                id: inherited,
                bot_id: old,
                owner,
            },
        ]
    );

    // Clearing the field keeps no agent: the new one's session is found too.
    assert_eq!(
        repo.running_assignment_sessions(TASK, None)
            .await
            .unwrap()
            .len(),
        3
    );
}
