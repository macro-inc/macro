use super::*;
use email_core::mailbox::unlisted_recheck::{
    BatchProgress, Candidate, LinkRecheck, UnlistedRecheckRepository,
};

#[cfg(test)]
mod test;

impl UnlistedRecheckRepository for PgMailboxSync {
    async fn outlook_links(&self) -> Result<Vec<Uuid>, MailboxError> {
        sqlx::query_scalar!(
            r#"
            SELECT
                id
            FROM
                email_links
            WHERE
                provider = $1::text::email_user_provider_enum
            ORDER BY
                created_at,
                id
            "#,
            self.provider.as_str(),
        )
        .fetch_all(&self.db)
        .await
        .map_err(db_error)
    }

    async fn link_recheck(&self, link_id: Uuid) -> Result<LinkRecheck, MailboxError> {
        let Some(link) = sqlx::query!(
            r#"
            SELECT
                l.provider = $2::text::email_user_provider_enum AS "provider_matches!",
                l.is_sync_active
                AND NOT l.needs_reauth
                AND l.mailbox_unavailable_at IS NULL AS "active!",
                l.sync_generation,
                l.grant_generation,
                c.recoverable_folder_ids,
                COALESCE(c.initial_complete, false) AS "catalog_complete!",
                EXISTS (
                    SELECT
                        1
                    FROM
                        email_sync_streams s
                    WHERE
                        s.link_id = l.id
                        AND s.generation = l.sync_generation
                        AND s.kind IN ('folder_catalog', 'mail_folder')
                        AND NOT s.initial_complete)
                OR EXISTS (
                    SELECT
                        1
                    FROM
                        email_message_reconciliation q
                    WHERE
                        q.link_id = l.id
                        AND q.generation = l.sync_generation
                        AND q.is_import
                        AND q.available_at <> 'infinity') AS "importing!"
            FROM
                email_links l
                LEFT JOIN email_sync_streams c ON c.link_id = l.id
                    AND c.generation = l.sync_generation
                    AND c.kind = 'folder_catalog'
            WHERE
                l.id = $1
            "#,
            link_id,
            self.provider.as_str(),
        )
        .fetch_optional(&self.db)
        .await
        .map_err(db_error)?
        else {
            return Ok(LinkRecheck::NotOutlook);
        };
        if !link.provider_matches {
            return Ok(LinkRecheck::NotOutlook);
        }
        if !link.active {
            return Ok(LinkRecheck::Inactive);
        }
        let Some(recoverable) = link
            .recoverable_folder_ids
            .filter(|_| link.catalog_complete)
        else {
            return Ok(LinkRecheck::Undiscovered);
        };
        if link.importing {
            return Ok(LinkRecheck::Importing);
        }
        let due = |candidates| LinkRecheck::Due {
            mailbox: MailboxKey {
                link_id,
                sync_generation: link.sync_generation,
                grant_generation: link.grant_generation,
            },
            candidates,
        };
        // Walks the folder index one distinct folder at a time, so the cost
        // follows the link's folders rather than its messages, and keeps those
        // the catalog does not list.
        let unlisted = sqlx::query_scalar!(
            r#"
            WITH RECURSIVE folders AS (
                (
                    SELECT
                        provider_folder_id AS id
                    FROM
                        email_messages
                    WHERE
                        link_id = $1
                        AND provider_folder_id IS NOT NULL
                    ORDER BY
                        provider_folder_id
                    LIMIT 1)
                UNION ALL
                SELECT
                    next.id
                FROM
                    folders
                    CROSS JOIN LATERAL (
                        SELECT
                            m.provider_folder_id AS id
                        FROM
                            email_messages m
                        WHERE
                            m.link_id = $1
                            AND m.provider_folder_id IS NOT NULL
                            AND m.provider_folder_id > folders.id
                        ORDER BY
                            m.provider_folder_id
                        LIMIT 1) next
)
            SELECT
                folders.id AS "id!"
            FROM
                folders
            WHERE
                NOT EXISTS (
                    SELECT
                        1
                    FROM
                        email_mailbox_folders f
                    WHERE
                        f.link_id = $1
                        AND f.provider_id = folders.id
                        AND f.deleted_at IS NULL)
            "#,
            link_id,
        )
        .fetch_all(&self.db)
        .await
        .map_err(db_error)?;
        if unlisted.is_empty() {
            return Ok(due(Vec::new()));
        }
        let mut tx = self.begin().await.map_err(db_error)?;
        // A generic plan cannot prove the folder list keeps out NULL folders,
        // so it walks every message of the link; a custom plan reads only the
        // listed folders through the folder index.
        sqlx::query!("SET LOCAL plan_cache_mode = force_custom_plan")
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        let candidates = sqlx::query!(
            r#"
            SELECT
                m.id,
                m.provider_folder_id = ANY ($3) AS "recoverable!"
            FROM
                email_messages m
            WHERE
                m.link_id = $1
                AND m.provider_folder_id IS NOT NULL
                AND m.provider_folder_id = ANY ($2)
                AND m.provider_id IS NOT NULL
                AND NOT COALESCE((m.mailbox_state ->> 'provider_missing')::boolean, false)
            ORDER BY
                m.provider_folder_id = ANY ($3) DESC,
                m.id
            "#,
            link_id,
            &unlisted,
            &recoverable,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|row| Candidate {
            message_id: row.id,
            recoverable: row.recoverable,
        })
        .collect();
        tx.commit().await.map_err(db_error)?;
        Ok(due(candidates))
    }

