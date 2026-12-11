//! Walks over the folder tree end when `"parentId"` holds a cycle, as one
//! stored before MacroDB refused them may.

use std::collections::BTreeSet;

use sqlx::postgres::PgPoolOptions;

use super::*;

const GRANDCHILD_ID: &str = "10000000-0000-0000-0000-000000000003";
const DELETED_CHILD_ID: &str = "10000000-0000-0000-0000-000000000004";

/// Store `Root -> First child -> Root`, with `Grandchild` below the cycle,
/// past any trigger that now refuses a cycle. Returns a pool whose
/// statements time out, so a walk that never ends fails the test.
async fn pool_with_cycle(pool: PgPool) -> anyhow::Result<PgPool> {
    let mut transaction = pool.begin().await?;
    sqlx::query!(r#"ALTER TABLE "Project" DISABLE TRIGGER USER"#)
        .execute(&mut *transaction)
        .await?;
    sqlx::query!(
        r#"UPDATE "Project" SET "parentId" = $2 WHERE id = $1"#,
        ROOT_ID,
        CHILD_ID,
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
        .max_connections(2)
        .connect_with(options)
        .await?)
}

fn id_set<'a>(ids: impl IntoIterator<Item = &'a String>) -> BTreeSet<&'a str> {
    ids.into_iter().map(String::as_str).collect()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("projects_test_data"))
)]
async fn tree_below_a_folder_in_a_cycle_ends(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = test_repo(pool_with_cycle(pool).await?);

    let tree = repo.get_project_tree(ROOT_ID, 100).await?;

    let folder_ids: Vec<&str> = tree.folders.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(folder_ids, vec![CHILD_ID, GRANDCHILD_ID]);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("projects_test_data"))
)]
async fn trash_restore_and_purge_of_a_cycle_end(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = test_repo(pool_with_cycle(pool).await?);

    let trashed = repo.soft_delete_project(ROOT_ID).await?;
    assert_eq!(trashed.project_ids.len(), 3);
    assert_eq!(
        id_set(&trashed.project_ids),
        BTreeSet::from([ROOT_ID, CHILD_ID, GRANDCHILD_ID])
    );

    let all = BTreeSet::from([ROOT_ID, CHILD_ID, GRANDCHILD_ID, DELETED_CHILD_ID]);
    let restored = repo.revert_delete_project(ROOT_ID, None).await?;
    assert_eq!(restored.project_ids.len(), all.len());
    assert_eq!(id_set(&restored.project_ids), all);

    repo.soft_delete_project(ROOT_ID).await?;
    let purged = repo.purge_deleted_project_tree(ROOT_ID).await?;
    assert_eq!(purged.project_ids.len(), all.len());
    assert_eq!(id_set(&purged.project_ids), all);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("projects_test_data"))
)]
async fn finishing_an_upload_into_a_cycle_ends(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = test_repo(pool_with_cycle(pool).await?);

    let marked = repo.mark_projects_uploaded(ROOT_ID).await?;

    let all = BTreeSet::from([ROOT_ID, CHILD_ID, GRANDCHILD_ID, DELETED_CHILD_ID]);
    assert_eq!(marked.project_ids.len(), all.len());
    assert_eq!(id_set(&marked.project_ids), all);
    Ok(())
}
