use super::*;
use email_api_client_core::models::FolderRole;
use tracing::Instrument;

impl PgMailboxSync {
    pub(super) async fn claim_catalog_lease(
        &self,
        lease_id: Uuid,
    ) -> Result<SyncClaim<CatalogLease>, MailboxError> {
        let mut tx = self.begin_claim().await?;
        let started = std::time::Instant::now();
        let window = self
            .lock_stream_window(&mut tx, super::claims::StreamWork::Catalog)
            .await?;
        let window_ms = super::claims::elapsed_ms(started);
        if window.ids.is_empty() {
            tx.commit().await.map_err(db_error)?;
            self.empty_window("folder_catalog", window.maintained, window_ms);
            return Ok(SyncClaim::Idle);
        }
        // Only a slow empty window has a span (`empty_window`); a nonempty
        // maintained window is work even when it does not produce a provider
        // lease.
        let claim_span = tracing::info_span!(
            "email.mailbox.claim",
            mailbox.provider = self.provider.as_str(),
            mailbox.work = "folder_catalog",
            mailbox.window_rows =
                i64::try_from(window.ids.len()).map_err(|_| MailboxError::Persistence)?,
            mailbox.window_maintained = window.maintained,
            mailbox.window_ms = window_ms,
            mailbox.link_id = tracing::field::Empty,
            mailbox.outcome = tracing::field::Empty,
            otel.status_code = tracing::field::Empty,
        );
        let result: Result<SyncClaim<CatalogLease>, MailboxError> = async {
            let row = sqlx::query!(
                r#"
            WITH keys AS MATERIALIZED (
                SELECT unnest($1::uuid[]) AS id
            ), candidate AS MATERIALIZED (
                SELECT s.id FROM keys k
                -- Keep one PK probe per held key, never a whole due-index scan.
                CROSS JOIN LATERAL (
                    SELECT s.id, s.next_run_at, s.provider_retry_at, s.lease_until
                    FROM email_sync_streams s JOIN email_links l ON l.id = s.link_id
                    WHERE s.id = k.id AND s.kind = 'folder_catalog'
                    AND s.parked_at IS NULL
                    AND s.provider = $3::text::email_user_provider_enum
                    AND l.provider = s.provider AND l.sync_generation = s.generation
                    -- Outlook discovery takes a link flagged `needs_reauth`: it
                    -- is the probe that asks for a token again, and the token
                    -- that works clears the flag and resumes the others. IMAP
                    -- waits for a reconnect instead of retrying a rejected login.
                    AND l.is_sync_active AND (NOT l.needs_reauth OR s.provider = 'OUTLOOK')
                    AND GREATEST(s.next_run_at,
                        COALESCE(s.provider_retry_at, '-infinity'::timestamptz),
                        COALESCE(s.lease_until, '-infinity'::timestamptz)) <= now()
                    LIMIT 1
                ) s
                ORDER BY GREATEST(s.next_run_at,
                        COALESCE(s.provider_retry_at, '-infinity'::timestamptz),
                        COALESCE(s.lease_until, '-infinity'::timestamptz)), s.id
                LIMIT 1
            )
            UPDATE email_sync_streams s
            SET lease_id = $2, lease_until = now() + interval '3 minutes',
                lease_started_at = clock_timestamp(),
                leased_notification_revision = s.notification_revision,
                provider_retry_at = NULL, fence = s.fence + 1
            FROM candidate c, email_links l WHERE s.id = c.id AND l.id = s.link_id
            RETURNING s.id, s.link_id, s.generation, l.grant_generation, s.fence
            "#,
                &window.ids,
                lease_id,
                self.provider.as_str(),
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_error)?;
            tx.commit().await.map_err(db_error)?;
            Ok(match row {
                Some(row) => SyncClaim::Acquired(CatalogLease {
                    id: row.id,
                    mailbox: MailboxKey {
                        link_id: row.link_id,
                        sync_generation: row.generation,
                        grant_generation: row.grant_generation,
                    },
                    lease_id,
                    fence: row.fence,
                }),
                None if window.maintained > 0 => SyncClaim::Progress,
                None => SyncClaim::Idle,
            })
        }
        .instrument(claim_span.clone())
        .await;
        let outcome = match &result {
            Ok(SyncClaim::Acquired(lease)) => {
                claim_span.record(
                    "mailbox.link_id",
                    tracing::field::display(lease.mailbox.link_id),
                );
                "acquired"
            }
            Ok(SyncClaim::Progress) => "progress",
            Ok(SyncClaim::Idle) => "idle",
            Err(_) => {
                claim_span.record("otel.status_code", "ERROR");
                "failed"
            }
        };
        claim_span.record("mailbox.outcome", outcome);
        result
    }

