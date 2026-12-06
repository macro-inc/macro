use super::*;
use crate::domain::mailbox::imap_notifications::ImapNotificationRepository;
use crate::domain::mailbox::projection::ProjectionEvent;

impl ImapNotificationRepository for PgMailboxSync {
    async fn commit(
        &self,
        mailbox: MailboxKey,
        credentials_rejected: bool,
        revision: Option<i64>,
        mailbox_issue: Option<models_email::service::link::MailboxIssue>,
        unreadable_messages: u32,
    ) -> Result<(), MailboxError> {
        let mut tx = self.begin().await.map_err(db_error)?;
        let current = sqlx::query!(
            r#"
            SELECT
                l.needs_reauth,
                s.mailbox_issue AS "mailbox_issue?",
                s.unreadable_messages AS "unreadable_messages?",
                s.notification_revision AS "notification_revision?",
                s.notification_sync_generation AS "notification_sync_generation?",
                s.notification_grant_generation AS "notification_grant_generation?"
            FROM
                email_links l
                LEFT JOIN email_imap_link_state s ON s.link_id = l.id
            WHERE
                l.id = $1
                AND l.provider = 'IMAP'
                AND l.is_sync_active
                AND l.sync_generation = $2
                AND l.grant_generation = $3
            FOR NO KEY UPDATE OF l
            "#,
            mailbox.link_id,
            mailbox.sync_generation,
            mailbox.grant_generation,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?;
        // Delayed notifications after reconnect or disconnect are intentionally ignored.
        let Some(current) = current else {
            return Ok(());
        };
        let accepts_health = revision.is_none_or(|incoming| {
            current.notification_sync_generation != Some(mailbox.sync_generation)
                || current.notification_grant_generation != Some(mailbox.grant_generation)
                || current
                    .notification_revision
                    .is_none_or(|seen| incoming >= seen)
        });
        if accepts_health && let Some(revision) = revision {
            sqlx::query!(
                r#"
                INSERT INTO email_imap_link_state (
                    link_id,
                    notification_revision,
                    notification_sync_generation,
                    notification_grant_generation
                )
                VALUES ($1, $2, $3, $4)
                ON CONFLICT (link_id) DO UPDATE SET
                    notification_revision = EXCLUDED.notification_revision,
                    notification_sync_generation = EXCLUDED.notification_sync_generation,
                    notification_grant_generation = EXCLUDED.notification_grant_generation
                "#,
                mailbox.link_id,
                revision,
                mailbox.sync_generation,
                mailbox.grant_generation,
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        let requires_reconnect = accepts_health
            && (credentials_rejected
                || mailbox_issue
                    == Some(models_email::service::link::MailboxIssue::CredentialsUnreadable));
        if requires_reconnect && !current.needs_reauth {
            sqlx::query!(
                r#"
                UPDATE
                    email_links
                SET
                    needs_reauth = true,
                    last_sync_error_at = CASE
                        WHEN $2 THEN now()
                        ELSE last_sync_error_at
                    END,
                    updated_at = now()
                WHERE
                    id = $1
                "#,
                mailbox.link_id,
                credentials_rejected,
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
            let event = serde_json::to_value(ProjectionEvent::ReauthorizationRequired)
                .map_err(|_| MailboxError::Persistence)?;
            sqlx::query!(
                r#"
                INSERT INTO email_projection_outbox (id, link_id, generation, payload)
                    VALUES ($1, $2, $3, $4)
                "#,
                macro_uuid::generate_uuid_v7(),
                mailbox.link_id,
                mailbox.sync_generation,
                event,
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        let issue = mailbox_issue.map(|issue| issue.as_ref().to_owned());
        let unreadable =
            i32::try_from(unreadable_messages).map_err(|_| MailboxError::Persistence)?;
        if accepts_health
            && (current.mailbox_issue != issue
                || current.unreadable_messages.unwrap_or(0) != unreadable)
        {
            sqlx::query!(
                r#"
                INSERT INTO email_imap_link_state (link_id, mailbox_issue, unreadable_messages)
                VALUES ($1, $2, $3)
                ON CONFLICT (link_id) DO UPDATE SET
                    mailbox_issue = EXCLUDED.mailbox_issue,
                    unreadable_messages = EXCLUDED.unreadable_messages
                "#,
                mailbox.link_id,
                issue,
                unreadable,
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
            // Link readers see a health change as an update to the link.
            sqlx::query!(
                "UPDATE email_links SET updated_at = now() WHERE id = $1",
                mailbox.link_id,
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
            let event = serde_json::to_value(ProjectionEvent::LinkChanged)
                .map_err(|_| MailboxError::Persistence)?;
            sqlx::query!(
                r#"
                INSERT INTO email_projection_outbox (id, link_id, generation, payload)
                VALUES ($1, $2, $3, $4)
                "#,
                macro_uuid::generate_uuid_v7(),
                mailbox.link_id,
                mailbox.sync_generation,
                event,
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        if !requires_reconnect {
            sqlx::query!(
                r#"
                UPDATE
                    email_sync_streams
                SET
                    notified_at = clock_timestamp(),
                    notification_revision = notification_revision + 1,
                    notified_traceparent = $3,
                    next_run_at = GREATEST(LEAST(next_run_at, clock_timestamp()), provider_retry_at)
                WHERE
                    link_id = $1
                    AND generation = $2
                    AND kind IN ('folder_catalog', 'mail_folder')
                "#,
                mailbox.link_id,
                mailbox.sync_generation,
                crate::trace_context::current(),
            )
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        tx.commit().await.map_err(db_error)
    }
}
