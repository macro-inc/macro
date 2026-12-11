//! Query for document access level.

use crate::sql_types::AccessLevel;
#[cfg(test)]
mod test;

#[cfg(feature = "explain_binary")]
use crate::pg_access_repo::queries::list_entity_access_grants;
use crate::pg_access_repo::queries::{PublicLinks, SourceIds};
#[cfg(feature = "explain_binary")]
use entity_access_core::models::AccessGrant;
use entity_access_core::models::AccessLevel as DomainAccessLevel;
#[cfg(feature = "explain_binary")]
use entity_kind::EntityType;
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use sqlx::PgPool;
use std::{collections::HashMap, str::FromStr};

/// Get the highest access level a user has for a document.
///
/// A link share (public or team) grants nothing on a document whose id anyone
/// can work out without being given it (the SQL function
/// `document_id_is_guessable`): holding such an id is no evidence that the
/// owner shared the link.
#[tracing::instrument(err, skip(pool, source_ids, user_id))]
pub async fn get_document_access(
    pool: &PgPool,
    document_id: &uuid::Uuid,
    source_ids: &SourceIds,
    user_id: Option<&MacroUserId<Lowercase<'_>>>,
) -> Result<Option<DomainAccessLevel>, sqlx::Error> {
    document_access(pool, document_id, source_ids, user_id, PublicLinks::Grant).await
}

/// The highest level a signed-in user holds on a document through a
/// relationship with it, as [`get_document_access`] decides it with
/// anyone-with-the-link shares left out, including those of a parent
/// document whose discussion attaches it.
#[tracing::instrument(err, skip(pool, source_ids, user_id))]
pub async fn get_document_relationship_access(
    pool: &PgPool,
    document_id: &uuid::Uuid,
    source_ids: &SourceIds,
    user_id: &MacroUserId<Lowercase<'_>>,
) -> Result<Option<DomainAccessLevel>, sqlx::Error> {
    document_access(
        pool,
        document_id,
        source_ids,
        Some(user_id),
        PublicLinks::Ignore,
    )
    .await
}

