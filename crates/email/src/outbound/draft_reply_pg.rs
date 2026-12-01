//! Draft reply storage on the Macro database.
use crate::domain::draft_reply::{
    CONTEXT_MESSAGES, DraftModelId, DraftReplyOrigin, DraftReplySettings, DraftReplyStore,
    DraftReplyTrigger, ReplyAddress, ReplyThread, ReplyThreadMessage,
};
use crate::domain::ports::EmailRepo;
use crate::outbound::EmailPgRepo;
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use sqlx::PgPool;
use std::str::FromStr;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Characters of each message body read; the domain keeps fewer after
/// cutting quoted history.
const BODY_CHARS: i32 = 20_000;

/// Draft reply storage, reading reply drafts through the email repository.
#[derive(Clone)]
pub struct DraftReplyPg {
    pool: PgPool,
    email: EmailPgRepo,
}

impl DraftReplyPg {
    /// Read and write on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self {
            email: EmailPgRepo::new(pool.clone()),
            pool,
        }
    }
}

#[derive(serde::Deserialize)]
struct StoredAddress {
    email: String,
    name: Option<String>,
}

fn addresses(value: serde_json::Value) -> Result<Vec<ReplyAddress>, Report> {
    let stored: Vec<StoredAddress> = serde_json::from_value(value)?;
    Ok(stored
        .into_iter()
        .map(|address| ReplyAddress {
            email: address.email,
            name: address.name.filter(|name| !name.trim().is_empty()),
        })
        .collect())
}

/// A stored model that no longer parses reads as the free model.
fn model(stored: Option<String>) -> Option<DraftModelId> {
    stored.and_then(|id| DraftModelId::try_from(id).ok())
}

