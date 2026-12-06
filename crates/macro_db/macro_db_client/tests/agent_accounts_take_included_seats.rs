use sqlx::{Pool, Postgres};

/// CI clones every test database from a `template1` that already holds the macrodb
/// schema (`just setup_test_template`). This test builds its own schema, so it
/// starts from an empty `public` schema.
const EMPTY_PUBLIC_SCHEMA: &str = "DROP SCHEMA public CASCADE; CREATE SCHEMA public;";

const MIGRATION: &str =
    include_str!("../migrations/20261206003048_agent_accounts_take_included_seats.sql");

/// Only agent accounts on teams with no seats in Stripe get an included seat:
/// people keep theirs billed, and a paying, enterprise or subscribed team is
/// left for the hand correction that also changes its Stripe quantity.
#[sqlx::test(migrations = false)]
async fn agent_accounts_on_teams_without_stripe_seats_take_included_seats(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA).execute(&pool).await?;
    sqlx::raw_sql(
        r#"
        CREATE TABLE "User" (id TEXT PRIMARY KEY, "isAgent" BOOLEAN NOT NULL DEFAULT FALSE);
        CREATE TABLE team (
            id TEXT PRIMARY KEY,
            subscription_id TEXT,
            paying BOOLEAN NOT NULL DEFAULT FALSE,
            enterprise BOOLEAN NOT NULL DEFAULT FALSE
        );
        CREATE TABLE team_user (
            user_id TEXT NOT NULL REFERENCES "User"(id),
            team_id TEXT NOT NULL REFERENCES team(id),
            seat_included BOOLEAN NOT NULL DEFAULT FALSE,
            PRIMARY KEY (user_id, team_id)
        );

        INSERT INTO team (id, subscription_id, paying, enterprise) VALUES
            ('free', NULL, FALSE, FALSE),
            ('paying', 'sub_1', TRUE, FALSE),
            ('enterprise', NULL, FALSE, TRUE),
            ('lapsed', 'sub_2', FALSE, FALSE);
        INSERT INTO "User" (id, "isAgent") VALUES
            ('macro|agent-free@example.com', TRUE),
            ('macro|person-free@example.com', FALSE),
            ('macro|agent-paying@example.com', TRUE),
            ('macro|agent-enterprise@example.com', TRUE),
            ('macro|agent-lapsed@example.com', TRUE),
            ('macro|teammate-free@example.com', TRUE);
        INSERT INTO team_user (user_id, team_id, seat_included) VALUES
            ('macro|agent-free@example.com', 'free', FALSE),
            ('macro|person-free@example.com', 'free', FALSE),
            ('macro|agent-paying@example.com', 'paying', FALSE),
            ('macro|agent-enterprise@example.com', 'enterprise', FALSE),
            ('macro|agent-lapsed@example.com', 'lapsed', FALSE),
            ('macro|teammate-free@example.com', 'free', TRUE);
        "#,
    )
    .execute(&pool)
    .await?;

    sqlx::raw_sql(MIGRATION).execute(&pool).await?;
    // A second run changes nothing.
    sqlx::raw_sql(MIGRATION).execute(&pool).await?;

    let seats = sqlx::query_as::<_, (String, bool)>(
        "SELECT user_id, seat_included FROM team_user ORDER BY user_id",
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        seats,
        vec![
            ("macro|agent-enterprise@example.com".to_owned(), false),
            ("macro|agent-free@example.com".to_owned(), true),
            ("macro|agent-lapsed@example.com".to_owned(), false),
            ("macro|agent-paying@example.com".to_owned(), false),
            ("macro|person-free@example.com".to_owned(), false),
            ("macro|teammate-free@example.com".to_owned(), true),
        ]
    );
    Ok(())
}
