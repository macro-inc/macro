//! Postgres implementation of durable mailbox stream and reconciliation leases.

use crate::domain::mailbox::claim::{MessageClaim, NEW_IMPORT_FIRST_SECONDS, StreamClaim};
use crate::domain::mailbox::live_pass::{FolderPass, StreamKind};
use crate::domain::mailbox::progress::ImportCompleted;
use crate::domain::mailbox::schedule::PollIntervals;
use crate::domain::mailbox::*;
use email_api_client::domain::models::{
    IMPORT_CONCURRENT_REQUESTS, MailFolder, MailboxChangePage, ProviderId, StreamPosition,
    StreamToken,
};
use sqlx::PgPool;
use uuid::Uuid;

mod catalog;
mod commands;
mod contacts;
mod credentials;
mod drafts;
mod gmail_history;
mod ingest;
mod lifecycle;
mod progress;
mod projection;
mod purge;
mod reimport;
mod settings;
#[cfg(test)]
mod test;
mod watches;

#[derive(Clone)]
pub struct PgMailboxSync {
    pub(super) db: PgPool,
    imports_paused: bool,
}

impl PgMailboxSync {
    pub fn new(db: PgPool) -> Self {
        Self {
            db,
            imports_paused: false,
        }
    }

    /// While paused, message claims take only live work: import rows wait,
    /// and every live change keeps importing.
    pub fn with_imports_paused(mut self, paused: bool) -> Self {
        self.imports_paused = paused;
        self
    }

    /// Every mailbox transaction gives up on a lock it cannot get within 5 s
    /// (SQLSTATE 55P03), so a write queued behind a long lock holder, such as a
    /// CRM population share-locking its link, goes back to its caller's retry
    /// instead of holding a pooled connection.
    async fn begin(&self) -> Result<sqlx::Transaction<'_, sqlx::Postgres>, sqlx::Error> {
        let mut tx = self.db.begin().await?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        Ok(tx)
    }

    // Serialize only the brief lease-acquisition transactions. Draft and
    // organization workers must atomically observe each other's active leases;
    // no provider IO runs while this lock is held.
    async fn mutation_claim_transaction(
        &self,
    ) -> Result<sqlx::Transaction<'_, sqlx::Postgres>, MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        sqlx::query!("SELECT 1 AS locked FROM pg_advisory_xact_lock(hashtextextended('email.outlook.mutation-claims',0))")
            .fetch_one(&mut *tx).await.map_err(db_error)?;
        Ok(tx)
    }
}

fn db_error(error: sqlx::Error) -> MailboxError {
    MailboxError::database(DatabaseFailure::from(&error))
}

/// For `email_db_client` calls, which wrap their `sqlx` errors in `anyhow`.
fn wrapped_db_error(error: anyhow::Error) -> MailboxError {
    error
        .chain()
        .find_map(|cause| cause.downcast_ref::<sqlx::Error>())
        .map_or(MailboxError::Persistence, |error| {
            MailboxError::database(DatabaseFailure::from(error))
        })
}

/// Lets any adapter keep a database error's SQLSTATE without its message.
impl From<&sqlx::Error> for DatabaseFailure {
    fn from(error: &sqlx::Error) -> Self {
        match error {
            sqlx::Error::Database(error) => error.code().map_or(DatabaseFailure::Other, |code| {
                DatabaseFailure::Sqlstate(code.into_owned())
            }),
            sqlx::Error::PoolTimedOut => DatabaseFailure::PoolTimedOut,
            sqlx::Error::Io(_)
            | sqlx::Error::Tls(_)
            | sqlx::Error::Protocol(_)
            | sqlx::Error::PoolClosed
            | sqlx::Error::WorkerCrashed => DatabaseFailure::Connection,
            sqlx::Error::ColumnDecode { .. }
            | sqlx::Error::Decode(_)
            | sqlx::Error::ColumnNotFound(_)
            | sqlx::Error::TypeNotFound { .. } => DatabaseFailure::Decode,
            _ => DatabaseFailure::Other,
        }
    }
}

