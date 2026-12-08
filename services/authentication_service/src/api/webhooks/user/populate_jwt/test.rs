use sqlx::PgPool;
use uuid::Uuid;

use super::populate_jwt_for_email;

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn populate_jwt_confirms_unconfirmed_signup_on_first_login(db: PgPool) {
    let macro_user_id = Uuid::new_v4();
    let email = "first-login-confirm@example.com";
    let user_id = format!("macro|{email}");

    sqlx::query(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id, has_trialed, signup_confirmed)
           VALUES ($1, $2, $3, 'cus_jwt_confirm', false, false)"#,
    )
    .bind(macro_user_id)
    .bind(email)
    .bind(email)
    .execute(&db)
    .await
    .unwrap();

    sqlx::query(
        r#"INSERT INTO "User" (id, email, "stripeCustomerId", macro_user_id)
           VALUES ($1, $2, 'cus_jwt_confirm', $3)"#,
    )
    .bind(&user_id)
    .bind(email)
    .bind(macro_user_id)
    .execute(&db)
    .await
    .unwrap();

    let response = populate_jwt_for_email(&db, email).await.unwrap();
    assert_eq!(response.user_id, user_id);
    assert_eq!(response.root_macro_id, Some(macro_user_id));

    let confirmed: bool =
        sqlx::query_scalar(r#"SELECT signup_confirmed FROM macro_user WHERE id = $1"#)
            .bind(macro_user_id)
            .fetch_one(&db)
            .await
            .unwrap();
    assert!(
        confirmed,
        "populate_jwt should confirm signup_confirmed as fallback when user.create.complete did not run"
    );
}