    async fn queue_batch(
        &self,
        mailbox: MailboxKey,
        message_ids: &[Uuid],
    ) -> Result<Option<Vec<String>>, MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        // The link lock orders this after catalog commits and page commits, as
        // a folder re-import's recheck is.
        let current = sqlx::query_scalar!(
            r#"
            SELECT
                id
            FROM
                email_links
            WHERE
                id = $1
                AND provider = $4::text::email_user_provider_enum
                AND sync_generation = $2
                AND grant_generation = $3
                AND is_sync_active
                AND NOT needs_reauth
                AND mailbox_unavailable_at IS NULL
            FOR UPDATE
            "#,
            mailbox.link_id,
            mailbox.sync_generation,
            mailbox.grant_generation,
            self.provider.as_str(),
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?;
        if current.is_none() {
            return Ok(None);
        }
        // A message settled, moved into a listed folder or deleted since the
        // candidates were read is left out. A row already queued is read again,
        // as a folder re-import's recheck does.
        let queued = sqlx::query_scalar!(
            r#"
            INSERT INTO email_message_reconciliation (link_id, generation, provider_id, is_import, provider)
            SELECT
                m.link_id,
                $2,
                m.provider_id,
                TRUE,
                $4::text::email_user_provider_enum
            FROM
                email_messages m
            WHERE
                m.id = ANY ($3)
                AND m.link_id = $1
                AND m.provider_id IS NOT NULL
                AND m.provider_folder_id IS NOT NULL
                AND NOT COALESCE((m.mailbox_state ->> 'provider_missing')::boolean, false)
                AND NOT EXISTS (
                    SELECT
                        1
                    FROM
                        email_mailbox_folders f
                    WHERE
                        f.link_id = m.link_id
                        AND f.provider_id = m.provider_folder_id
                        AND f.deleted_at IS NULL)
            ON CONFLICT (link_id, generation, provider_id)
                DO UPDATE SET
                    revision = email_message_reconciliation.revision + 1,
                    available_at = now()
            RETURNING
                provider_id
            "#,
            mailbox.link_id,
            mailbox.sync_generation,
            message_ids,
            self.provider.as_str(),
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok(Some(queued))
    }

    async fn batch_progress(
        &self,
        mailbox: MailboxKey,
        provider_ids: &[String],
    ) -> Result<BatchProgress, MailboxError> {
        let row = sqlx::query!(
            r#"
            SELECT
                l.is_sync_active
                AND NOT l.needs_reauth
                AND l.mailbox_unavailable_at IS NULL
                AND l.sync_generation = $2 AS "current!",
                queue.pending AS "pending!",
                queue.abandoned AS "abandoned!",
                (
                    SELECT
                        count(*)
                    FROM
                        email_messages m
                    WHERE
                        m.link_id = l.id
                        AND m.provider_id = ANY ($3)
                        AND COALESCE((m.mailbox_state ->> 'provider_missing')::boolean, false)) AS "settled!"
            FROM
                email_links l
                CROSS JOIN LATERAL (
                    SELECT
                        count(*) FILTER (WHERE q.available_at <> 'infinity') AS pending,
                        count(*) FILTER (WHERE q.available_at = 'infinity') AS abandoned
                    FROM
                        email_message_reconciliation q
                    WHERE
                        q.link_id = l.id
                        AND q.generation = $2
                        AND q.provider_id = ANY ($3)) queue
            WHERE
                l.id = $1
            "#,
            mailbox.link_id,
            mailbox.sync_generation,
            provider_ids,
        )
        .fetch_optional(&self.db)
        .await
        .map_err(db_error)?;
        Ok(match row {
            Some(row) if !row.current => BatchProgress::Interrupted,
            Some(row) if row.pending > 0 => BatchProgress::Running {
                pending: row.pending,
            },
            Some(row) => BatchProgress::Done {
                settled: row.settled,
                abandoned: row.abandoned,
            },
            None => BatchProgress::Interrupted,
        })
    }
}