/// The stream row a claim returns, from either kind's claim.
struct ClaimedStream {
    id: Uuid,
    link_id: Uuid,
    generation: i64,
    grant_generation: i64,
    scope_id: String,
    position: Option<String>,
    initial_complete: bool,
    fence: i64,
    next_run_at: chrono::DateTime<chrono::Utc>,
    notified_at: Option<chrono::DateTime<chrono::Utc>>,
    notified_traceparent: Option<String>,
    import_started_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl MailboxSyncRepository for PgMailboxSync {
    async fn renew(&self, lease: SyncLease<'_>) -> Result<(), MailboxError> {
        let updated = match lease {
            SyncLease::Catalog(lease) => self.renew_stream(lease.id,lease.lease_id,lease.fence,lease.mailbox).await?,
            SyncLease::Stream(lease) => self.renew_stream(lease.id,lease.lease_id,lease.fence,lease.mailbox).await?,
            SyncLease::Message(lease) => {
                sqlx::query!(r#"
                    UPDATE email_message_reconciliation q SET lease_until = now() + interval '3 minutes'
                    FROM email_links l WHERE q.link_id = $1 AND q.generation = $2 AND q.provider_id = $3
                        AND q.lease_id = $4 AND q.lease_until > now() AND l.id = q.link_id
                        AND l.sync_generation = q.generation AND l.grant_generation = $5 AND l.is_sync_active
                "#,lease.mailbox.link_id,lease.mailbox.sync_generation,lease.provider_id.as_str(),lease.lease_id,lease.mailbox.grant_generation)
                    .execute(&self.db).await.map_err(db_error)?.rows_affected()
            }
        };
        if updated != 1 {
            return Err(MailboxError::Stale);
        }
        Ok(())
    }
    async fn claim_catalog(&self, lease_id: Uuid) -> Result<Option<CatalogLease>, MailboxError> {
        self.claim_catalog_lease(lease_id).await
    }
    async fn commit_catalog(
        &self,
        lease: &CatalogLease,
        folders: &[MailFolder],
    ) -> Result<Option<ImportCompleted>, MailboxError> {
        self.commit_catalog_lease(lease, folders).await
    }
    async fn release_catalog(&self, lease: &CatalogLease, delay: u32) -> Result<(), MailboxError> {
        self.release_catalog_lease(lease, delay).await
    }
    async fn mark_no_mailbox(&self, lease: &CatalogLease) -> Result<u32, MailboxError> {
        self.mark_catalog_without_mailbox(lease).await
    }
    // Sync claims skip a link flagged `needs_reauth`: its token requests can
    // only fail until a reconnect, or a token that works again, clears the flag.
    async fn claim_stream(
        &self,
        lease_id: Uuid,
        claim: StreamClaim,
    ) -> Result<Option<StreamLease>, MailboxError> {
        let kind = match claim {
            StreamClaim::LivePass => StreamKind::LivePass,
            StreamClaim::LongestDue | StreamClaim::ImportFirst => StreamKind::MailFolder,
        };
        let row = match claim {
            // The longest-due import round, else the longest-due folder. Each
            // candidate is one row off its own index.
            StreamClaim::ImportFirst => sqlx::query_as!(ClaimedStream, r#"
                WITH import_round AS (
                    SELECT s.id, s.notified_traceparent, 0 AS preference
                    FROM email_sync_streams s JOIN email_links l ON l.id = s.link_id
                    WHERE l.is_sync_active AND NOT l.needs_reauth AND l.mailbox_unavailable_at IS NULL AND l.provider = 'OUTLOOK' AND s.generation = l.sync_generation
                        AND s.kind = 'mail_folder' AND NOT s.initial_complete AND s.next_run_at <= now()
                        AND (s.lease_until IS NULL OR s.lease_until < now())
                    ORDER BY s.next_run_at, s.id LIMIT 1 FOR UPDATE OF s SKIP LOCKED
                ), longest_due AS (
                    SELECT s.id, s.notified_traceparent, 1 AS preference
                    FROM email_sync_streams s JOIN email_links l ON l.id = s.link_id
                    WHERE l.is_sync_active AND NOT l.needs_reauth AND l.mailbox_unavailable_at IS NULL AND l.provider = 'OUTLOOK' AND s.generation = l.sync_generation
                        AND s.kind = 'mail_folder' AND s.next_run_at <= now()
                        AND (s.lease_until IS NULL OR s.lease_until < now())
                    ORDER BY s.next_run_at, s.id LIMIT 1 FOR UPDATE OF s SKIP LOCKED
                ), candidate AS (
                    SELECT c.id, c.notified_traceparent FROM (
                        SELECT * FROM import_round UNION ALL SELECT * FROM longest_due
                    ) c ORDER BY c.preference LIMIT 1
                )
                -- The trace context is handed over once: retries get traces of
                -- their own, so a long deferral can't grow the webhook's trace.
                UPDATE email_sync_streams s SET lease_id = $1, lease_until = now() + interval '3 minutes', lease_started_at = clock_timestamp(), fence = fence + 1,
                    notified_traceparent = NULL
                FROM candidate c, email_links l WHERE s.id = c.id AND l.id = s.link_id
                RETURNING s.id, s.link_id, s.generation, l.grant_generation, s.scope_id,
                    s.position, s.initial_complete, s.fence, s.next_run_at, s.notified_at, c.notified_traceparent,
                    s.import_started_at
            "#, lease_id).fetch_optional(&self.db).await,
            StreamClaim::LongestDue | StreamClaim::LivePass => sqlx::query_as!(ClaimedStream, r#"
            WITH candidate AS (
                SELECT s.id, s.notified_traceparent FROM email_sync_streams s JOIN email_links l ON l.id = s.link_id
                WHERE l.is_sync_active AND NOT l.needs_reauth AND l.mailbox_unavailable_at IS NULL AND l.provider = 'OUTLOOK' AND s.generation = l.sync_generation
                    AND s.kind = $2 AND s.next_run_at <= now()
                    AND (s.lease_until IS NULL OR s.lease_until < now())
                ORDER BY s.next_run_at, s.id LIMIT 1 FOR UPDATE OF s SKIP LOCKED
            )
            -- The trace context is handed over once: retries get traces of
            -- their own, so a long deferral can't grow the webhook's trace.
            UPDATE email_sync_streams s SET lease_id = $1, lease_until = now() + interval '3 minutes', lease_started_at = clock_timestamp(), fence = fence + 1,
                notified_traceparent = NULL
            FROM candidate c, email_links l WHERE s.id = c.id AND l.id = s.link_id
            RETURNING s.id, s.link_id, s.generation, l.grant_generation, s.scope_id,
                s.position, s.initial_complete, s.fence, s.next_run_at, s.notified_at, c.notified_traceparent,
                s.import_started_at
        "#, lease_id, kind.as_str()).fetch_optional(&self.db).await,
        }
        .map_err(db_error)?;
        row.map(|row| {
            let pass = match kind {
                StreamKind::MailFolder => FolderPass::Folder,
                StreamKind::LivePass => FolderPass::Live {
                    received_since: row.import_started_at.ok_or(MailboxError::Persistence)?,
                },
            };
            Ok(StreamLease {
                id: row.id,
                mailbox: MailboxKey {
                    link_id: row.link_id,
                    sync_generation: row.generation,
                    grant_generation: row.grant_generation,
                },
                folder: ProviderId::new(row.scope_id)?,
                pass,
                position: row.position.map(StreamToken::new),
                initial_complete: row.initial_complete,
                lease_id,
                fence: row.fence,
                due_at: row.next_run_at,
                notification: notification(row.notified_at, row.notified_traceparent),
            })
        })
        .transpose()
    }

    async fn commit_page(
        &self,
        lease: &StreamLease,
        page: &MailboxChangePage,
        polls: PollIntervals,
    ) -> Result<CommittedPage, MailboxError> {
        let (position, complete) = match &page.position {
            StreamPosition::Continue(position) => (position, false),
            StreamPosition::Checkpoint(position) => (position, true),
        };
        let mut ids: Vec<String> = page
            .changed
            .iter()
            .chain(&page.removed)
            .map(|id| id.as_str().to_owned())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let mut tx = self.begin().await.map_err(db_error)?;
        Self::lock_attachment_completion(&mut tx, lease.mailbox).await?;
        // A working subscription passes the webhook's test
        // (`notification_binding`: the mailbox's current generation, not
        // expired), was registered with Graph, and its upkeep has not failed
        // since: Graph notifies its changes, so a checkpoint's next poll is
        // only a safety net.
        let advanced = sqlx::query!(
            r#"
            WITH subscribed AS (
                SELECT EXISTS (
                    SELECT 1 FROM email_provider_subscriptions p
                    JOIN email_mailbox_watch_work w ON w.link_id = p.link_id
                    WHERE p.link_id = $8 AND p.generation = $9 AND p.provider_id IS NOT NULL
                        AND p.expires_at > now() AND w.failures = 0
                ) AS working
            )
            UPDATE email_sync_streams s SET position = $4,
                initial_complete = s.initial_complete OR $5,
                -- A round's first page records the reader revision it started at,
                -- and when: the claim that read it.
                reader_revision = CASE WHEN s.position IS NULL THEN $7 ELSE s.reader_revision END,
                round_started_at = CASE WHEN s.position IS NULL THEN s.lease_started_at ELSE s.round_started_at END,
                last_completed_at = CASE WHEN $5 THEN now() ELSE last_completed_at END,
                next_run_at = CASE WHEN $5 AND (s.notified_at IS NULL OR s.notified_at <= s.lease_started_at)
                    THEN now() + make_interval(secs => CASE WHEN subscribed.working THEN $10::float8 ELSE $11::float8 END)
                    ELSE now() END,
                -- A checkpoint that started reading after the notification has
                -- answered it; a deferred or partial read leaves it pending.
                notified_at = CASE WHEN $5 AND s.notified_at <= s.lease_started_at THEN NULL ELSE s.notified_at END,
                lease_id = NULL, lease_until = NULL
            FROM email_links l, subscribed WHERE s.id = $1 AND s.lease_id = $2 AND s.fence = $3
                AND s.lease_until > now() AND s.link_id = l.id AND s.generation = l.sync_generation
                AND l.is_sync_active AND l.grant_generation = $6
            RETURNING s.next_run_at > now() AS "scheduled!", subscribed.working AS "subscribed!"
        "#,
            lease.id,
            lease.lease_id,
            lease.fence,
            position.expose(),
            complete,
            lease.mailbox.grant_generation,
            page.reader_revision,
            lease.mailbox.link_id,
            lease.mailbox.sync_generation,
            f64::from(polls.subscribed),
            f64::from(polls.unsubscribed)
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?
        .ok_or(MailboxError::Stale)?;
        let next_poll_seconds = advanced.scheduled.then_some(if advanced.subscribed {
            polls.subscribed
        } else {
            polls.unsubscribed
        });
        // The round's checkpoint lists everything its live pass was there
        // for, and the folder's later rounds read new mail themselves.
        if complete && !lease.initial_complete && lease.pass == FolderPass::Folder {
            Self::retire_live_pass(&mut tx, lease).await?;
        }
        let queued = sqlx::query!(
            r#"
            INSERT INTO email_message_reconciliation (link_id,generation,provider_id,is_import,notified_at,notified_traceparent)
            SELECT $1,$2,provider_id,$4,$5,$6 FROM unnest($3::text[]) provider_id
            ON CONFLICT (link_id,generation,provider_id) DO UPDATE SET
                revision = email_message_reconciliation.revision + 1,
                is_import = email_message_reconciliation.is_import AND EXCLUDED.is_import,
                -- A folder page lists the message, so it is read as a folder
                -- page's message, wherever it has moved since.
                from_notification = false,
                notified_at = COALESCE(EXCLUDED.notified_at, email_message_reconciliation.notified_at),
                notified_traceparent = CASE WHEN EXCLUDED.notified_at IS NULL
                    THEN email_message_reconciliation.notified_traceparent ELSE EXCLUDED.notified_traceparent END,
                available_at = now()
        "#,
            lease.mailbox.link_id,
            lease.mailbox.sync_generation,
            &ids,
            !lease.initial_complete,
            lease.notification.as_ref().map(|notification| notification.received_at),
            lease
                .notification
                .as_ref()
                .and_then(|notification| notification.traceparent.as_deref())
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?
        .rows_affected();
        let import_completed = Self::settle_import(&mut tx, lease.mailbox).await?;
        tx.commit().await.map_err(db_error)?;
        Ok(CommittedPage {
            queued,
            import_completed,
            next_poll_seconds,
        })
    }

    async fn reset_stream(&self, lease: &StreamLease) -> Result<(), MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        Self::lock_attachment_completion(&mut tx, lease.mailbox).await?;
        let result = sqlx::query!(r#"
            UPDATE email_sync_streams s SET position = NULL,initial_complete = false,attachments_rechecked = false,next_run_at = now(),lease_id = NULL,lease_until = NULL
            FROM email_links l WHERE s.id = $1 AND s.lease_id = $2 AND s.fence = $3
                AND s.lease_until > now() AND l.id = s.link_id AND l.sync_generation = s.generation
                AND l.is_sync_active AND l.grant_generation = $4
        "#,lease.id,lease.lease_id,lease.fence,lease.mailbox.grant_generation).execute(&mut *tx).await.map_err(db_error)?;
        if result.rows_affected() != 1 {
            return Err(MailboxError::Stale);
        }
        // The new round opens a pass of its own.
        Self::retire_live_pass(&mut tx, lease).await?;
        // A fresh delta snapshot omits messages deleted while the cursor was
        // expired. Recheck previously known members mailbox-wide so those
        // deletions settle too; a move is never inferred from folder absence.
        sqlx::query!(r#"
            INSERT INTO email_message_reconciliation(link_id,generation,provider_id,is_import)
            SELECT link_id,$2,provider_id,true FROM email_messages
            WHERE link_id = $1 AND provider_folder_id = $3 AND provider_id IS NOT NULL
            ON CONFLICT(link_id,generation,provider_id) DO UPDATE SET revision = email_message_reconciliation.revision + 1,available_at = now()
        "#,lease.mailbox.link_id,lease.mailbox.sync_generation,lease.folder.as_str()).execute(&mut *tx).await.map_err(db_error)?;
        tx.commit().await.map_err(db_error)
    }

    async fn open_live_pass(&self, lease: &StreamLease) -> Result<(), MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        // Under the link lock, as the round's checkpoint commit is: either the
        // checkpoint retires this pass, or the pass sees the round has ended
        // and opens none.
        Self::lock_attachment_completion(&mut tx, lease.mailbox).await?;
        // `import_started_at` is when the import round the pass runs beside
        // started: the claim of the round's first page, just before its first
        // request, whichever page opens the pass (a round recorded before
        // `round_started_at` existed falls back on this page's claim). The
        // pass lists mail received since a few minutes before then
        // (`live_pass::round_start`); the round lists everything older.
        sqlx::query!(
            r#"
            INSERT INTO email_sync_streams (id,link_id,generation,kind,scope_id,initial_complete,import_started_at)
            SELECT $2,s.link_id,s.generation,'mail_folder_live',s.scope_id,true,COALESCE(s.round_started_at,s.lease_started_at,now())
            FROM email_sync_streams s
            WHERE s.id = $1 AND NOT s.initial_complete
            ON CONFLICT (link_id,generation,kind,scope_id) DO NOTHING
        "#,
            lease.id,
            macro_uuid::generate_uuid_v7()
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)
    }

    async fn restart_live_pass(&self, lease: &StreamLease) -> Result<(), MailboxError> {
        let result = sqlx::query!(r#"
            UPDATE email_sync_streams s SET position = NULL,import_started_at = now(),next_run_at = now(),lease_id = NULL,lease_until = NULL
            FROM email_links l WHERE s.id = $1 AND s.lease_id = $2 AND s.fence = $3
                AND s.lease_until > now() AND l.id = s.link_id AND l.sync_generation = s.generation
                AND l.is_sync_active AND l.grant_generation = $4
        "#,lease.id,lease.lease_id,lease.fence,lease.mailbox.grant_generation).execute(&self.db).await.map_err(db_error)?;
        if result.rows_affected() != 1 {
            return Err(MailboxError::Stale);
        }
        Ok(())
    }

    async fn release_stream(&self, lease: &StreamLease, delay: u32) -> Result<(), MailboxError> {
        sqlx::query!(r#"
            UPDATE email_sync_streams SET lease_id = NULL, lease_until = NULL, next_run_at = now() + make_interval(secs => $4)
            WHERE id = $1 AND lease_id = $2 AND fence = $3
        "#,lease.id,lease.lease_id,lease.fence,f64::from(delay)).execute(&self.db).await.map_err(db_error)?;
        Ok(())
    }

    async fn pace_import(
        &self,
        lease: &StreamLease,
        queued: u32,
        delay: u32,
    ) -> Result<bool, MailboxError> {
        // The count reads `email_message_reconciliation_import_queued`, whose
        // predicate it repeats, and stops at `queued` rows. Rows backed off
        // after failures of their own don't count: they would hold the walk
        // while nothing could be claimed.
        let paced = sqlx::query!(r#"
            WITH queued AS (
                SELECT count(*) AS rows FROM (
                    SELECT 1 FROM email_message_reconciliation
                    WHERE link_id = $1 AND generation = $2 AND is_import AND available_at <> 'infinity'
                        AND available_at <= now()
                    LIMIT $3
                ) q
            )
            UPDATE email_sync_streams s SET lease_id = NULL, lease_until = NULL, next_run_at = now() + make_interval(secs => $7)
            FROM queued WHERE queued.rows >= $3 AND s.id = $4 AND s.lease_id = $5 AND s.fence = $6
        "#,lease.mailbox.link_id,lease.mailbox.sync_generation,i64::from(queued),lease.id,lease.lease_id,lease.fence,f64::from(delay))
            .execute(&self.db).await.map_err(db_error)?;
        Ok(paced.rows_affected() == 1)
    }

    async fn claim_message(&self, lease_id: Uuid) -> Result<Option<MessageLease>, MailboxError> {
        // Live rows go first, then the longest-due row of an import that
        // started within `NEW_IMPORT_FIRST_SECONDS`, then import rows in the
        // order they came due. Both import lines pass over a mailbox whose
        // import reads already hold every import slot its request gate
        // allows: a page queues its rows together, so the head of the line
        // is one mailbox, and every loop would otherwise queue on its gate.
        // `busy` and `new_imports` read the small partial indexes
        // `email_message_reconciliation_import_leased` and
        // `email_sync_streams_running_imports`; keep their predicates the
        // indexes'.
        // Naming both `is_import` values lets `available_at <= now()` end the claim index scan.
        // Without it, Postgres before 18 reads every backed-off row on each poll.
        // Paused imports name `false` twice, so only live rows are claimed.
        let row = sqlx::query!(r#"
            WITH busy AS MATERIALIZED (
                SELECT r.link_id FROM email_message_reconciliation r
                WHERE r.is_import AND r.lease_id IS NOT NULL AND r.lease_until > now()
                GROUP BY r.link_id HAVING count(*) >= $3
            ), line AS (
                SELECT q.link_id,q.generation,q.provider_id,q.notified_traceparent,
                    CASE WHEN q.is_import THEN 2 ELSE 0 END AS tier
                FROM email_message_reconciliation q
                WHERE q.is_import IN (false,$2)
                    AND q.available_at <= now() AND (q.lease_until IS NULL OR q.lease_until < now())
                    AND (NOT q.is_import OR q.link_id <> ALL(ARRAY(SELECT link_id FROM busy)))
                    AND (SELECT l.sync_generation = q.generation AND l.is_sync_active AND NOT l.needs_reauth AND l.mailbox_unavailable_at IS NULL AND l.provider = 'OUTLOOK'
                        FROM email_links l WHERE l.id = q.link_id)
                ORDER BY q.is_import,q.available_at,q.link_id,q.provider_id LIMIT 1 FOR UPDATE OF q SKIP LOCKED
            ), new_imports AS MATERIALIZED (
                SELECT c.link_id,c.generation FROM email_sync_streams c
                JOIN email_links l ON l.id = c.link_id AND l.sync_generation = c.generation
                WHERE c.kind = 'folder_catalog' AND c.import_completed_at IS NULL
                    AND c.import_started_at > now() - make_interval(secs => $4)
                    AND l.is_sync_active AND NOT l.needs_reauth AND l.mailbox_unavailable_at IS NULL AND l.provider = 'OUTLOOK'
                    AND $2 AND c.link_id <> ALL(ARRAY(SELECT link_id FROM busy))
            ), new_import AS (
                SELECT h.link_id,h.generation,h.provider_id,h.notified_traceparent,1 AS tier
                FROM new_imports n CROSS JOIN LATERAL (
                    SELECT q.link_id,q.generation,q.provider_id,q.notified_traceparent,q.available_at
                    FROM email_message_reconciliation q
                    WHERE q.link_id = n.link_id AND q.generation = n.generation
                        AND q.is_import AND q.available_at <> 'infinity'
                        AND q.available_at <= now() AND (q.lease_until IS NULL OR q.lease_until < now())
                    ORDER BY q.available_at LIMIT 1 FOR UPDATE OF q SKIP LOCKED
                ) h
                ORDER BY h.available_at,h.link_id,h.provider_id LIMIT 1
            ), candidate AS (
                SELECT * FROM line UNION ALL SELECT * FROM new_import
                ORDER BY tier LIMIT 1
            )
            -- Only the first attempt joins the notification's trace. Every
            -- recorded outcome deletes the row or clears its lease, so a lease
            -- still set here expired under a worker that stopped; a revision
            -- newer than the last claim read starts the count over.
            UPDATE email_message_reconciliation q SET lease_id = $1, lease_until = now() + interval '3 minutes', attempts = attempts + 1,
                unfinished_claims = CASE WHEN q.lease_id IS NULL OR q.revision <> q.claimed_revision THEN 0
                    ELSE q.unfinished_claims + 1 END,
                claimed_revision = q.revision,
                notified_traceparent = NULL
            FROM candidate c,email_links l
            WHERE q.link_id = c.link_id AND q.generation = c.generation AND q.provider_id = c.provider_id AND l.id = q.link_id
            RETURNING q.link_id,q.generation,l.grant_generation,q.provider_id,q.revision,q.is_import,q.attempts,q.unfinished_claims,q.notified_at,c.notified_traceparent,q.from_notification,
                c.tier AS "tier!"
        "#,lease_id,!self.imports_paused,i64::from(IMPORT_CONCURRENT_REQUESTS),NEW_IMPORT_FIRST_SECONDS).fetch_optional(&self.db).await.map_err(db_error)?;
        row.map(|row| {
            Ok(MessageLease {
                mailbox: MailboxKey {
                    link_id: row.link_id,
                    sync_generation: row.generation,
                    grant_generation: row.grant_generation,
                },
                provider_id: ProviderId::new(row.provider_id)?,
                revision: row.revision,
                lease_id,
                is_import: row.is_import,
                attempts: row.attempts,
                unfinished_claims: row.unfinished_claims,
                notification: notification(row.notified_at, row.notified_traceparent),
                from_notification: row.from_notification,
                claim: match row.tier {
                    0 => MessageClaim::Live,
                    1 => MessageClaim::NewImport,
                    2 => MessageClaim::Import,
                    _ => return Err(MailboxError::Persistence),
                },
            })
        })
        .transpose()
    }

    async fn folders(&self, mailbox: MailboxKey) -> Result<Vec<MailFolder>, MailboxError> {
        let rows = sqlx::query!(r#"
            SELECT f.provider_id,f.parent_id,f.display_name,f.role,f.total_item_count FROM email_mailbox_folders f
            JOIN email_links l ON l.id = f.link_id
            WHERE f.link_id = $1 AND l.sync_generation = $2 AND l.is_sync_active AND f.deleted_at IS NULL
        "#,mailbox.link_id,mailbox.sync_generation).fetch_all(&self.db).await.map_err(db_error)?;
        rows.into_iter()
            .map(|row| {
                Ok(MailFolder {
                    id: ProviderId::new(row.provider_id)?,
                    parent_id: row.parent_id.map(ProviderId::new).transpose()?,
                    name: row.display_name,
                    role: serde_json::from_value(serde_json::Value::String(row.role))
                        .map_err(|_| MailboxError::Persistence)?,
                    has_children: false,
                    total_items: row
                        .total_item_count
                        .map(u32::try_from)
                        .transpose()
                        .map_err(|_| MailboxError::Persistence)?,
                })
            })
            .collect()
    }

    async fn complete_message(
        &self,
        lease: &MessageLease,
    ) -> Result<Option<ImportCompleted>, MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        Self::lock_attachment_completion(&mut tx, lease.mailbox).await?;
        sqlx::query!(r#"
            DELETE FROM email_message_reconciliation WHERE link_id = $1 AND generation = $2 AND provider_id = $3
                AND revision = $4 AND lease_id = $5 AND lease_until > now()
        "#,lease.mailbox.link_id,lease.mailbox.sync_generation,lease.provider_id.as_str(),lease.revision,lease.lease_id)
            .execute(&mut *tx).await.map_err(db_error)?;
        // A new page may have coalesced another wakeup into the leased row. Its
        // notification time stays only if a newer notification brought it.
        sqlx::query!(r#"
            UPDATE email_message_reconciliation SET lease_id = NULL,lease_until = NULL,available_at = now(),
                notified_at = CASE WHEN notified_at IS DISTINCT FROM $5 THEN notified_at END
            WHERE link_id = $1 AND generation = $2 AND provider_id = $3 AND lease_id = $4
        "#,lease.mailbox.link_id,lease.mailbox.sync_generation,lease.provider_id.as_str(),lease.lease_id,
            lease.notification.as_ref().map(|notification| notification.received_at))
            .execute(&mut *tx).await.map_err(db_error)?;
        let import_completed = Self::settle_import(&mut tx, lease.mailbox).await?;
        tx.commit().await.map_err(db_error)?;
        Ok(import_completed)
    }

    async fn release_message(
        &self,
        lease: &MessageLease,
        retry: MessageRetry,
    ) -> Result<(), MailboxError> {
        match retry {
            // A revision queued during the lease (new mail on a message an
            // import was reading) is due at once: the delay was the leased
            // read's, and an import's refusal can leave live reads room.
            MessageRetry::After { seconds, counted } => {
                sqlx::query!(r#"
                    UPDATE email_message_reconciliation SET lease_id = NULL,lease_until = NULL,
                        available_at = CASE WHEN revision = $7 THEN now() + make_interval(secs => $5) ELSE now() END,
                        attempts = attempts - CASE WHEN $6 THEN 0 ELSE 1 END
                    WHERE link_id = $1 AND generation = $2 AND provider_id = $3 AND lease_id = $4
                "#,lease.mailbox.link_id,lease.mailbox.sync_generation,lease.provider_id.as_str(),lease.lease_id,f64::from(seconds),counted,lease.revision)
                    .execute(&self.db).await.map_err(db_error)?;
            }
            // `available_at = 'infinity'` is the abandoned state: claims stop at
            // their index's `available_at <= now()` bound, and every enqueue sets
            // `available_at = now()`, which revives the row with fresh attempts.
            // A revision that arrived during the lease is retried instead.
            MessageRetry::Abandon => {
                sqlx::query!(r#"
                    UPDATE email_message_reconciliation SET lease_id = NULL,lease_until = NULL,attempts = 0,
                        available_at = CASE WHEN revision = $5 THEN 'infinity'::timestamptz ELSE now() END
                    WHERE link_id = $1 AND generation = $2 AND provider_id = $3 AND lease_id = $4
                "#,lease.mailbox.link_id,lease.mailbox.sync_generation,lease.provider_id.as_str(),lease.lease_id,lease.revision)
                    .execute(&self.db).await.map_err(db_error)?;
            }
        }
        Ok(())
    }
}

impl PgMailboxSync {
    async fn renew_stream(
        &self,
        id: Uuid,
        lease_id: Uuid,
        fence: i64,
        mailbox: MailboxKey,
    ) -> Result<u64, MailboxError> {
        Ok(sqlx::query!(
            r#"
            UPDATE email_sync_streams s SET lease_until = now() + interval '3 minutes'
            FROM email_links l WHERE s.id = $1 AND s.lease_id = $2 AND s.fence = $3
                AND s.lease_until > now() AND l.id = s.link_id AND l.sync_generation = s.generation
                AND l.grant_generation = $4 AND l.is_sync_active
        "#,
            id,
            lease_id,
            fence,
            mailbox.grant_generation
        )
        .execute(&self.db)
        .await
        .map_err(db_error)?
        .rows_affected())
    }
}

impl PgMailboxSync {
    async fn retire_live_pass(
        tx: &mut sqlx::PgConnection,
        lease: &StreamLease,
    ) -> Result<(), MailboxError> {
        sqlx::query!(
            r#"
            DELETE FROM email_sync_streams
            WHERE link_id = $1 AND generation = $2 AND kind = 'mail_folder_live' AND scope_id = $3
        "#,
            lease.mailbox.link_id,
            lease.mailbox.sync_generation,
            lease.folder.as_str()
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        Ok(())
    }

    async fn lock_attachment_completion(
        tx: &mut sqlx::PgConnection,
        mailbox: MailboxKey,
    ) -> Result<(), MailboxError> {
        let active=sqlx::query!("SELECT id FROM email_links WHERE id=$1 AND sync_generation=$2 AND grant_generation=$3 AND is_sync_active FOR UPDATE",mailbox.link_id,mailbox.sync_generation,mailbox.grant_generation)
            .fetch_optional(&mut *tx).await.map_err(db_error)?;
        if active.is_none() {
            return Err(MailboxError::Stale);
        }
        Ok(())
    }

    // Called under the link lock after each page or reconciliation, so one
    // caller at a time sees the import finish.
    async fn settle_import(
        tx: &mut sqlx::PgConnection,
        mailbox: MailboxKey,
    ) -> Result<Option<ImportCompleted>, MailboxError> {
        let state = sqlx::query!(r#"SELECT
            EXISTS(SELECT 1 FROM email_sync_streams WHERE link_id=$1 AND generation=$2 AND kind='folder_catalog' AND initial_complete) AS "catalog_complete!",
            EXISTS(SELECT 1 FROM email_sync_streams WHERE link_id=$1 AND generation=$2 AND kind='folder_catalog' AND import_completed_at IS NULL) AS "import_open!",
            EXISTS(SELECT 1 FROM email_sync_streams WHERE link_id=$1 AND generation=$2 AND kind='mail_folder' AND NOT attachments_rechecked) AS "recheck_pending!",
            EXISTS(SELECT 1 FROM email_sync_streams WHERE link_id=$1 AND generation=$2 AND kind IN ('mail_folder','folder_catalog') AND NOT initial_complete) AS "streams_incomplete!",
            EXISTS(SELECT 1 FROM email_message_reconciliation WHERE link_id=$1 AND generation=$2 AND available_at <> 'infinity') AS "queued!",
            EXISTS(SELECT 1 FROM email_message_reconciliation WHERE link_id=$1 AND generation=$2 AND is_import AND available_at <> 'infinity') AS "imports_queued!"
        "#,mailbox.link_id,mailbox.sync_generation).fetch_one(&mut *tx).await.map_err(db_error)?;
        let enumerated = state.catalog_complete && !state.streams_incomplete;
        // All correspondence is now ingested, regardless of folder/page delivery order.
        if enumerated && state.recheck_pending && !state.queued {
            sqlx::query!(r#"
                INSERT INTO email_projection_outbox(id,link_id,generation,payload)
                SELECT gen_random_uuid(),m.link_id,$2,jsonb_build_object('kind','attachment_recheck','message_id',m.id)
                FROM email_messages m WHERE m.link_id=$1 AND m.provider_id IS NOT NULL AND NOT m.is_draft
                    AND EXISTS(SELECT 1 FROM email_attachments a WHERE a.message_id=m.id AND a.reference_url IS NULL)
            "#,mailbox.link_id,mailbox.sync_generation).execute(&mut *tx).await.map_err(db_error)?;
            sqlx::query!("UPDATE email_sync_streams SET attachments_rechecked=true WHERE link_id=$1 AND generation=$2 AND kind='mail_folder'",mailbox.link_id,mailbox.sync_generation)
                .execute(&mut *tx).await.map_err(db_error)?;
        }
        // The import run is done once every folder is enumerated and no import
        // row is left but abandoned ones; live changes may still be queued.
        if !(enumerated && state.import_open && !state.imports_queued) {
            return Ok(None);
        }
        let Some(run) = sqlx::query!(r#"
            UPDATE email_sync_streams SET import_completed_at = now()
            WHERE link_id=$1 AND generation=$2 AND kind='folder_catalog' AND import_completed_at IS NULL
            RETURNING import_started_at, import_completed_at AS "completed_at!"
        "#,mailbox.link_id,mailbox.sync_generation).fetch_optional(&mut *tx).await.map_err(db_error)? else {
            return Ok(None);
        };
        let size = sqlx::query!(r#"SELECT
            (SELECT count(*) FROM email_messages WHERE link_id=$1 AND provider_id IS NOT NULL) AS "messages!",
            (SELECT count(*) FROM email_sync_streams WHERE link_id=$1 AND generation=$2 AND kind='mail_folder') AS "folders!"
        "#,mailbox.link_id,mailbox.sync_generation).fetch_one(&mut *tx).await.map_err(db_error)?;
        Ok(Some(ImportCompleted {
            mailbox,
            started_at: run.import_started_at,
            completed_at: run.completed_at,
            messages: size.messages,
            folders: size.folders,
        }))
    }
}

/// The pending notification stored with sync work, if any.
fn notification(
    received_at: Option<chrono::DateTime<chrono::Utc>>,
    traceparent: Option<String>,
) -> Option<Notification> {
    let received_at = received_at?;
    Some(Notification {
        received_at,
        traceparent,
    })
}
