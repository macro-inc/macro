use super::delete_user;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

const ACCOUNT: uuid::Uuid = uuid::uuid!("00000000-0000-4000-8000-00000000000e");

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deletes_a_profile_whose_stored_id_has_capitals(pool: sqlx::PgPool) {
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, 'e', 'E@example.com', 'cus_fixture_e')",
        ACCOUNT,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ('macro|E@example.com', 'E@example.com', $1)"#,
        ACCOUNT,
    )
    .execute(&pool)
    .await
    .unwrap();

    let deleted = delete_user(&pool, "macro|e@example.com", &ACCOUNT)
        .await
        .unwrap();

    assert_eq!(deleted.id, "macro|E@example.com");
    let remaining = sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM "User""#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(remaining, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn keeps_a_profile_of_another_account(pool: sqlx::PgPool) {
    let other_account = uuid::uuid!("00000000-0000-4000-8000-00000000000f");
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, 'e', 'e@example.com', 'cus_fixture_e'), ($2, 'f', 'f@example.com', 'cus_fixture_f')",
        ACCOUNT,
        other_account,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ('macro|e@example.com', 'e@example.com', $1)"#,
        other_account,
    )
    .execute(&pool)
    .await
    .unwrap();

    let deleted = delete_user(&pool, "macro|e@example.com", &ACCOUNT).await;

    assert!(matches!(deleted, Err(sqlx::Error::RowNotFound)));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_profile_delete_chosen_as_a_deadlock_victim_is_retried(pool: sqlx::PgPool) {
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, 'e', 'e@example.com', 'cus_fixture_e')",
        ACCOUNT,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ('macro|e@example.com', 'e@example.com', $1)"#,
        ACCOUNT,
    )
    .execute(&pool)
    .await
    .unwrap();
    // Postgres picks the first attempt as a deadlock victim, as when its
    // cascade crosses another delete's.
    sqlx::raw_sql(
        r#"
        CREATE SEQUENCE delete_attempts;
        CREATE FUNCTION deadlock_once() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF nextval('delete_attempts') = 1 THEN
                RAISE EXCEPTION 'chosen as a deadlock victim' USING ERRCODE = '40P01';
            END IF;
            RETURN OLD;
        END;
        $$;
        CREATE TRIGGER deadlock_once BEFORE DELETE ON "User"
            FOR EACH ROW EXECUTE FUNCTION deadlock_once();
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let deleted = delete_user(&pool, "macro|e@example.com", &ACCOUNT)
        .await
        .unwrap();

    assert_eq!(deleted.id, "macro|e@example.com");
    // The sequence is the test's own, so a checked query cannot name it.
    let attempts = sqlx::raw_sql("SELECT last_value FROM delete_attempts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(sqlx::Row::get::<i64, _>(&attempts, 0), 2);
    let remaining = sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM "User""#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(remaining, 0);
}
