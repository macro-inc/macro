use sqlx::postgres::PgPoolOptions;

use super::insert_thread_share_permissions;

#[tokio::test]
async fn an_invalid_thread_id_is_an_error_before_any_query() {
    // Nothing listens here: reaching the database would fail differently.
    let db = PgPoolOptions::new()
        .connect_lazy("postgres://postgres:postgres@127.0.0.1:1/unreachable")
        .expect("test database URL should be valid");

    let error = insert_thread_share_permissions(&db, "not-a-uuid")
        .await
        .expect_err("an invalid thread id should be refused");

    assert_eq!(error.to_string(), "invalid thread id");
}
