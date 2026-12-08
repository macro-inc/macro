use document_sub_type::DocumentSubType;
use entity_registry_core::BotFacts;
use entity_registry_db_utils::{NewEntityRecord, OwnedEntityRegistrar, RegisteredEntityType};
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use permissions_types::share_permission::SharePermissionV2;
use permissions_types::share_permission::team_share::TeamShareCreation;
use share_permission_db_utils::team_share::{self, TeamShareError};
use shared_types::document::{DocumentMetadata, FileType, VersionIDWithTimeStamps};

use documents_core::models::{CreateDocumentRepoArgs, DocumentError, NewDocument};

/// Inserts a record into the document table
/// Returns the document id
/// The owner and name are never recorded: a user owner's id is an email,
/// and a name is content.
#[tracing::instrument(skip(transaction, owner, document_name), err)]
#[expect(
    clippy::too_many_arguments,
    reason = "a document row carries its id, owner, name, type, folder and both dates"
)]
pub async fn insert_document_row(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    document_id: Option<&uuid::Uuid>,
    owner: &Owner,
    document_name: &str,
    file_type: Option<FileType>,
    project_id: Option<&uuid::Uuid>,
    created_at: &chrono::DateTime<chrono::Utc>,
    updated_at: &chrono::DateTime<chrono::Utc>,
) -> Result<uuid::Uuid, DocumentError> {
    // Generate id if one is not provided
    let id = macro_uuid::generate_uuid_v7();
    let document_id: uuid::Uuid = if let Some(id) = document_id { *id } else { id };

    // Insert document (with or without user-provided ID)
    let result = sqlx::query!(
                r#"
                INSERT INTO "Document" (id, owner, name, "fileType", "projectId", "createdAt", "updatedAt")
                VALUES ($1, $2, $3, $4, $5, $6, $7)
                "#,
                &document_id.to_string(),
                owner.principal_id(),
                document_name,
                file_type.map(|ft| ft.as_str().to_string()),
                project_id.map(|s| s.to_string()),
                created_at.naive_utc(),
                updated_at.naive_utc()
            )
            .execute(transaction.as_mut())
            .await;

    match result {
        Ok(_) => Ok(document_id),
        Err(sqlx::Error::Database(ref db_err)) if db_err.is_unique_violation() => Err(
            DocumentError::Conflict("document with ID already exists".to_string()),
        ),
        Err(e) => Err(super::map_sqlx_error(e)),
    }
}

/// sets the document sub type if necessary
#[tracing::instrument(skip(transaction), err)]
pub async fn set_document_sub_type(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    document_id: &uuid::Uuid,
    sub_type: Option<DocumentSubType>,
) -> Result<Option<DocumentSubType>, sqlx::Error> {
    // Insert document sub-type (for tasks and snippets)
    if let Some(sub_type) = sub_type {
        sqlx::query!(
            r#"
                INSERT INTO document_sub_type (document_id, sub_type)
                VALUES ($1, $2)
                "#,
            &document_id.to_string(),
            sub_type as _
        )
        .execute(transaction.as_mut())
        .await?;

        Ok(Some(sub_type))
    } else {
        Ok(None)
    }
}

/// Allocates the next per-team task number and records the document association.
#[tracing::instrument(skip(transaction), err)]
pub async fn allocate_team_task_number(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    team_id: &uuid::Uuid,
    document_id: &uuid::Uuid,
) -> Result<i32, sqlx::Error> {
    let document_id = document_id.to_string();

    sqlx::query_scalar!(
        r#"
        WITH allocated AS (
            INSERT INTO team_task_counter (team_id, last_task_num)
            VALUES ($1, 1)
            ON CONFLICT (team_id) DO UPDATE
            SET last_task_num = team_task_counter.last_task_num + 1,
                updated_at = NOW()
            RETURNING last_task_num AS task_num
        )
        INSERT INTO team_task (team_id, document_id, task_num)
        SELECT $1, $2, task_num
        FROM allocated
        RETURNING task_num AS "task_num!"
        "#,
        team_id,
        document_id,
    )
    .fetch_one(transaction.as_mut())
    .await
}

