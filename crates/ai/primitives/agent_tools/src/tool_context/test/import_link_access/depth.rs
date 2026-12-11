//! A folder Macro refuses for depth reaches the importer as its own failure,
//! not as an inaccessible folder, so the Notion import files the branch
//! higher instead of failing the run.
use super::{host, users};
use import_core::ports::{
    DatabaseWriteFailure, FOLDER_DEPTH_LIMIT, ImportVisibility, WorkspaceWriter,
};
use sqlx::PgPool;

#[test]
fn the_importers_depth_limit_is_the_folders_own() {
    assert_eq!(FOLDER_DEPTH_LIMIT, folder_core::models::MAX_FOLDER_DEPTH);
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn a_folder_past_the_depth_limit_is_refused_as_too_deep(pool: PgPool) -> anyhow::Result<()> {
    let users = users(&pool).await?;
    let host = host::host(&pool).await;
    let mut parent = None;
    for level in 1..=FOLDER_DEPTH_LIMIT {
        parent = Some(
            host.creator
                .create_folder(
                    &users.owner,
                    &format!("Level {level}"),
                    parent,
                    ImportVisibility::Personal,
                )
                .await?,
        );
    }

    let refused = host
        .creator
        .create_folder(&users.owner, "Too deep", parent, ImportVisibility::Personal)
        .await
        .expect_err("a folder past the limit is refused");

    assert!(
        matches!(
            refused.downcast_ref::<DatabaseWriteFailure>(),
            Some(DatabaseWriteFailure::FolderTooDeep)
        ),
        "{refused:?}"
    );
    Ok(())
}