async fn document_access(
    pool: &PgPool,
    document_id: &uuid::Uuid,
    source_ids: &SourceIds,
    user_id: Option<&MacroUserId<Lowercase<'_>>>,
    public_links: PublicLinks,
) -> Result<Option<DomainAccessLevel>, sqlx::Error> {
    // Check share permission access only
    if source_ids.0.is_empty() {
        if public_links == PublicLinks::Ignore {
            return Ok(None);
        }
        let access_level = sqlx::query_scalar!(
            r#"
            SELECT
                share_permission."linkShareAccessLevel" AS "access_level!: AccessLevel"
            FROM "SharePermission" share_permission
            JOIN "DocumentPermission" document_permission
              ON document_permission."sharePermissionId" = share_permission.id
            WHERE share_permission."linkShare" = 'PUBLIC'
              AND share_permission."linkShareAccessLevel" IS NOT NULL
              AND document_permission."documentId" = $1
              AND NOT EXISTS (
                  SELECT 1
                  FROM "Document" document
                  WHERE document.id = document_permission."documentId"
                    AND document_id_is_guessable(document.id, document.owner)
              )
            "#,
            &document_id.to_string()
        )
        .fetch_optional(pool)
        .await
        .map(|value| value.map(DomainAccessLevel::from))?;

        return Ok(access_level);
    }

    // A separate statement on purpose: an owner grant settles the result, and
    // planning the union below costs more than executing it.
    let is_direct_owner = sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1
            FROM entity_access
            WHERE entity_id = $1
              AND entity_type = 'document'
              AND source_id = ANY($2)
              AND access_level = 'owner'
        ) AS "is_direct_owner!"
        "#,
        document_id,
        &source_ids.0,
    )
    .fetch_one(pool)
    .await?;

    if is_direct_owner {
        return Ok(Some(DomainAccessLevel::Owner));
    }

    let user_id_str = user_id.map(AsRef::as_ref).unwrap_or("");

    let all_level_strings: Vec<Option<String>> = sqlx::query_scalar!(
        r#"
        SELECT access_level FROM (
            -- Source 1: entity_access source_id match
            SELECT
                access_level::text FROM entity_access
            WHERE entity_id = $1
            AND entity_type = 'document'
            AND source_id = ANY($2)

            UNION ALL
            -- Source 2: document link share permission, unless the id is one
            -- anyone can work out (`document_id_is_guessable`)
            SELECT
                share_permission."linkShareAccessLevel"::text AS access_level
            FROM "Document" document
            JOIN "DocumentPermission" document_permission
              ON document_permission."documentId" = document.id
            JOIN "SharePermission" share_permission
              ON share_permission.id = document_permission."sharePermissionId"
            WHERE document.id = $3
              AND share_permission."linkShareAccessLevel" IS NOT NULL
              AND document_id_is_guessable(document.id, document.owner) IS NOT TRUE
              AND (
                  (share_permission."linkShare" = 'PUBLIC' AND $5::boolean)
                  OR (
                      share_permission."linkShare" = 'TEAM'
                      AND EXISTS (
                          SELECT 1
                          FROM owner_team(document.owner) owner_team
                          WHERE owner_team.team_id::text = ANY($2)
                      )
                  )
              )

            UNION ALL
            -- Source 3: email-attachment documents inherit access from any
            -- linked thread the caller can reach. Owning or being delegated
            -- the thread's inbox (macro_user_links) grants Edit, mirroring
            -- calendar-event delegation. A thread-level entity_access grant
            -- inherits as View regardless of its level: a SHA-deduped document
            -- can back attachments in other threads with different audiences,
            -- so a per-thread share must not confer write access to it.
            SELECT CASE
                WHEN l.macro_id = $4
                  OR EXISTS (
                      SELECT 1
                      FROM macro_user_links mul
                      WHERE mul.link_id = l.id
                        AND mul.primary_macro_id = $4
                  )
                THEN 'edit'
                ELSE 'view'
            END AS access_level
            FROM document_email de
            JOIN email_attachments ea ON ea.id = de.email_attachment_id
            JOIN email_messages em ON em.id = ea.message_id
            JOIN email_threads t ON t.id = em.thread_id
            JOIN email_links l ON l.id = t.link_id
            WHERE de.document_id = $3
              AND (
                  l.macro_id = $4
                  OR EXISTS (
                      SELECT 1
                      FROM macro_user_links mul
                      WHERE mul.link_id = l.id
                        AND mul.primary_macro_id = $4
                  )
                  OR EXISTS (
                      SELECT 1
                      FROM entity_access thread_access
                      WHERE thread_access.entity_id = t.id
                        AND thread_access.entity_type = 'email_thread'
                        AND thread_access.source_id = ANY($2)
                  )
              )

            UNION ALL
            -- Source 4: a file attached to a document discussion is visible to
            -- current viewers of that document. Removing the attachment, the
            -- discussion, or the parent grant removes this path; it never
            -- shares the parent itself.
            SELECT 'view' AS access_level
            FROM comms_attachments a
            JOIN comms_messages m ON m.id = a.message_id
            JOIN comms_message_threads mt ON mt.root_id = COALESCE(m.thread_id, m.id)
            JOIN "Document" parent_doc
              ON m.parent_entity_type = 'document' AND parent_doc.id = m.parent_entity_id
            LEFT JOIN "DocumentPermission" dp ON dp."documentId" = parent_doc.id
            LEFT JOIN "SharePermission" sp ON sp.id = dp."sharePermissionId"
            WHERE a.entity_type = 'document'
              AND a.entity_id = $3
              AND m.deleted_at IS NULL
              AND mt.deleted_at IS NULL
              AND parent_doc."deletedAt" IS NULL
              AND (
                  parent_doc.owner = $4
                  OR EXISTS (
                      SELECT 1
                      FROM entity_access pa
                      WHERE pa.entity_type = 'document'
                        AND pa.entity_id::text = parent_doc.id
                        AND pa.source_id = ANY($2)
                  )
                  OR (
                      sp."linkShareAccessLevel" IS NOT NULL
                      AND document_id_is_guessable(parent_doc.id, parent_doc.owner) IS NOT TRUE
                      AND (
                          (sp."linkShare" = 'PUBLIC' AND $5::boolean)
                          OR (
                              sp."linkShare" = 'TEAM'
                              AND EXISTS (
                                  SELECT 1
                                  FROM owner_team(parent_doc.owner) tu
                                  WHERE tu.team_id::text = ANY($2)
                              )
                          )
                      )
                  )
              )
        ) AS combined_access
        "#,
        document_id,
        &source_ids.0,
        &document_id.to_string(),
        user_id_str,
        public_links.grants(),
    )
    .fetch_all(pool)
    .await?;

    let highest_level = all_level_strings
        .iter()
        .filter_map(|opt| {
            opt.as_ref()
                .and_then(|s| DomainAccessLevel::from_str(s).ok())
        })
        .max();

    Ok(highest_level)
}