pub async fn set_document_version(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    document_id: &uuid::Uuid,
    file_type: Option<FileType>,
    sha: String,
    created_at: &chrono::DateTime<chrono::Utc>,
) -> Result<VersionIDWithTimeStamps, sqlx::Error> {
    match file_type {
            Some(FileType::Docx) => {
                let row = sqlx::query!(
                    r#"
                    INSERT INTO "DocumentBom" ("documentId", "createdAt", "updatedAt")
                    VALUES ($1, $2, $2)
                    RETURNING id, "createdAt"::timestamptz as "created_at", "updatedAt"::timestamptz as "updated_at"
                    "#,
                    &document_id.to_string(),
                    created_at.naive_utc(),
                )
                .fetch_one(transaction.as_mut())
                .await?;

                Ok(VersionIDWithTimeStamps {
                    id: row.id,
                    created_at: row.created_at,
                    updated_at: row.updated_at,
                    sha: sha.clone(),
                })
            }
            _ => {
                sqlx::query_as!(
                    VersionIDWithTimeStamps,
                    r#"
                    INSERT INTO "DocumentInstance" ("documentId", "sha", "createdAt", "updatedAt")
                    VALUES ($1, $2, $3, $3)
                    RETURNING id, sha, "createdAt"::timestamptz as "created_at", "updatedAt"::timestamptz as "updated_at"
                    "#,
                    &document_id.to_string(),
                    sha,
                    created_at.naive_utc()
                )
                .fetch_one(transaction.as_mut())
                .await
            }
        }
}

/// Sets share permission for the document
///
/// Link permission is resolved by the domain layer. Canonical team state always starts
/// NULL; only guarded explicit task initialization may establish a team share.
#[tracing::instrument(skip(transaction, share_permission), err)]
pub async fn set_share_permission(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    document_id: &uuid::Uuid,
    share_permission: &SharePermissionV2,
) -> Result<(), sqlx::Error> {
    let link_share = share_permission.link_share.map(|value| value.to_string());
    let link_share_access_level = share_permission
        .link_share_access_level
        .map(super::sql_types::AccessLevel::from);

    let share_permission_row = sqlx::query!(
        r#"
        INSERT INTO "SharePermission" (
            "linkShare",
            "linkShareAccessLevel",
            "createdAt",
            "updatedAt"
        )
        VALUES ($1, $2, NOW(), NOW())
        RETURNING id
        "#,
        link_share,
        link_share_access_level as _,
    )
    .fetch_one(transaction.as_mut())
    .await?;

    // Link share permission to document
    sqlx::query!(
        r#"
            INSERT INTO "DocumentPermission" ("documentId", "sharePermissionId")
            VALUES ($1, $2)
            "#,
        &document_id.to_string(),
        share_permission_row.id,
    )
    .execute(transaction.as_mut())
    .await?;

    Ok(())
}

/// Records the document's last access, and `history_user`'s history when set.
/// The user is never recorded: their id is an email.
#[tracing::instrument(skip(transaction, history_user), fields(has_history_user = history_user.is_some()), err)]
pub async fn insert_history(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    document_id: &uuid::Uuid,
    history_user: Option<&MacroUserIdStr<'_>>,
    created_at: &chrono::DateTime<chrono::Utc>,
) -> Result<(), sqlx::Error> {
    if let Some(user_id) = history_user {
        sqlx::query!(
            r#"
                INSERT INTO "UserHistory" ("userId", "itemId", "itemType", "createdAt", "updatedAt")
                VALUES ($1, $2, $3, $4, $4)
                ON CONFLICT ("userId", "itemId", "itemType") DO UPDATE
                SET "updatedAt" = $4
                "#,
            user_id.as_ref(),
            &document_id.to_string(),
            "document",
            created_at.naive_utc()
        )
        .execute(transaction.as_mut())
        .await?;
    }

    sqlx::query!(
        r#"
                INSERT INTO "ItemLastAccessed" ("item_id", "item_type", "last_accessed")
                VALUES ($1, $2, $3)
                ON CONFLICT ("item_id", "item_type") DO UPDATE
                SET "last_accessed" = $3
                "#,
        &document_id.to_string(),
        "document",
        created_at.naive_utc()
    )
    .execute(transaction.as_mut())
    .await?;

    Ok(())
}

pub async fn find_document_id_for_email_attachment<'e, E>(
    executor: E,
    email_attachment_id: uuid::Uuid,
) -> Result<Option<String>, sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    sqlx::query_scalar!(
        r#"
        SELECT de.document_id
        FROM document_email de
        JOIN "Document" d ON d.id = de.document_id
        WHERE de.email_attachment_id = $1
        ORDER BY (d."deletedAt" IS NULL) DESC, de.document_id
        LIMIT 1
        "#,
        email_attachment_id,
    )
    .fetch_optional(executor)
    .await
}

