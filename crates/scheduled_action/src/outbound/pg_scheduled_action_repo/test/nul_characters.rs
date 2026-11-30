//! PostgreSQL can't hold U+0000 in `jsonb` or text, which is why saving
//! refuses a routine holding one.

use super::*;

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
    let mut action = sample_action(user_owner(USER_A), "Send 1");
    action.task = json!({ "steps": [{ "type": "code", "title": "Send", "source": "'a\u{0}b'" }] });

    let refused = repo.create_action(action, None).await.unwrap_err();

    // "unsupported Unicode escape sequence": what a 500 carried before
    // saving refused the routine itself.
    assert_eq!(database_code(&refused).as_deref(), Some("22P05"));
}
