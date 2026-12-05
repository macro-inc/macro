//! Import completion and the attachment recheck that follows an import.
//!
//! Both are decided under the link lock, so one caller at a time sees the
//! import finish, but the work that reads the whole mailbox runs after that
//! transaction commits: under the link lock it held every write to the
//! mailbox, its change notifications included, for a minute or more on a
//! large mailbox.

use super::*;
use chrono::{DateTime, Utc};

#[cfg(test)]
mod test;

/// What [`PgMailboxSync::settle_import`] decided under the link lock, for
/// [`PgMailboxSync::finish_settle`] to carry out after the commit.
#[must_use]
pub(super) struct Settled {
    mailbox: MailboxKey,
    /// Every folder is enumerated, nothing is queued, and a folder's mail has
    /// not had its attachments rechecked yet.
    attachment_recheck_due: bool,
    /// This call completed the import run.
    completed: Option<CompletedRun>,
}

#[cfg(test)]
impl Settled {
    /// Whether this settle completed the import run.
    pub(super) fn completed_import(&self) -> bool {
        self.completed.is_some()
    }
}

struct CompletedRun {
    started_at: Option<DateTime<Utc>>,
    completed_at: DateTime<Utc>,
}

impl PgMailboxSync {
    // Called under the link lock after each page or reconciliation.
    pub(super) async fn settle_import(
        tx: &mut sqlx::PgConnection,
        mailbox: MailboxKey,
    ) -> Result<Settled, MailboxError> {
        // The queue checks repeat the predicates of the partial indexes
        // `email_message_reconciliation_live_queued` and `_import_queued`:
        // one check on `available_at <> 'infinity'` alone read past every
        // abandoned row of the mailbox, or the whole table, on each settle.
        let state = sqlx::query!(r#"SELECT
            EXISTS(SELECT 1 FROM email_sync_streams WHERE link_id=$1 AND generation=$2 AND kind='folder_catalog' AND initial_complete) AS "catalog_complete!",
            EXISTS(SELECT 1 FROM email_sync_streams WHERE link_id=$1 AND generation=$2 AND kind='folder_catalog' AND import_completed_at IS NULL) AS "import_open!",
            EXISTS(SELECT 1 FROM email_sync_streams WHERE link_id=$1 AND generation=$2 AND kind='mail_folder' AND NOT attachments_rechecked) AS "recheck_pending!",
            EXISTS(SELECT 1 FROM email_sync_streams WHERE link_id=$1 AND generation=$2 AND kind IN ('mail_folder','folder_catalog') AND NOT initial_complete) AS "streams_incomplete!",
            EXISTS(SELECT 1 FROM email_message_reconciliation WHERE link_id=$1 AND generation=$2 AND NOT is_import AND available_at <> 'infinity') AS "live_queued!",
            EXISTS(SELECT 1 FROM email_message_reconciliation WHERE link_id=$1 AND generation=$2 AND is_import AND available_at <> 'infinity') AS "imports_queued!"
        "#,mailbox.link_id,mailbox.sync_generation).fetch_one(&mut *tx).await.map_err(db_error)?;
        let enumerated = state.catalog_complete && !state.streams_incomplete;
        let queued = state.live_queued || state.imports_queued;
        // All correspondence is now ingested, regardless of folder/page delivery order.
        let mut settled = Settled {
            mailbox,
            attachment_recheck_due: enumerated && state.recheck_pending && !queued,
            completed: None,
        };
        // The import run is done once every folder is enumerated and no import
        // row is left but abandoned ones; live changes may still be queued.
        if !(enumerated && state.import_open && !state.imports_queued) {
            return Ok(settled);
        }
        let run = sqlx::query!(r#"
            UPDATE email_sync_streams SET import_completed_at = now()
            WHERE link_id=$1 AND generation=$2 AND kind='folder_catalog' AND import_completed_at IS NULL
            RETURNING import_started_at, import_completed_at AS "completed_at!"
        "#,mailbox.link_id,mailbox.sync_generation).fetch_optional(&mut *tx).await.map_err(db_error)?;
        let Some(run) = run else {
            return Ok(settled);
        };
        let dedupe_key = format!(
            "import-completed/{}/{}",
            mailbox.link_id, mailbox.sync_generation
        );
        let payload = serde_json::to_value(
            crate::domain::mailbox::projection::ProjectionEvent::ImportCompleted,
        )
        .map_err(|_| MailboxError::Persistence)?;
        sqlx::query!(
            r#"
            INSERT INTO email_projection_outbox (id, link_id, generation, payload, dedupe_key)
                VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (dedupe_key)
                DO NOTHING
            "#,
            macro_uuid::generate_uuid_v7(),
            mailbox.link_id,
            mailbox.sync_generation,
            payload,
            dedupe_key,
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        settled.completed = Some(CompletedRun {
            started_at: run.import_started_at,
            completed_at: run.completed_at,
        });
        Ok(settled)
    }

    /// Does what `settle_import` decided, once its transaction has committed.
    /// A recheck that fails stays due, and the next settle of the mailbox
    /// tries it again, so it never fails the work that committed.
    pub(super) async fn finish_settle(
        &self,
        settled: Settled,
    ) -> Result<Option<ImportCompleted>, MailboxError> {
        if settled.attachment_recheck_due {
            // The span records the failure; the recheck is still due.
            let _ = self.recheck_attachments(settled.mailbox).await;
        }
        let Some(run) = settled.completed else {
            return Ok(None);
        };
        let mailbox = settled.mailbox;
        let size = sqlx::query!(r#"SELECT
            (SELECT count(*) FROM email_messages WHERE link_id=$1 AND provider_id IS NOT NULL) AS "messages!",
            (SELECT count(*) FROM email_sync_streams WHERE link_id=$1 AND generation=$2 AND kind='mail_folder') AS "folders!"
        "#,mailbox.link_id,mailbox.sync_generation).fetch_one(&self.db).await.map_err(db_error)?;
        Ok(Some(ImportCompleted {
            mailbox,
            started_at: run.started_at,
            completed_at: run.completed_at,
            messages: size.messages,
            folders: size.folders,
        }))
    }

    /// Queues a recheck of every stored message that has an attachment whose
    /// file was never stored, and marks the mailbox's folders rechecked.
    ///
    /// Every settle that finds the recheck due calls this, so one at a time
    /// does it, under a transaction-scoped advisory lock the others skip on,
    /// and it checks again that the recheck is still due, as `settle_import`
    /// decides it: a settle that decided before the last recheck committed
    /// finds it done. A folder that started a new round meanwhile is left
    /// unmarked, so the settle after its round queues the recheck again.
    #[tracing::instrument(
        name = "outlook.import.attachment_recheck",
        skip_all,
        fields(
            mailbox.link_id = %mailbox.link_id,
            mailbox.sync_generation = mailbox.sync_generation,
            outlook.outcome = tracing::field::Empty,
            outlook.rechecks = tracing::field::Empty,
        ),
        err(level = tracing::Level::WARN)
    )]
    async fn recheck_attachments(&self, mailbox: MailboxKey) -> Result<(), MailboxError> {
        let span = tracing::Span::current();
        let mut tx = self.begin().await.map_err(db_error)?;
        let first = sqlx::query_scalar!(
            r#"SELECT pg_try_advisory_xact_lock(hashtextextended('email.outlook.attachment-recheck:' || $1::uuid::text, 0)) AS "first!""#,
            mailbox.link_id
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db_error)?;
        if !first {
            span.record("outlook.outcome", "running_elsewhere");
            return Ok(());
        }
        let due = sqlx::query_scalar!(
            r#"SELECT
                EXISTS(SELECT 1 FROM email_sync_streams WHERE link_id=$1 AND generation=$2 AND kind='mail_folder' AND NOT attachments_rechecked)
                AND NOT EXISTS(SELECT 1 FROM email_sync_streams WHERE link_id=$1 AND generation=$2 AND kind IN ('mail_folder','folder_catalog') AND NOT initial_complete)
                AND NOT EXISTS(SELECT 1 FROM email_message_reconciliation WHERE link_id=$1 AND generation=$2 AND NOT is_import AND available_at <> 'infinity')
                AND NOT EXISTS(SELECT 1 FROM email_message_reconciliation WHERE link_id=$1 AND generation=$2 AND is_import AND available_at <> 'infinity')
                AS "due!"
        "#,
            mailbox.link_id,
            mailbox.sync_generation
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db_error)?;
        if !due {
            span.record("outlook.outcome", "already_done");
            return Ok(());
        }
        let queued = sqlx::query!(r#"
            INSERT INTO email_projection_outbox(id,link_id,generation,payload)
            SELECT gen_random_uuid(),m.link_id,$2,jsonb_build_object(
                'kind','attachment_recheck','message_id',m.id,'thread_id',m.thread_id)
            FROM email_messages m WHERE m.link_id=$1 AND m.provider_id IS NOT NULL AND NOT m.is_draft
                AND EXISTS(SELECT 1 FROM email_attachments a WHERE a.message_id=m.id AND a.reference_url IS NULL)
        "#,mailbox.link_id,mailbox.sync_generation).execute(&mut *tx).await.map_err(db_error)?.rows_affected();
        // Webhooks and page commits update the folders' streams while they
        // hold the link exclusively. Taking the link's key-share lock before
        // marking them keeps those writers out until this commits, so neither
        // waits on stream rows the other holds, and it fences the mark to the
        // mailbox's current generation. Taken only now, it is held for the
        // mark alone, never for the scan above.
        let current = sqlx::query_scalar!(
            "SELECT id FROM email_links WHERE id=$1 AND sync_generation=$2 AND grant_generation=$3 AND is_sync_active FOR KEY SHARE",
            mailbox.link_id,
            mailbox.sync_generation,
            mailbox.grant_generation
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?;
        if current.is_none() {
            span.record("outlook.outcome", "stale");
            return Ok(());
        }
        sqlx::query!(
            "UPDATE email_sync_streams SET attachments_rechecked=true WHERE link_id=$1 AND generation=$2 AND kind='mail_folder' AND initial_complete",
            mailbox.link_id,
            mailbox.sync_generation
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        span.record("outlook.outcome", "queued");
        span.record(
            "outlook.rechecks",
            i64::try_from(queued).unwrap_or(i64::MAX),
        );
        Ok(())
    }
}