/// Finds a live email-linked document owned by `owner` whose latest instance
/// sha matches `sha`.
///
/// Split into two queries so Postgres cannot plan this as "all live documents
/// for the owner, then filter sha". The probe is a sha index scan; owner is
/// applied as a scalar PK lookup so a `JOIN` / `EXISTS` cannot be rewritten
/// into an owner-index drive. Reuse is per-owner, so a popular attachment
/// sha (logo, signature) must not load every tenant's hits into the process.
/// The second statement applies liveness, `document_email`, and latest-sha.
#[tracing::instrument(skip(conn), err)]
pub async fn find_live_email_document_id_by_sha(
    conn: &mut sqlx::PgConnection,
    owner: &str,
    sha: &str,
) -> Result<Option<String>, sqlx::Error> {
    let candidate_document_ids = sqlx::query_scalar!(
        r#"
        SELECT DISTINCT i."documentId"
        FROM "DocumentInstance" i
        WHERE i.sha = $1
          AND (
              SELECT d.owner
              FROM "Document" d
              WHERE d.id = i."documentId"
          ) = $2
        "#,
        sha,
        owner,
    )
    .fetch_all(&mut *conn)
    .await?;

    if candidate_document_ids.is_empty() {
        return Ok(None);
    }

    sqlx::query_scalar!(
        r#"
        SELECT d.id
        FROM "Document" d
        WHERE d.id = ANY($1)
          AND d.owner = $2
          AND d."deletedAt" IS NULL
          AND EXISTS (
              SELECT 1
              FROM document_email de
              WHERE de.document_id = d.id
          )
          AND (
              SELECT i.sha
              FROM "DocumentInstance" i
              WHERE i."documentId" = d.id
              ORDER BY i."createdAt" DESC
              LIMIT 1
          ) = $3
        ORDER BY d."createdAt" ASC, d.id ASC
        LIMIT 1
        "#,
        &candidate_document_ids,
        owner,
        sha,
    )
    .fetch_optional(&mut *conn)
    .await
}

pub async fn link_document_email(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    document_id: &str,
    email_attachment_id: uuid::Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO "document_email" (document_id, email_attachment_id)
        VALUES ($1, $2)
        "#,
        document_id,
        email_attachment_id,
    )
    .execute(transaction.as_mut())
    .await?;

    Ok(())
}

/// Links an email attachment to an existing document only while that document
/// is outside the Trash, and returns whether it did. The key-share lock waits
/// for a trash in progress: the released-attachment drain holds `FOR UPDATE` on
/// the documents it trashes, so one it trashed after a reuse lookup is never
/// linked, and one linked first is seen as relinked and kept.
pub async fn link_live_document_email(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    document_id: &str,
    email_attachment_id: uuid::Uuid,
) -> Result<bool, sqlx::Error> {
    let live = sqlx::query_scalar!(
        r#"
        SELECT 1 AS "live!"
        FROM "Document"
        WHERE id = $1 AND "deletedAt" IS NULL
        FOR KEY SHARE
        "#,
        document_id,
    )
    .fetch_optional(transaction.as_mut())
    .await?;
    if live.is_none() {
        return Ok(false);
    }

    link_document_email(transaction, document_id, email_attachment_id).await?;
    Ok(true)
}

/// Maps a failed [`link_document_email`]. An attachment row deleted before the
/// link commits, e.g. by its message's delete cascade, is not found rather
/// than an internal error.
pub fn email_link_error(error: sqlx::Error) -> DocumentError {
    match &error {
        sqlx::Error::Database(db_err)
            if db_err.is_foreign_key_violation()
                && db_err.constraint() == Some("document_email_email_attachment_id_fkey") =>
        {
            DocumentError::EmailAttachmentNotFound
        }
        _ => super::map_sqlx_error(error),
    }
}