/// The highest access level a signed-in user has on each of many documents,
/// in one statement.
///
/// Gives each document the answer [`get_document_access`] gives it, from the
/// same four sources; documents the user cannot reach are left out. A project
/// read checks every task it holds, and one statement per task at two round
/// trips each was most of its time. `source_ids` must be the user's own
/// (from [`get_user_source_ids`](super::get_user_source_ids)), which always
/// include the user id: the anonymous public-link-only check stays in
/// [`get_document_access`].
#[tracing::instrument(err, skip_all, fields(document_count = document_ids.len()))]
pub async fn get_documents_access(
    pool: &PgPool,
    document_ids: &[uuid::Uuid],
    source_ids: &SourceIds,
    user_id: &MacroUserId<Lowercase<'_>>,
) -> Result<HashMap<uuid::Uuid, DomainAccessLevel>, sqlx::Error> {
    let mut highest: HashMap<uuid::Uuid, DomainAccessLevel> = HashMap::new();
    if document_ids.is_empty() {
        return Ok(highest);
    }
    // Its cost follows the caller's source ids (one per channel and team), which
    // no caller bounds, so bound the statement. The services' pools set no timeout.
    let mut transaction = pool.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '5s'")
        .execute(&mut *transaction)
        .await?;
    let rows = sqlx::query_file!(
        "src/pg_access_repo/queries/document_access/documents_access.sql",
        document_ids,
        &source_ids.0,
        user_id.as_ref(),
    )
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;

    for row in rows {
        let access_level: DomainAccessLevel = row.access_level.into();
        highest
            .entry(row.document_id)
            .and_modify(|level| *level = (*level).max(access_level))
            .or_insert(access_level);
    }
    Ok(highest)
}

#[cfg(feature = "explain_binary")]
#[tracing::instrument(err, skip(pool, source_ids, user_id))]
pub async fn explain_document_access(
    pool: &PgPool,
    document_id: &uuid::Uuid,
    source_ids: &SourceIds,
    user_id: Option<&MacroUserId<Lowercase<'_>>>,
) -> Result<Vec<AccessGrant>, sqlx::Error> {
    let mut grants =
        list_entity_access_grants(pool, document_id, EntityType::Document, source_ids).await?;
    grants.extend(explain_document_link_shares(pool, document_id, source_ids).await?);

    if let Some(user_id) = user_id {
        grants.extend(
            explain_document_email_attachments(pool, document_id, source_ids, user_id).await?,
        );
    }

    Ok(grants)
}

#[cfg(feature = "explain_binary")]
async fn explain_document_link_shares(
    pool: &PgPool,
    document_id: &uuid::Uuid,
    source_ids: &SourceIds,
) -> Result<Vec<AccessGrant>, sqlx::Error> {
    let document_id_str = document_id.to_string();
    let mut grants = Vec::new();

    let public_levels = sqlx::query_scalar!(
        r#"
        SELECT
            share_permission."linkShareAccessLevel" AS "access_level!: AccessLevel"
        FROM "SharePermission" share_permission
        JOIN "DocumentPermission" document_permission
          ON document_permission."sharePermissionId" = share_permission.id
        WHERE share_permission."linkShare" = 'PUBLIC'
          AND share_permission."linkShareAccessLevel" IS NOT NULL
          AND document_permission."documentId" = $1
          AND NOT EXISTS (
              SELECT 1
              FROM "Document" document
              WHERE document.id = document_permission."documentId"
                AND document_id_is_guessable(document.id, document.owner)
          )
        "#,
        &document_id_str
    )
    .fetch_all(pool)
    .await
    .map(|value| {
        value
            .into_iter()
            .map(DomainAccessLevel::from)
            .collect::<Vec<_>>()
    })?;

    grants.extend(
        public_levels
            .into_iter()
            .map(|access_level| AccessGrant::PublicLink { access_level }),
    );

    if source_ids.0.is_empty() {
        return Ok(grants);
    }

    let team_rows = sqlx::query!(
        r#"
        SELECT
            share_permission."linkShareAccessLevel" AS "access_level!: AccessLevel",
            owner_team.team_id AS "owner_team_id!"
        FROM "Document" document
        JOIN "DocumentPermission" document_permission
          ON document_permission."documentId" = document.id
        JOIN "SharePermission" share_permission
          ON share_permission.id = document_permission."sharePermissionId"
        JOIN owner_team(document.owner) owner_team
          ON owner_team.team_id::text = ANY($2)
        WHERE document.id = $1
          AND share_permission."linkShare" = 'TEAM'
          AND share_permission."linkShareAccessLevel" IS NOT NULL
          AND document_id_is_guessable(document.id, document.owner) IS NOT TRUE
        "#,
        &document_id_str,
        &source_ids.0,
    )
    .fetch_all(pool)
    .await?;

    grants.extend(team_rows.into_iter().map(|row| AccessGrant::TeamLink {
        access_level: row.access_level.into(),
        owner_team_id: row.owner_team_id,
    }));

    Ok(grants)
}

