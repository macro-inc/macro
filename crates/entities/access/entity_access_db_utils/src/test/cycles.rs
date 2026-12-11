//! Walks over the folder tree end when `"parentId"` holds a cycle, as one
//! stored before MacroDB refused them may.

use std::collections::BTreeSet;

use sqlx::postgres::PgPoolOptions;

use super::*;

/// Store `root -> child -> root` past any trigger that now refuses a cycle.
/// Returns a pool whose statements time out, so a walk that never ends fails
/// the test.
async fn pool_with_cycle(pool: Pool<Postgres>) -> anyhow::Result<Pool<Postgres>> {
    let mut transaction = pool.begin().await?;
    sqlx::query!(r#"ALTER TABLE "Project" DISABLE TRIGGER USER"#)
        .execute(&mut *transaction)
        .await?;
    sqlx::query!(
        r#"UPDATE "Project" SET "parentId" = $2 WHERE id = $1"#,
        ROOT_PROJECT_ID.to_string(),
        CHILD_PROJECT_ID.to_string(),
    )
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
    Ok(PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?)
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("upsert_test_data"))
)]
async fn nested_entities_of_a_folder_in_a_cycle_end(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let pool = pool_with_cycle(pool).await?;
    let mut transaction = pool.begin().await?;

    let entities = get_nested_project_entities(&mut transaction, &ROOT_PROJECT_ID).await?;

    let projects: Vec<&str> = entities
        .iter()
        .filter(|e| e.entity_type == "project")
        .map(|e| e.entity_id.as_str())
        .collect();
    assert_eq!(projects.len(), 2);
    assert_eq!(
        projects.into_iter().collect::<BTreeSet<_>>(),
        BTreeSet::from([
            ROOT_PROJECT_ID.to_string().as_str(),
            CHILD_PROJECT_ID.to_string().as_str()
        ])
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("upsert_test_data"))
)]
async fn ancestor_walks_in_a_cycle_end(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let pool = pool_with_cycle(pool).await?;
    let mut transaction = pool.begin().await?;
    let both = BTreeSet::from([ROOT_PROJECT_ID, CHILD_PROJECT_ID]);

    let inherited = walk_up_project_tree(&mut transaction, &CHILD_PROJECT_ID).await?;
    assert_eq!(inherited.len(), 2);
    assert_eq!(inherited.into_iter().collect::<BTreeSet<_>>(), both);

    let all = walk_up_all_project_ancestors(&mut transaction, &CHILD_PROJECT_ID).await?;
    assert_eq!(all.len(), 2);
    assert_eq!(all.into_iter().collect::<BTreeSet<_>>(), both);
    Ok(())
}