impl DraftReplyStore for DraftReplyPg {
    async fn settings(&self, user: &MacroUserIdStr<'_>) -> Result<DraftReplySettings, Report> {
        let row = sqlx::query!(
            "SELECT click_model, ahead_enabled, ahead_model
             FROM email_draft_reply_settings WHERE user_id = $1",
            user.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(
            row.map_or_else(DraftReplySettings::default, |row| DraftReplySettings {
                click_model: model(row.click_model),
                ahead_enabled: row.ahead_enabled,
                ahead_model: model(row.ahead_model),
            }),
        )
    }

    async fn save_settings(
        &self,
        user: &MacroUserIdStr<'_>,
        settings: &DraftReplySettings,
    ) -> Result<(), Report> {
        sqlx::query!(
            r#"
            INSERT INTO email_draft_reply_settings
                (user_id, click_model, ahead_enabled, ahead_model)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (user_id) DO UPDATE SET
                click_model = EXCLUDED.click_model,
                ahead_enabled = EXCLUDED.ahead_enabled,
                ahead_model = EXCLUDED.ahead_model,
                updated_at = NOW()
            "#,
            user.as_ref(),
            settings.click_model.as_ref().map(DraftModelId::as_str),
            settings.ahead_enabled,
            settings.ahead_model.as_ref().map(DraftModelId::as_str),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(name = "email.draft_reply.read_thread", skip_all, err)]
    async fn owned_thread(
        &self,
        user: &MacroUserIdStr<'_>,
        thread_id: Uuid,
    ) -> Result<Option<ReplyThread>, Report> {
        // The person's own inbox only: not a delegated inbox, not a share.
        let Some(thread) = sqlx::query!(
            r#"
            SELECT
                t.link_id,
                l.email_address,
                EXISTS (
                    SELECT 1 FROM email_messages d
                    WHERE d.thread_id = t.id
                      AND d.is_draft
                      AND NOT d.is_sent
                      AND NOT COALESCE((d.mailbox_state->>'provider_missing')::boolean, false)
                ) AS "has_unsent_draft!"
            FROM email_threads t
            JOIN email_links l ON l.id = t.link_id
            WHERE t.id = $1 AND l.macro_id = $2
            "#,
            thread_id,
            user.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };

        let rows = sqlx::query!(
            r#"
            SELECT
                m.id,
                COALESCE(m.internal_date_ts, m.created_at) AS "at!",
                m.is_sent,
                m.subject,
                m.snippet,
                LEFT(m.body_text, $2) AS body,
                c.email_address AS "from_email?",
                COALESCE(m.from_name, c.name) AS from_name,
                COALESCE((
                    SELECT jsonb_agg(jsonb_build_object('email', rc.email_address, 'name', rc.name)
                                     ORDER BY rc.email_address)
                    FROM email_message_recipients r
                    JOIN email_contacts rc ON rc.id = r.contact_id
                    WHERE r.message_id = m.id AND r.recipient_type = 'TO'
                ), '[]'::jsonb) AS "to!",
                COALESCE((
                    SELECT jsonb_agg(jsonb_build_object('email', rc.email_address, 'name', rc.name)
                                     ORDER BY rc.email_address)
                    FROM email_message_recipients r
                    JOIN email_contacts rc ON rc.id = r.contact_id
                    WHERE r.message_id = m.id AND r.recipient_type = 'CC'
                ), '[]'::jsonb) AS "cc!"
            FROM email_messages m
            LEFT JOIN email_contacts c ON c.id = m.from_contact_id
            WHERE m.thread_id = $1
              AND NOT m.is_draft
              AND NOT EXISTS (
                  SELECT 1 FROM email_message_labels ml
                  JOIN email_labels lb ON lb.id = ml.label_id
                  WHERE ml.message_id = m.id AND lb.name = 'TRASH'
              )
            ORDER BY COALESCE(m.internal_date_ts, m.created_at) DESC, m.id DESC
            LIMIT $3
            "#,
            thread_id,
            BODY_CHARS,
            CONTEXT_MESSAGES as i64,
        )
        .fetch_all(&self.pool)
        .await?;

        let subject = rows.first().and_then(|row| row.subject.clone());
        let mut messages = Vec::with_capacity(rows.len());
        for row in rows.into_iter().rev() {
            let text = row
                .body
                .filter(|body| !body.trim().is_empty())
                .or(row.snippet)
                .unwrap_or_default();
            messages.push(ReplyThreadMessage {
                id: row.id,
                from_owner: row.is_sent,
                from: row.from_email.map(|email| ReplyAddress {
                    email,
                    name: row.from_name.filter(|name| !name.trim().is_empty()),
                }),
                to: addresses(row.to)?,
                cc: addresses(row.cc)?,
                written_at: row.at,
                text,
            });
        }
        Ok(Some(ReplyThread {
            thread_id,
            link_id: thread.link_id,
            owner_email: thread.email_address,
            subject,
            has_unsent_draft: thread.has_unsent_draft,
            messages,
        }))
    }

    async fn reply_draft_to(
        &self,
        link_id: Uuid,
        message_id: Uuid,
    ) -> Result<Option<Uuid>, Report> {
        Ok(self
            .email
            .get_draft_replying_to(link_id, message_id)
            .await
            .map_err(|error| rootcause::report!("{error}"))?
            .map(|draft| draft.db_id))
    }

    async fn ahead_drafts_since(
        &self,
        user: &MacroUserIdStr<'_>,
        since: DateTime<Utc>,
    ) -> Result<u32, Report> {
        let count = sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!"
            FROM email_draft_reply_origins
            WHERE user_id = $1 AND trigger = 'ahead' AND created_at > $2
            "#,
            user.as_ref(),
            since,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    async fn origins(
        &self,
        user: &MacroUserIdStr<'_>,
        thread_id: Uuid,
    ) -> Result<Vec<DraftReplyOrigin>, Report> {
        let rows = sqlx::query!(
            r#"
            SELECT o.draft_id, o.trigger, o.opened_at IS NOT NULL AS "opened!"
            FROM email_messages m
            JOIN email_draft_reply_origins o ON o.draft_id = m.id
            WHERE m.thread_id = $1
              AND m.is_draft
              AND NOT m.is_sent
              AND o.user_id = $2
            "#,
            thread_id,
            user.as_ref(),
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(DraftReplyOrigin {
                    draft_id: row.draft_id,
                    trigger: DraftReplyTrigger::from_str(&row.trigger)?,
                    opened: row.opened,
                })
            })
            .collect()
    }

    async fn mark_opened(&self, user: &MacroUserIdStr<'_>, draft_id: Uuid) -> Result<bool, Report> {
        let marked = sqlx::query!(
            "UPDATE email_draft_reply_origins
             SET opened_at = COALESCE(opened_at, NOW())
             WHERE draft_id = $1 AND user_id = $2",
            draft_id,
            user.as_ref(),
        )
        .execute(&self.pool)
        .await?;
        Ok(marked.rows_affected() > 0)
    }
}