#[cfg(feature = "explain_binary")]
async fn explain_document_email_attachments(
    pool: &PgPool,
    document_id: &uuid::Uuid,
    source_ids: &SourceIds,
    user_id: &MacroUserId<Lowercase<'_>>,
) -> Result<Vec<AccessGrant>, sqlx::Error> {
    let user_id_str = user_id.as_ref();
    let rows = sqlx::query!(
        r#"
        SELECT
            t.id AS thread_id,
            CASE
                WHEN l.macro_id = $3 THEN 'inbox_owner'
                WHEN EXISTS (
                    SELECT 1
                    FROM macro_user_links mul
                    WHERE mul.link_id = l.id
                      AND mul.primary_macro_id = $3
                ) THEN 'inbox_delegate'
                ELSE 'thread_grant'
            END AS "reason!"
        FROM document_email de
        JOIN email_attachments ea ON ea.id = de.email_attachment_id
        JOIN email_messages em ON em.id = ea.message_id
        JOIN email_threads t ON t.id = em.thread_id
        JOIN email_links l ON l.id = t.link_id
        WHERE de.document_id = $1
          AND (
              l.macro_id = $3
              OR EXISTS (
                  SELECT 1
                  FROM macro_user_links mul
                  WHERE mul.link_id = l.id
                    AND mul.primary_macro_id = $3
              )
              OR EXISTS (
                  SELECT 1
                  FROM entity_access thread_access
                  WHERE thread_access.entity_id = t.id
                    AND thread_access.entity_type = 'email_thread'
                    AND thread_access.source_id = ANY($2)
              )
          )
        "#,
        &document_id.to_string(),
        &source_ids.0,
        user_id_str,
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| {
            AccessGrant::email_attachment_reason(&row.reason).map(|reason| {
                AccessGrant::EmailAttachmentThread {
                    thread_id: row.thread_id,
                    reason,
                }
            })
        })
        .collect())
}

/// Historical document ids are not UUIDs and cannot occur in `entity_access`
/// rows. Their ownership, link grants, channel grants, and project grants still
/// live in the ordinary document and share tables.
#[tracing::instrument(err, skip(pool, source_ids, user_id))]
pub async fn get_legacy_document_access(
    pool: &PgPool,
    document_id: &str,
    source_ids: &SourceIds,
    user_id: Option<&MacroUserId<Lowercase<'_>>>,
) -> Result<Option<DomainAccessLevel>, sqlx::Error> {
    let levels = sqlx::query_scalar!(
        r#"
        WITH RECURSIVE parent_projects AS (
            SELECT p.id, p."parentId", p."userId"
            FROM "Project" p
            JOIN "Document" d ON d."projectId" = p.id
            WHERE d.id = $1 AND d."deletedAt" IS NULL AND p."deletedAt" IS NULL
            UNION
            SELECT p.id, p."parentId", p."userId"
            FROM "Project" p
            JOIN parent_projects child ON p.id = child."parentId"
            WHERE p."deletedAt" IS NULL
        ), document_permissions AS (
            SELECT d.owner, sp.id, sp."linkShare", sp."linkShareAccessLevel"
            FROM "Document" d
            LEFT JOIN "DocumentPermission" dp ON dp."documentId" = d.id
            LEFT JOIN "SharePermission" sp ON sp.id = dp."sharePermissionId"
            WHERE d.id = $1 AND d."deletedAt" IS NULL
        )
        SELECT 'owner'::text AS "level!" FROM document_permissions WHERE owner = $2
        UNION ALL
        SELECT "linkShareAccessLevel"::text FROM document_permissions p
        WHERE "linkShareAccessLevel" IS NOT NULL
          AND (
              "linkShare" = 'PUBLIC'
              OR (
                  "linkShare" = 'TEAM'
                  AND EXISTS (
                      SELECT 1 FROM owner_team(p.owner) t
                      WHERE t.team_id::text = ANY($3)
                  )
              )
          )
        UNION ALL
        SELECT c.access_level::text FROM document_permissions p
        JOIN "ChannelSharePermission" c ON c.share_permission_id = p.id
        WHERE c.channel_id = ANY($3)
        UNION ALL
        SELECT 'edit'::text FROM parent_projects WHERE "userId" = $2
        UNION ALL
        SELECT a.access_level::text FROM entity_access a
        JOIN parent_projects p ON a.entity_id::text = p.id
        WHERE a.entity_type = 'project' AND a.source_id = ANY($3)
        "#,
        document_id,
        user_id.map(AsRef::as_ref),
        &source_ids.0,
    )
    .fetch_all(pool)
    .await?;
    Ok(levels
        .iter()
        .filter_map(|level| DomainAccessLevel::from_str(level).ok())
        .max())
}
