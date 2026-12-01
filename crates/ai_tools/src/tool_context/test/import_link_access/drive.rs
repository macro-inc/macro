//! Drive's owner-only filing through the real writer, project and document
//! services: a folder a link reaches is shared, so a Drive item is never
//! filed into it or under it.
use super::{host, users};
use entity_access::{domain::ports::AccessRepository, outbound::PgAccessRepository};
use import::domain::ports::{DriveImportWriter, ImportVisibility, PrivateFilingRefused};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use uuid::Uuid;

/// Run `body` on its own thread with a deep stack: an unoptimized document
/// creation polls deeper than a test thread's stack, and boxing its future
/// does not shorten the polls. The thread runs its own runtime and opens its
/// own connections to the test database.
async fn on_a_deep_stack<Body, Run>(pool: &PgPool, body: Body) -> anyhow::Result<()>
where
    Body: FnOnce(PgPool) -> Run + Send + 'static,
    Run: std::future::Future<Output = anyhow::Result<()>>,
{
    let options = (*pool.connect_options()).clone();
    tokio::task::spawn_blocking(move || {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?
                    .block_on(async {
                        let pool = PgPoolOptions::new()
                            .max_connections(4)
                            .connect_with(options)
                            .await?;
                        let ran = body(pool.clone()).await;
                        pool.close().await;
                        ran
                    })
            })?
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
    .await?
}

async fn turn_link_on(pool: &PgPool, folder: Uuid, scope: &str) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        UPDATE "SharePermission"
        SET "linkShare" = $2, "linkShareAccessLevel" = 'view'
        WHERE id = (SELECT "sharePermissionId" FROM "ProjectPermission" WHERE "projectId" = $1)
        "#,
        folder.to_string(),
        scope,
    )
    .execute(pool)
    .await?;
    Ok(())
}

fn refused(result: anyhow::Result<Uuid>) -> bool {
    result
        .err()
        .is_some_and(|error| error.downcast_ref::<PrivateFilingRefused>().is_some())
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn a_folder_a_link_reaches_is_shared_and_never_gets_a_drive_item(
    pool: PgPool,
) -> anyhow::Result<()> {
    on_a_deep_stack(&pool, |pool| async move {
        a_folder_a_link_reaches_is_shared_and_never_gets_a_drive_item_on(&pool).await
    })
    .await
}

async fn a_folder_a_link_reaches_is_shared_and_never_gets_a_drive_item_on(
    pool: &PgPool,
) -> anyhow::Result<()> {
    let pool = pool.clone();
    let users = users(&pool).await?;
    let host = host::host(&pool).await;
    let creator = Arc::new(host.creator);
    let writer = crate::DriveDocumentWriter::new(
        creator.clone(),
        creator.document_creator.clone(),
        host.sync.clone(),
    );
    let access = PgAccessRepository::new(pool.clone());
    for scope in ["PUBLIC", "TEAM"] {
        let linked = Box::pin(writer.create_folder(
            &users.owner,
            "Linked",
            None,
            ImportVisibility::Personal,
        ))
        .await?;
        let child = Box::pin(writer.create_folder(
            &users.owner,
            "Child",
            Some(linked),
            ImportVisibility::Personal,
        ))
        .await?;
        assert!(!writer.folder_is_shared(&users.owner, child).await?);
        turn_link_on(&pool, linked, scope).await?;

        // The probe sees the link on the folder and on its ancestor.
        assert!(
            writer.folder_is_shared(&users.owner, linked).await?,
            "{scope}"
        );
        assert!(
            writer.folder_is_shared(&users.owner, child).await?,
            "{scope}"
        );

        // The filing guard refuses both, whatever the probe said, and
        // nothing is filed.
        for folder in [linked, child] {
            let id = Uuid::now_v7();
            let filed = Box::pin(writer.create_markdown(
                &users.owner,
                id,
                "Plan",
                "Body",
                Some(folder),
                None,
                ImportVisibility::Personal,
            ))
            .await;
            assert!(refused(filed), "{scope}: document into a linked folder");
            assert_eq!(
                access
                    .get_document_access(&id.to_string(), Some(&users.owner.0))
                    .await?,
                None,
                "{scope}: a refused document is not created"
            );
            assert!(
                refused(
                    Box::pin(writer.create_folder(
                        &users.owner,
                        "Nested",
                        Some(folder),
                        ImportVisibility::Personal
                    ))
                    .await
                ),
                "{scope}: folder into a linked folder"
            );
        }
    }
    Ok(())
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn an_item_in_a_private_folder_reaches_only_its_owner_and_a_later_link_marks_it_shared(
    pool: PgPool,
) -> anyhow::Result<()> {
    on_a_deep_stack(&pool, |pool| async move {
        an_item_in_a_private_folder_reaches_only_its_owner_and_a_later_link_marks_it_shared_on(
            &pool,
        )
        .await
    })
    .await
}

async fn an_item_in_a_private_folder_reaches_only_its_owner_and_a_later_link_marks_it_shared_on(
    pool: &PgPool,
) -> anyhow::Result<()> {
    let pool = pool.clone();
    let users = users(&pool).await?;
    let host = host::host(&pool).await;
    let creator = Arc::new(host.creator);
    let writer = crate::DriveDocumentWriter::new(
        creator.clone(),
        creator.document_creator.clone(),
        host.sync.clone(),
    );
    let access = PgAccessRepository::new(pool.clone());
    // A private twin as the import makes it: personal, link sharing off.
    let twin =
        Box::pin(writer.create_folder(&users.owner, "Projects", None, ImportVisibility::Personal))
            .await?;
    assert!(!writer.folder_is_shared(&users.owner, twin).await?);
    let id = Uuid::now_v7();
    Box::pin(writer.create_markdown(
        &users.owner,
        id,
        "Plan",
        "Body",
        Some(twin),
        None,
        ImportVisibility::Personal,
    ))
    .await?;
    assert_eq!(
        access
            .get_document_access(&id.to_string(), Some(&users.teammate.0))
            .await?,
        None
    );
    // The owner turns its link on between runs: the twin now counts as
    // shared, so the next write makes a new one.
    turn_link_on(&pool, twin, "TEAM").await?;
    assert!(writer.folder_is_shared(&users.owner, twin).await?);
    Ok(())
}
