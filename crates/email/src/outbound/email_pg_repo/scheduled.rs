use super::EmailPgRepo;
use crate::domain::{
    models::EmailErr,
    scheduled::{EmailSchedulingRepo, ScheduleChange, SignaturePreparation},
};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

impl EmailSchedulingRepo for EmailPgRepo {
    async fn change_schedule(
        &self,
        link_id: Uuid,
        message_id: Uuid,
        actor: &MacroUserIdStr<'_>,
        change: ScheduleChange,
        signature: Option<&SignaturePreparation>,

        expected_generation: i32,
    ) -> Result<Option<Uuid>, EmailErr> {
        change_schedule(
            &self.pool,
            link_id,
            message_id,
            actor,
            change,
            signature,
            expected_generation,
        )
        .await
        .map_err(super::contended)
    }
}

async fn change_schedule(
    pool: &sqlx::PgPool,
    link_id: Uuid,
    message_id: Uuid,
    actor: &MacroUserIdStr<'_>,
    change: ScheduleChange,
    signature: Option<&SignaturePreparation>,

    expected_generation: i32,
) -> Result<Option<Uuid>, EmailErr> {
    let mut tx = super::begin(pool).await.map_err(anyhow::Error::from)?;
    let mailbox_draft = sqlx::query!(
        r#"
        SELECT
            (macro_id = $2
                OR EXISTS (
                    SELECT
                        1
                    FROM
                        macro_user_links u
                    WHERE
                        u.link_id = email_links.id
                        AND u.primary_macro_id = $2)) AS "authorized!"
        FROM
            email_links
        WHERE
            id = $1
            AND provider IN ('OUTLOOK', 'IMAP')
            FOR SHARE
        "#,
        link_id,
        actor.as_ref(),
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(anyhow::Error::from)?;
    if mailbox_draft.as_ref().is_some_and(|link| !link.authorized) {
        return Err(EmailErr::Unauthorized);
    }
    // Every mutator locks message before schedule; no locks cross provider work.
    let message = sqlx::query!(
        "SELECT thread_id, draft_generation, is_draft, is_sent, replying_to_id, body_html_sanitized, body_text, body_macro, headers_jsonb FROM email_messages WHERE id = $1 AND link_id = $2 FOR UPDATE",
        message_id, link_id,
    ).fetch_optional(&mut *tx).await.map_err(anyhow::Error::from)?
        .ok_or(EmailErr::MessageNotFound(message_id))?;
    let schedule = sqlx::query!(
        "SELECT sent, processing, delivery_status, delivery_started_at, delivery_claim_id FROM email_scheduled_messages WHERE message_id = $1 AND link_id = $2 FOR UPDATE",
        message_id, link_id,
    ).fetch_optional(&mut *tx).await.map_err(anyhow::Error::from)?;
    let protected = sqlx::query_scalar!(r#"SELECT EXISTS(SELECT 1 FROM email_send_attempts WHERE message_id=$1 AND link_id=$2 AND NOT cancelled AND NOT sent) AS "protected!""#, message_id, link_id).fetch_one(&mut *tx).await.map_err(anyhow::Error::from)?;
    if message.is_sent
        || protected
        || message.draft_generation != expected_generation
        || schedule.as_ref().is_some_and(|row| {
            row.sent
                || (row.delivery_status != "failed"
                    && ((row.processing
                        && (row.delivery_claim_id.is_none()
                            || matches!(change, ScheduleChange::Set(_))))
                        || row.delivery_started_at.is_some()
                        || row.delivery_status == "unconfirmed"))
        })
    {
        return Err(EmailErr::MessageDeliveryConflict(message_id));
    }
    match change {
        ScheduleChange::Set(send_time) => {
            super::draft::require_completed_uploads(&mut tx, message_id).await?;
            if !message.is_draft {
                return Err(EmailErr::MessageDeliveryConflict(message_id));
            }
            // Check again after acquiring locks so a delayed request cannot
            // commit a time that expired while waiting for another transaction.
            crate::domain::scheduled::validate_schedule_change(change, chrono::Utc::now())?;
            // A confirmed time-only update must preserve the committed payload.
            if schedule.is_none()
                && let Some(signature) = signature
            {
                let mut html = message.body_html_sanitized;
                let mut text = message.body_text;
                signature.apply(message.replying_to_id.is_some(), &mut html, &mut text);
                let detected_language = email_db_client::parse::service_to_db::detected_language(
                    message.headers_jsonb.as_ref(),
                    text.as_deref(),
                    html.as_deref(),
                    message.body_macro.as_deref(),
                );
                sqlx::query!(
                    "UPDATE email_messages SET body_html_sanitized = $1, body_text = $2, detected_language = $5, updated_at = NOW() WHERE id = $3 AND link_id = $4",
                    html, text, message_id, link_id, detected_language,
                ).execute(&mut *tx).await.map_err(anyhow::Error::from)?;
            }
            let updated = sqlx::query!(
                r#"INSERT INTO email_scheduled_messages
                    (link_id, message_id, send_time, sent, processing, actor_id, agent_correlation_id, created_at, updated_at)
                   VALUES ($1, $2, $3, false, false, $4, $5, NOW(), NOW())
                   ON CONFLICT (link_id, message_id) DO UPDATE SET
                    send_time = EXCLUDED.send_time, actor_id = EXCLUDED.actor_id, agent_correlation_id = EXCLUDED.agent_correlation_id, updated_at = NOW()
                   WHERE NOT email_scheduled_messages.sent AND NOT email_scheduled_messages.processing"#,
                link_id, message_id, send_time, actor.as_ref(), agent_correlation::context::current(),
            ).execute(&mut *tx).await.map_err(anyhow::Error::from)?;
            if updated.rows_affected() != 1 {
                return Err(EmailErr::MessageDeliveryConflict(message_id));
            }
        }
        ScheduleChange::Cancel => {
            if schedule.is_none() {
                return if message.is_draft {
                    Ok(None)
                } else {
                    Err(EmailErr::MessageDeliveryConflict(message_id))
                };
            }
            // The schedule lock serializes this revocation with begin_submission.
            // A preparing worker's token no longer authorizes provider I/O once
            // the row is deleted, including during retry backoff or lease expiry.
            let deleted = sqlx::query!(
                "DELETE FROM email_scheduled_messages WHERE link_id = $1 AND message_id = $2",
                link_id,
                message_id,
            )
            .execute(&mut *tx)
            .await
            .map_err(anyhow::Error::from)?;
            if deleted.rows_affected() != 1 {
                return Err(EmailErr::MessageDeliveryConflict(message_id));
            }
            super::send_attempt::cancel_revoked_attempts(&mut tx, &[message_id], link_id)
                .await
                .map_err(anyhow::Error::from)?;
            if mailbox_draft.is_some() {
                // A definitive rejection has already rewound the Outlook checkpoint
                // to Ready. Let the draft worker settle it without a delivery schedule.
                sqlx::query!(
                    "UPDATE email_mailbox_drafts SET state = 'pending', error_code = NULL, available_at = now(), updated_at = now()
                     WHERE link_id = $1 AND message_id = $2 AND state = 'failed' AND error_code = 'send_rejected' AND NOT delete_requested",
                    link_id, message_id,
                )
                .execute(&mut *tx)
                .await
                .map_err(anyhow::Error::from)?;
            }
            sqlx::query!(
                "UPDATE email_messages SET is_draft = true, updated_at = NOW() WHERE id = $1 AND link_id = $2 AND NOT is_sent",
                message_id, link_id,
            ).execute(&mut *tx).await.map_err(anyhow::Error::from)?;
        }
    }
    if mailbox_draft.is_some() && matches!(change, ScheduleChange::Set(_)) {
        super::draft::snapshot_outlook_draft(&mut tx, message_id, link_id, actor.as_ref())
            .await
            .map_err(anyhow::Error::from)?;
    }
    tx.commit().await.map_err(anyhow::Error::from)?;
    Ok(Some(message.thread_id))
}
