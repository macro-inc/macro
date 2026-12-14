use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::{Pool, Postgres};

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("users", "sub_projects"))
)]
async fn test_bulk_get_all_sub_project_ids(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let project_ids = vec!["p1".to_string(), "p2".to_string(), "p99".to_string()];

    let mut result = bulk_get_all_sub_project_ids(&pool, &project_ids).await?;

    result.sort();

    assert_eq!(
        result,
        vec!["p1", "p1a", "p1b", "p1c", "p1d", "p2", "p2a", "p2b"]
            .iter()
            .map(|a| a.to_string())
            .collect::<Vec<String>>()
    );

    Ok(())
}

/// A cycle stored in `"parentId"` (`p1 -> p1a -> p1`) before MacroDB refused
/// them ends the walk instead of running until the statement times out.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("users", "sub_projects"))
)]
async fn sub_projects_of_a_folder_in_a_cycle_end(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let mut transaction = pool.begin().await?;
    sqlx::query!(r#"ALTER TABLE "Project" DISABLE TRIGGER USER"#)
        .execute(&mut *transaction)
        .await?;
    sqlx::query!(r#"UPDATE "Project" SET "parentId" = 'p1a' WHERE id = 'p1'"#)
        .execute(&mut *transaction)
        .await?;
    sqlx::query!(r#"ALTER TABLE "Project" ENABLE TRIGGER USER"#)
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await?;
    let options = pool
        .connect_options()
        .as_ref()
        .clone()
        .options([("statement_timeout", "10s")]);
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?;

    let mut result = bulk_get_all_sub_project_ids(&pool, &["p1".to_string()]).await?;

    result.sort();
    assert_eq!(result, vec!["p1", "p1a", "p1b", "p1c", "p1d"]);
    Ok(())
}
