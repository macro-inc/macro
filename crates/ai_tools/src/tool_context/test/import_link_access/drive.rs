//! Drive's owner-only filing through the real writer, project and document
//! services: a folder a link reaches is shared, so a Drive item is never
//! filed into it or under it.
use super::{host, users};
use entity_access::{domain::ports::AccessRepository, outbound::PgAccessRepository};
use import::domain::ports::{
    DriveImportWriter, DriveTarget, ImportVisibility, PrivateFilingRefused,
};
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

/// A document of the owner's whose content was stored (or not) by an attempt
/// that stopped before marking it ready.
async fn pending_document(
    host_creator: &crate::ToolEntityCreator,
    owner: &macro_user_id::user_id::MacroUserIdStr<'static>,
) -> anyhow::Result<Uuid> {
    use documents::domain::content::{DocumentContent, DocumentContentLocation};
    use documents::domain::ports::create::DocumentCreationService as _;
    use import::domain::ports::WorkspaceWriter as _;
    let id = Uuid::now_v7();
    Box::pin(host_creator.create_document(
        owner,
        id,
        "Launch plan",
        "Body",
        &Default::default(),
        &Default::default(),
        None,
        None,
        ImportVisibility::Personal,
    ))
    .await?;
    host_creator
        .document_service
        .set_document_content(
            &id.to_string(),
            DocumentContent::pending_at(DocumentContentLocation::SyncService),
        )
        .await?;
    Ok(id)
}

async fn content_ready(
    creator: &crate::ToolEntityCreator,
    id: Uuid,
) -> anyhow::Result<Option<bool>> {
    use documents::domain::content::DocumentContentState;
    use documents::domain::models::DocumentError;
    use documents::domain::ports::DocumentService as _;
    let basic = match creator
        .document_service
        .internal_get_basic_document(&id.to_string())
        .await
    {
        Ok(basic) => basic,
        Err(DocumentError::NotFound(_)) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    Ok(Some(
        creator
            .document_service
            .get_document_content(&basic)
            .await?
            .state
            == DocumentContentState::Ready,
    ))
}

async fn stored(http: &wiremock::MockServer, id: Uuid) {
    wiremock::Mock::given(wiremock::matchers::method("HEAD"))
        .and(wiremock::matchers::path(format!("/document/{id}/exists")))
        .respond_with(wiremock::ResponseTemplate::new(200))
        .mount(http)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("DELETE"))
        .and(wiremock::matchers::path(format!("/document/{id}/delete")))
        .respond_with(wiremock::ResponseTemplate::new(200))
        .mount(http)
        .await;
}

async fn deletes(http: &wiremock::MockServer) -> usize {
    http.received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|request| request.method == wiremock::http::Method::DELETE)
        .count()
}

async fn trash(pool: &PgPool, id: Uuid) -> anyhow::Result<()> {
    sqlx::query!(
        r#"UPDATE "Document" SET "deletedAt" = NOW() WHERE id = $1"#,
        id.to_string()
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn interrupted_copies_change_only_while_they_are_the_users_unfinished_ones(
    pool: PgPool,
) -> anyhow::Result<()> {
    on_a_deep_stack(&pool, |pool| async move {
        let users = users(&pool).await?;
        let host = host::host(&pool).await;
        let creator = Arc::new(host.creator);
        let writer = crate::DriveDocumentWriter::new(
            creator.clone(),
            creator.document_creator.clone(),
            host.sync.clone(),
        );

        // Content stored, never marked ready: finished in place, once.
        let stored_copy = pending_document(&creator, &users.owner).await?;
        stored(&host.http, stored_copy).await;
        assert_eq!(
            writer.prepare_target(&users.owner, stored_copy).await?,
            DriveTarget::Stored
        );
        assert!(writer.finish_stored(&users.owner, stored_copy).await?);
        assert_eq!(content_ready(&creator, stored_copy).await?, Some(true));
        assert!(
            !writer.finish_stored(&users.owner, stored_copy).await?,
            "a copy already ready is not finished again"
        );
        // Someone else's pending copy and a trashed one are not finished.
        assert!(!writer.finish_stored(&users.teammate, stored_copy).await?);
        let trashed = pending_document(&creator, &users.owner).await?;
        stored(&host.http, trashed).await;
        trash(&pool, trashed).await?;
        assert!(!writer.finish_stored(&users.owner, trashed).await?);

        // Inspecting never removes: an unfinished copy and an orphaned
        // snapshot stay until the row moved past them.
        let unfinished = pending_document(&creator, &users.owner).await?;
        assert_eq!(
            writer.prepare_target(&users.owner, unfinished).await?,
            DriveTarget::Unfinished
        );
        assert_eq!(content_ready(&creator, unfinished).await?, Some(false));
        let orphan = Uuid::now_v7();
        stored(&host.http, orphan).await;
        assert_eq!(
            writer.prepare_target(&users.owner, orphan).await?,
            DriveTarget::Unfinished
        );
        assert_eq!(deletes(&host.http).await, 0, "inspecting deletes nothing");

        // Removing a superseded copy touches only the user's own,
        // untrashed, unfinished copy, and a snapshot no document holds.
        writer
            .remove_superseded(&users.teammate, unfinished)
            .await?;
        assert_eq!(content_ready(&creator, unfinished).await?, Some(false));
        writer.remove_superseded(&users.owner, stored_copy).await?;
        assert_eq!(content_ready(&creator, stored_copy).await?, Some(true));
        writer.remove_superseded(&users.owner, trashed).await?;
        assert!(content_ready(&creator, trashed).await?.is_some());
        assert_eq!(
            deletes(&host.http).await,
            0,
            "snapshots under live rows stay"
        );
        writer.remove_superseded(&users.owner, unfinished).await?;
        assert_eq!(content_ready(&creator, unfinished).await?, None);
        writer.remove_superseded(&users.owner, orphan).await?;
        assert_eq!(deletes(&host.http).await, 1);
        Ok(())
    })
    .await
}