/// Serializes first-time creates of the same `(owner, sha)` email document.
///
/// Callers should try unlocked reuse first. This lock is only needed when a
/// concurrent import might insert the first document for this key.
#[tracing::instrument(skip(transaction))]
pub async fn reuse_email_document(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    owner: &str,
    sha: &str,
    email_attachment_id: uuid::Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query!(
        r#"SELECT pg_advisory_xact_lock(hashtext($1), hashtext($2))"#,
        owner,
        sha,
    )
    .execute(transaction.as_mut())
    .await?;

    if let Some(document_id) =
        find_document_id_for_email_attachment(&mut **transaction, email_attachment_id).await?
    {
        return Ok(Some(document_id));
    }

    if let Some(document_id) = find_live_email_document_id_by_sha(transaction, owner, sha).await?
        && link_live_document_email(transaction, &document_id, email_attachment_id).await?
    {
        return Ok(Some(document_id));
    }

    Ok(None)
}

/// Inserts a new `Document` row and its associated create records.
///
/// Does not link email attachments. Callers that need that belong on
/// [`documents_core::ports::DocumentRepo::import_email_attachment_document`].
#[tracing::instrument(skip(transaction, registrar, args, share_permission), err)]
pub async fn insert_new_document<B: BotFacts>(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    registrar: &OwnedEntityRegistrar<B>,
    args: CreateDocumentRepoArgs,
    share_permission: &SharePermissionV2,
) -> Result<DocumentMetadata, DocumentError> {
    let CreateDocumentRepoArgs { owner, document } = args;
    let NewDocument {
        id,
        sha,
        document_name,
        file_type,
        project_id,
        team_id,
        share_with_team,
        created_at: provided_created_at,
        updated_at: provided_updated_at,
        sub_type: requested_sub_type,
        skip_history,
        initial_link_share: _,
    } = document;

    let now = chrono::Utc::now();
    let created_at = provided_created_at.as_ref().unwrap_or(&now);
    let updated_at = provided_updated_at.as_ref().unwrap_or(created_at);

    let project_name: Option<String> = if let Some(ref proj_id) = project_id {
        sqlx::query_scalar!(
            r#"SELECT name FROM "Project" WHERE id = $1"#,
            &proj_id.to_string(),
        )
        .fetch_optional(&mut **transaction)
        .await
        .map_err(super::map_sqlx_error)?
    } else {
        None
    };

    let document_id = insert_document_row(
        transaction,
        id.as_ref(),
        &owner,
        &document_name,
        file_type,
        project_id.as_ref(),
        created_at,
        updated_at,
    )
    .await?;

    let sub_type: Option<DocumentSubType> =
        set_document_sub_type(transaction, &document_id, requested_sub_type)
            .await
            .map_err(super::map_sqlx_error)?;

    if sub_type == Some(DocumentSubType::Task)
        && let Some(team_id) = team_id.as_ref()
    {
        allocate_team_task_number(transaction, team_id, &document_id)
            .await
            .map_err(super::map_sqlx_error)?;
    }

    let document_version =
        set_document_version(transaction, &document_id, file_type, sha, created_at)
            .await
            .map_err(super::map_sqlx_error)?;

    set_share_permission(transaction, &document_id, share_permission)
        .await
        .map_err(super::map_sqlx_error)?;

    if !skip_history {
        insert_history(transaction, &document_id, owner.as_user(), created_at)
            .await
            .map_err(super::map_sqlx_error)?;
    }

    registrar
        .register_owned_entity(
            transaction,
            NewEntityRecord::new(document_id, RegisteredEntityType::Document, owner.clone()),
        )
        .await
        .map_err(|error| DocumentError::Internal(error.into()))?;

    if let Some(project_id) = project_id.as_ref() {
        entity_access_db_utils::project_grants::refuse_filing(
            transaction,
            &document_id,
            entity_kind::EntityType::Document,
            project_id,
        )
        .await
        .map_err(super::map_sqlx_error)?;
    }

    if share_with_team {
        let document_id_string = document_id.to_string();
        let entity = entity_kind::EntityType::Document.with_entity_str(&document_id_string);
        team_share::initialize(transaction, &entity, TeamShareCreation::ExplicitTask)
            .await
            .map_err(|error| match error.current_context() {
                TeamShareError::InvalidState => DocumentError::BadRequest(
                    "document owner does not belong to a team".to_string(),
                ),
                _ => DocumentError::Internal(error.into()),
            })?;
    }

    Ok(DocumentMetadata::new_document(
        &document_id.to_string(),
        document_version.id,
        owner,
        &document_name,
        file_type,
        &document_version.sha,
        None,
        None,
        None,
        project_id.map(|s| s.to_string()).as_deref(),
        project_name.as_deref(),
        document_version.created_at,
        document_version.updated_at,
        sub_type,
    ))
}