    pub(super) async fn commit_catalog_lease(
        &self,
        lease: &CatalogLease,
        folders: &[MailFolder],
        recoverable: Option<&[ProviderId]>,
    ) -> Result<Option<ImportCompleted>, MailboxError> {
        let recoverable: Option<Vec<String>> =
            recoverable.map(|ids| ids.iter().map(|id| id.as_str().to_owned()).collect());
        let mut tx = self.begin().await.map_err(db_error)?;
        // Serialize against disconnect/reconnect before touching the shared catalog.
        let current = sqlx::query!(
            r#"
            SELECT id FROM email_links WHERE id = $1 AND sync_generation = $2
                AND grant_generation = $3 AND is_sync_active FOR UPDATE
        "#,
            lease.mailbox.link_id,
            lease.mailbox.sync_generation,
            lease.mailbox.grant_generation
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?;
        if current.is_none() {
            return Err(MailboxError::Stale);
        }
        let advanced = sqlx::query!(
            r#"
            UPDATE
                email_sync_streams s
            SET
                initial_complete = true,
                last_completed_at = now(),
                recoverable_folder_ids = COALESCE($5::text[], s.recoverable_folder_ids),
                next_run_at = CASE
                    WHEN s.provider = 'IMAP' THEN CASE
                        WHEN s.notification_revision > s.leased_notification_revision THEN now()
                        ELSE now() + interval '5 minutes'
                    END
                    WHEN notified_at > lease_started_at THEN now()
                    ELSE now() + interval '5 minutes'
                END,
                lease_id = NULL,
                lease_until = NULL
            FROM
                email_links l
            WHERE
                s.id = $1 AND s.lease_id = $2 AND s.fence = $3
                AND s.lease_until > now() AND l.id = s.link_id AND s.generation = l.sync_generation
                AND l.is_sync_active AND l.grant_generation = $4
        "#,
            lease.id,
            lease.lease_id,
            lease.fence,
            lease.mailbox.grant_generation,
            recoverable.as_deref(),
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        if advanced.rows_affected() != 1 {
            return Err(MailboxError::Stale);
        }
        let old_trash = sqlx::query_scalar!(r#"
            WITH RECURSIVE trash(provider_id) AS (
                SELECT provider_id FROM email_mailbox_folders WHERE link_id=$1 AND role='trash' AND deleted_at IS NULL
                UNION
                SELECT f.provider_id FROM email_mailbox_folders f JOIN trash t ON f.parent_id=t.provider_id
                WHERE f.link_id=$1 AND f.deleted_at IS NULL
            ) SELECT provider_id AS "provider_id!" FROM trash
        "#,lease.mailbox.link_id).fetch_all(&mut *tx).await.map_err(db_error)?;
        let mut trash_changes = old_trash
            .iter()
            .cloned()
            .collect::<std::collections::HashSet<_>>();
        for folder in folders {
            if MailFolder::effective_role(folders, Some(&folder.id)) == FolderRole::Trash
                && !trash_changes.remove(folder.id.as_str())
            {
                trash_changes.insert(folder.id.as_str().to_owned());
            }
        }
        let trash_changes = trash_changes.into_iter().collect::<Vec<_>>();
        // A folder Graph listed twice keeps its last listing: one statement
        // cannot upsert a row twice.
        let mut seen = std::collections::HashSet::new();
        let mut listed: Vec<&MailFolder> = folders
            .iter()
            .rev()
            .filter(|folder| seen.insert(folder.id.as_str()))
            .collect();
        listed.reverse();
        let ids: Vec<&str> = listed.iter().map(|folder| folder.id.as_str()).collect();
        let parents: Vec<Option<&str>> = listed
            .iter()
            .map(|folder| folder.parent_id.as_ref().map(ProviderId::as_str))
            .collect();
        let names: Vec<&str> = listed.iter().map(|folder| folder.name.as_str()).collect();
        let roles: Vec<&str> = listed.iter().map(|folder| role_name(folder.role)).collect();
        let item_counts: Vec<Option<i64>> = listed
            .iter()
            .map(|folder| folder.total_items.map(i64::from))
            .collect();
        let sync_enabled: Vec<bool> = listed.iter().map(|folder| folder.sync_enabled).collect();
        let stream_ids: Vec<Uuid> = listed
            .iter()
            .map(|_| macro_uuid::generate_uuid_v7())
            .collect();
        let leads: Vec<f64> = listed
            .iter()
            .map(|folder| f64::from(import_round_lead_seconds(folder.role)))
            .collect();
        // One statement per table for the whole catalog, under the link lock
        // that every webhook and sync write of the mailbox waits on: a
        // statement per folder held it for seconds on a mailbox with thousands
        // of folders. A folder that has not changed is not written again.
        sqlx::query!(
            r#"
            INSERT INTO email_mailbox_folders (link_id,provider_id,parent_id,display_name,role,catalog_generation,total_item_count,sync_enabled)
            SELECT $1,f.provider_id,f.parent_id,f.display_name,f.role,$2,f.total_item_count,f.sync_enabled
            FROM unnest($3::text[],$4::text[],$5::text[],$6::text[],$7::bigint[],$8::bool[])
                AS f(provider_id,parent_id,display_name,role,total_item_count,sync_enabled)
            ON CONFLICT (link_id,provider_id) DO UPDATE SET parent_id = EXCLUDED.parent_id,
                display_name = EXCLUDED.display_name,role = EXCLUDED.role,catalog_generation = EXCLUDED.catalog_generation,deleted_at = NULL,
                total_item_count = EXCLUDED.total_item_count,sync_enabled = EXCLUDED.sync_enabled
            WHERE (email_mailbox_folders.parent_id,email_mailbox_folders.display_name,email_mailbox_folders.role,
                    email_mailbox_folders.deleted_at,email_mailbox_folders.total_item_count,email_mailbox_folders.sync_enabled)
                IS DISTINCT FROM (EXCLUDED.parent_id,EXCLUDED.display_name,EXCLUDED.role,NULL,EXCLUDED.total_item_count,EXCLUDED.sync_enabled)
        "#,
            lease.mailbox.link_id,
            lease.fence,
            &ids as &[&str],
            &parents as &[Option<&str>],
            &names as &[&str],
            &roles as &[&str],
            &item_counts as &[Option<i64>],
            &sync_enabled
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        sqlx::query!(
            r#"
            INSERT INTO email_sync_streams (id,link_id,generation,kind,scope_id,next_run_at)
            SELECT s.id,$1,$2,'mail_folder',s.scope_id,now() - make_interval(secs => s.lead)
            FROM unnest($3::uuid[],$4::text[],$5::float8[],$6::bool[]) AS s(id,scope_id,lead,sync_enabled)
            WHERE s.sync_enabled
            ON CONFLICT (link_id,generation,kind,scope_id) DO NOTHING
        "#,
            lease.mailbox.link_id,
            lease.mailbox.sync_generation,
            &stream_ids,
            &ids as &[&str],
            &leads,
            &sync_enabled
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        // A folder this discovery did not list has left the mailbox. The
        // listing is compared here: a statement that tested every stored folder
        // against the listed ids read the whole array for each folder, and an
        // anti-join against it nested the same way under stale statistics.
        let stored = sqlx::query_scalar!(
            "SELECT provider_id FROM email_mailbox_folders WHERE link_id = $1 AND deleted_at IS NULL",
            lease.mailbox.link_id
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?;
        let unlisted: Vec<String> = stored
            .into_iter()
            .filter(|provider_id| !seen.contains(provider_id.as_str()))
            .collect();
        let deleted = sqlx::query_scalar!(
            r#"
            UPDATE email_mailbox_folders SET deleted_at = now()
            WHERE link_id = $1 AND provider_id = ANY($2)
            RETURNING provider_id
        "#,
            lease.mailbox.link_id,
            &unlisted
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?;
        // Only the discovery that sees a folder leave, or move in or out of
        // Deleted Items, rechecks its stored mail. Rechecking a deleted
        // folder's mail at every discovery would read what Graph already
        // answered every five minutes and revive mail it gave up on.
        let rechecked: Vec<String> = trash_changes.into_iter().chain(deleted).collect();
        sqlx::query!(r#"
            INSERT INTO email_message_reconciliation (link_id,generation,provider_id,is_import)
            SELECT link_id,$2,provider_id,false FROM email_messages
            WHERE link_id = $1 AND provider_folder_id = ANY($3) AND provider_id IS NOT NULL
            ON CONFLICT (link_id,generation,provider_id) DO UPDATE SET revision = email_message_reconciliation.revision + 1,available_at = now(),is_import = false
        "#,lease.mailbox.link_id,lease.mailbox.sync_generation,&rechecked).execute(&mut *tx).await.map_err(db_error)?;
        // Stop polling missing or explicitly paused folders, and their live passes;
        // retained messages are handled by mailbox-wide reconciliation above,
        // not cascaded from folder deletion.
        sqlx::query!(
            r#"
            DELETE FROM email_sync_streams s USING email_mailbox_folders f
            WHERE s.link_id = $1
                AND s.generation = $2
                AND s.kind IN ('mail_folder', 'mail_folder_live')
                AND f.link_id = s.link_id
                AND f.provider_id = s.scope_id
                AND (f.deleted_at IS NOT NULL
                    OR NOT f.sync_enabled)
            "#,
            lease.mailbox.link_id,
            lease.mailbox.sync_generation,
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        // A link marked as having no mailbox has one again: the work its
        // claims skipped meanwhile is due at once.
        let found_mailbox = sqlx::query!(
            "UPDATE email_links SET mailbox_unavailable_at = NULL,updated_at = now() WHERE id = $1 AND mailbox_unavailable_at IS NOT NULL",
            lease.mailbox.link_id
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?
        .rows_affected()
            == 1;
        if found_mailbox {
            super::parked_work_recovery::unpark_link_page(&mut tx, lease.mailbox.link_id, 64)
                .await
                .map_err(db_error)?;
            sqlx::query!(
                r#"
                UPDATE
                    email_sync_streams
                SET
                    next_run_at = GREATEST(now(), provider_retry_at)
                WHERE
                    link_id = $1 AND generation = $2 AND kind <> 'folder_catalog' AND next_run_at > now()
                "#,
                lease.mailbox.link_id,
                lease.mailbox.sync_generation,
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
            sqlx::query!(
                "UPDATE email_mailbox_watch_work SET next_run_at = now(),revision = revision + 1,failures = 0 WHERE link_id = $1",
                lease.mailbox.link_id
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
            sqlx::query!(
                "UPDATE email_mailbox_settings_work SET next_run_at = now() WHERE link_id = $1",
                lease.mailbox.link_id
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        let settled = Self::settle_import(&mut tx, lease.mailbox).await?;
        tx.commit().await.map_err(db_error)?;
        let import_completed = self.finish_settle(settled).await?;
        if found_mailbox {
            super::parked_work_recovery::resume_link(&self.db, lease.mailbox.link_id).await;
        }
        Ok(import_completed)
    }

    pub(super) async fn mark_catalog_without_mailbox(
        &self,
        lease: &CatalogLease,
    ) -> Result<u32, MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        let marked_seconds = sqlx::query_scalar!(
            r#"
            UPDATE email_links l SET mailbox_unavailable_at = COALESCE(l.mailbox_unavailable_at, now()),
                updated_at = CASE WHEN l.mailbox_unavailable_at IS NULL THEN now() ELSE l.updated_at END
            FROM email_sync_streams s
            WHERE s.id = $4 AND s.lease_id = $5 AND s.fence = $6 AND s.lease_until > now()
                AND l.id = s.link_id AND s.generation = l.sync_generation
                AND l.id = $1 AND l.sync_generation = $2 AND l.grant_generation = $3 AND l.is_sync_active
            RETURNING floor(EXTRACT(EPOCH FROM now() - l.mailbox_unavailable_at))::bigint AS "marked_seconds!"
        "#,
            lease.mailbox.link_id,
            lease.mailbox.sync_generation,
            lease.mailbox.grant_generation,
            lease.id,
            lease.lease_id,
            lease.fence
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?
        .ok_or(MailboxError::Stale)?;
        tx.commit().await.map_err(db_error)?;
        Ok(u32::try_from(marked_seconds.max(0)).unwrap_or(u32::MAX))
    }
}

/// Message-label rows one cleanup transaction removes.
const INTERNAL_KEYWORD_BATCH: i64 = 100;
/// Unused catalog labels one catalog pass removes.
const INTERNAL_KEYWORD_LABEL_PAGE: i64 = 500;
/// Cleanup transactions one catalog pass runs.
const INTERNAL_KEYWORD_BATCHES: usize = 20;

impl PgMailboxSync {
    /// Whether an IMAP inbox still has `$` keywords imported as tags.
    pub async fn has_internal_keyword_labels(&self, link_id: Uuid) -> Result<bool, MailboxError> {
        sqlx::query_scalar!(
            r#"
            SELECT
                EXISTS (
                    SELECT
                        1
                    FROM
                        email_labels l
                        JOIN email_links k ON k.id = l.link_id
                    WHERE
                        l.link_id = $1
                        AND k.provider = 'IMAP'
                        AND left(l.provider_label_id, 1) = '$') AS "present!"
            "#,
            link_id,
        )
        .fetch_one(&self.db)
        .await
        .map_err(db_error)
    }

    /// Hold the inbox at the generations its server was checked for: a
    /// reconnect may change the server, so a stale cleanup stops and the next
    /// pass checks again.
    async fn cleanup_still_current(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        mailbox: MailboxKey,
    ) -> Result<bool, MailboxError> {
        Ok(sqlx::query_scalar!(
            r#"
            SELECT
                1 AS "held!"
            FROM
                email_links
            WHERE
                id = $1
                AND provider = 'IMAP'
                AND sync_generation = $2
                AND grant_generation = $3
                AND is_sync_active
            FOR UPDATE
            "#,
            mailbox.link_id,
            mailbox.sync_generation,
            mailbox.grant_generation,
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(db_error)?
        .is_some())
    }

    /// Remove `$` keywords an IMAP inbox imported as tags before they were
    /// recognized as the server's (`$HasAttachment`, Fastmail `$X-ME-*`).
    /// Local rows only: nothing is written to the server. Small transactions,
    /// each pass converging until nothing is left; idempotent.
    #[tracing::instrument(skip_all, name = "email.imap.internal_keyword_cleanup", fields(
        mailbox.link_id = %mailbox.link_id,
        cleanup.message_labels = tracing::field::Empty,
        cleanup.labels = tracing::field::Empty,
    ), err)]
    pub async fn prune_internal_keyword_labels(
        &self,
        mailbox: MailboxKey,
    ) -> Result<(), MailboxError> {
        let link_id = mailbox.link_id;
        let mut message_labels = 0;
        for _ in 0..INTERNAL_KEYWORD_BATCHES {
            let mut tx = self.begin().await.map_err(db_error)?;
            if !Self::cleanup_still_current(&mut tx, mailbox).await? {
                return Ok(());
            }
            let threads = sqlx::query_scalar!(
                r#"
                WITH removed AS (
                    DELETE FROM email_message_labels ml
                    USING (
                        SELECT
                            m.message_id,
                            m.label_id
                        FROM
                            email_labels l
                            JOIN email_message_labels m ON m.label_id = l.id
                        WHERE
                            l.link_id = $1
                            AND left(l.provider_label_id, 1) = '$'
                        ORDER BY
                            m.label_id,
                            m.message_id
                        LIMIT $2) doomed
                    WHERE
                        ml.message_id = doomed.message_id
                        AND ml.label_id = doomed.label_id
                    RETURNING
                        ml.message_id
                )
                SELECT
                    e.thread_id AS "thread_id!"
                FROM
                    removed r
                    JOIN email_messages e ON e.id = r.message_id
                "#,
                link_id,
                INTERNAL_KEYWORD_BATCH,
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(db_error)?;
            let removed = threads.len() as u64;
            // Labels changed: refresh each thread and request its reindex,
            // as every other label write does.
            let threads = threads
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>();
            for thread in threads {
                Self::publish_command_projection(&mut tx, mailbox, thread, None).await?;
            }
            tx.commit().await.map_err(db_error)?;
            message_labels += removed;
            if removed < INTERNAL_KEYWORD_BATCH as u64 {
                break;
            }
        }
        let mut tx = self.begin().await.map_err(db_error)?;
        if !Self::cleanup_still_current(&mut tx, mailbox).await? {
            return Ok(());
        }
        let labels = sqlx::query!(
            r#"
            DELETE FROM email_labels
            WHERE id IN (
                    SELECT
                        l.id
                    FROM
                        email_labels l
                    WHERE
                        l.link_id = $1
                        AND left(l.provider_label_id, 1) = '$'
                        AND NOT EXISTS (
                            SELECT
                                1
                            FROM
                                email_message_labels m
                            WHERE
                                m.label_id = l.id)
                    ORDER BY
                        l.id
                    LIMIT $2)
            "#,
            link_id,
            INTERNAL_KEYWORD_LABEL_PAGE,
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?
        .rows_affected();
        tx.commit().await.map_err(db_error)?;
        let span = tracing::Span::current();
        span.record("cleanup.message_labels", message_labels);
        span.record("cleanup.labels", labels);
        Ok(())
    }
}

fn role_name(role: FolderRole) -> &'static str {
    match role {
        FolderRole::Inbox => "inbox",
        FolderRole::Sent => "sent",
        FolderRole::Drafts => "drafts",
        FolderRole::Archive => "archive",
        FolderRole::Trash => "trash",
        FolderRole::Junk => "junk",
        FolderRole::Other => "other",
    }
}
