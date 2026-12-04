//! PostgreSQL can't hold U+0000 in `jsonb` or text, which is why saving
//! refuses a routine holding one; what a run recorded is kept with it replaced.

use super::*;
use crate::domain::models::ActionExecutionRecord;

/// The database error code of a write the store refused.
fn database_code(error: &anyhow::Error) -> Option<String> {
    error
        .chain()
        .find_map(|cause| cause.downcast_ref::<sqlx::Error>())
        .and_then(sqlx::Error::as_database_error)
        .and_then(|error| error.code())
        .map(|code| code.into_owned())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_store_cant_hold_a_nul_in_a_task(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    let repo = test_repo(pool);
    let mut action = sample_action(user_owner(USER_A), "Digest 1");
    action.task = json!({ "steps": [{ "type": "code", "title": "Post", "source": "'a\u{0}b'" }] });

    let refused = repo.create_action(action, None, None).await.unwrap_err();

    // "unsupported Unicode escape sequence": what a 500 carried before
    // saving refused the routine itself.
    assert_eq!(database_code(&refused).as_deref(), Some("22P05"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_run_record_holding_a_nul_is_stored_with_it_replaced(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    let repo = test_repo(pool.clone());
    let action_id = repo
        .create_action(sample_action(user_owner(USER_A), "Digest 1"), None, None)
        .await
        .unwrap()
        .id
        .unwrap();
    let now = Utc::now();

    repo.create_execution_record(ActionExecutionRecord {
        id: None,
        action_id,
        resource_id: None,
        start_time: now,
        end_time: now,
        is_success: true,
        result: json!({ "type": "code", "output": ["a\u{0}b", { "k\u{0}": "\u{0}" }] }),
        created_at: now,
    })
    .await
    .unwrap();

    assert_eq!(
        sqlx::query_scalar!(
            "SELECT result FROM action_execution_record WHERE action_id = $1",
            action_id,
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        json!({ "type": "code", "output": ["a\u{FFFD}b", { "k\u{FFFD}": "\u{FFFD}" }] })
    );
}
