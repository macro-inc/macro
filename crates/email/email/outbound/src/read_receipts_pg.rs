//! Postgres persistence for message open tracking.
use chrono::{DateTime, Utc};
use email_core::read_receipts::{
    MessageReadReceipt, ReadReceiptCursor, ReadReceiptEvent, ReadReceiptMessage,
    ReadReceiptRepository, ReadReceiptRequest, ReadReceiptTarget, ReadReceiptToken,
    RecentReadReceipt,
};
use email_links_core::ports::InboxDirectory;
use email_links_outbound::PgEmailLinks;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use sqlx::PgPool;
use uuid::Uuid;

#[cfg(test)]
mod test;

#[derive(Debug, Clone, Copy, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
enum ReadReceiptDevice {
    Computer,
    Phone,
    Unknown,
}

impl From<email_core::read_receipts::ReadReceiptDevice> for ReadReceiptDevice {
    fn from(value: email_core::read_receipts::ReadReceiptDevice) -> Self {
        use email_core::read_receipts::ReadReceiptDevice as Device;
        match value {
            Device::Computer => Self::Computer,
            Device::Phone => Self::Phone,
            Device::Unknown => Self::Unknown,
        }
    }
}

impl From<ReadReceiptDevice> for email_core::read_receipts::ReadReceiptDevice {
    fn from(value: ReadReceiptDevice) -> Self {
        match value {
            ReadReceiptDevice::Computer => Self::Computer,
            ReadReceiptDevice::Phone => Self::Phone,
            ReadReceiptDevice::Unknown => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
enum ReadReceiptSource {
    Image,
    Proxy,
    Macro,
}

impl From<email_core::read_receipts::ReadReceiptSource> for ReadReceiptSource {
    fn from(value: email_core::read_receipts::ReadReceiptSource) -> Self {
        use email_core::read_receipts::ReadReceiptSource as Source;
        match value {
            Source::Image => Self::Image,
            Source::Proxy => Self::Proxy,
            Source::Macro => Self::Macro,
        }
    }
}

impl From<ReadReceiptSource> for email_core::read_receipts::ReadReceiptSource {
    fn from(value: ReadReceiptSource) -> Self {
        match value {
            ReadReceiptSource::Image => Self::Image,
            ReadReceiptSource::Proxy => Self::Proxy,
            ReadReceiptSource::Macro => Self::Macro,
        }
    }
}

/// Read receipt adapter over `email_message_read_receipts` and `email_settings`.
#[derive(Debug, Clone)]
pub struct ReadReceiptPgRepository(pub PgPool);

impl ReadReceiptRepository for ReadReceiptPgRepository {
    #[tracing::instrument(skip(self), err)]
    async fn received_html(
        &self,
        thread_id: Uuid,
        message_id: Uuid,
    ) -> Result<Option<ReadReceiptMessage>, Report> {
        Ok(sqlx::query!(
            r#"SELECT link_id, body_html_sanitized AS "html!", global_id AS "global_id!"
            FROM email_messages WHERE id = $1 AND thread_id = $2 AND NOT is_sent AND NOT is_draft
              AND body_html_sanitized IS NOT NULL AND global_id IS NOT NULL"#,
            message_id,
            thread_id
        )
        .fetch_optional(&self.0)
        .await?
        .map(|row| ReadReceiptMessage {
            link_id: row.link_id,
            html: row.html,
            global_id: row.global_id,
        }))
    }

    #[tracing::instrument(skip_all, err)]
    async fn record_authenticated(
        &self,
        target: &ReadReceiptTarget,
        viewer: &MacroUserIdStr<'_>,
        sender_inboxes: &[Uuid],
        at: DateTime<Utc>,
        debounce_after: DateTime<Utc>,
        device: email_core::read_receipts::ReadReceiptDevice,
    ) -> Result<bool, Report> {
        let mut transaction = self.0.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *transaction)
            .await?;
        // Serialize on the same receipt row as pixel writes. The next statement
        // gets a fresh snapshot, so simultaneous opens by one reader deduplicate.
        let receipt = sqlx::query!(
            r#"SELECT r.message_id, m.link_id, u.macro_user_id AS "user_id!"
            FROM email_message_read_receipts r JOIN email_messages m ON m.id = r.message_id
            JOIN "User" u ON u.id = $2 AND u.macro_user_id IS NOT NULL
            WHERE r.token = $1 AND m.global_id = $4 AND m.is_sent AND NOT (m.link_id = ANY($3))
            FOR UPDATE OF r"#,
            target.token.as_str(),
            viewer.as_ref(),
            sender_inboxes,
            target.global_id,
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(receipt) = receipt else {
            transaction.commit().await?;
            return Ok(false);
        };
        let recent = sqlx::query_file_scalar!(
            "src/read_receipts_pg/reader_debounce.sql",
            receipt.message_id,
            receipt.user_id,
            debounce_after
        )
        .fetch_one(&mut *transaction)
        .await?;
        if recent {
            transaction.commit().await?;
            return Ok(false);
        }
        sqlx::query!("UPDATE email_message_read_receipts SET open_count = open_count + 1, recorded_open_count = recorded_open_count + 1, first_opened_at = COALESCE(first_opened_at, $2), last_opened_at = GREATEST(last_opened_at, $2) WHERE message_id = $1",
            receipt.message_id, at).execute(&mut *transaction).await?;
        let device = ReadReceiptDevice::from(device);
        sqlx::query_file!(
            "src/read_receipts_pg/record_macro_event.sql",
            Uuid::now_v7(),
            receipt.message_id,
            receipt.link_id,
            at,
            device as ReadReceiptDevice,
            receipt.user_id
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(true)
    }

    #[tracing::instrument(skip(self), err)]
    async fn tracking_enabled(&self, link_id: Uuid) -> Result<bool, Report> {
        Ok(sqlx::query_scalar!(
            "SELECT read_receipts_enabled FROM email_settings WHERE link_id = $1",
            link_id
        )
        .fetch_optional(&self.0)
        .await?
        .unwrap_or(true))
    }

    #[tracing::instrument(skip(self, candidate), err)]
    async fn message_token(
        &self,
        message_id: Uuid,
        candidate: &ReadReceiptToken,
    ) -> Result<ReadReceiptToken, Report> {
        // The no-op update returns the existing token, including under a concurrent insert.
        let stored = sqlx::query_scalar!(
            r#"INSERT INTO email_message_read_receipts (message_id, token)
            VALUES ($1, $2)
            ON CONFLICT (message_id) DO UPDATE SET token = email_message_read_receipts.token
            RETURNING token"#,
            message_id,
            candidate.as_str(),
        )
        .fetch_one(&self.0)
        .await?;
        ReadReceiptToken::parse(&stored)
            .ok_or_else(|| rootcause::report!("stored read receipt token is malformed"))
    }

    #[tracing::instrument(skip(self, token), err)]
    async fn record_open(
        &self,
        token: &ReadReceiptToken,
        at: DateTime<Utc>,
        debounce_after: DateTime<Utc>,
        request: ReadReceiptRequest,
    ) -> Result<bool, Report> {
        let mut transaction = self.0.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *transaction)
            .await?;
        let device = ReadReceiptDevice::from(request.device);
        let source = ReadReceiptSource::from(request.source);
        let counted = sqlx::query_file!(
            "src/read_receipts_pg/record_open.sql",
            token.as_str(),
            at,
            debounce_after,
            Uuid::now_v7(),
            device as ReadReceiptDevice,
            source as ReadReceiptSource,
        )
        .execute(&mut *transaction)
        .await?
        .rows_affected();
        transaction.commit().await?;
        Ok(counted > 0)
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn accessible_inboxes(&self, user: &MacroUserIdStr<'_>) -> Result<Vec<Uuid>, Report> {
        Ok(PgEmailLinks::new(self.0.clone())
            .accessible_inboxes(user.as_ref())
            .await?
            .into_iter()
            .map(|link| link.id)
            .collect())
    }

    #[tracing::instrument(skip(self), err)]
    async fn thread_receipts(
        &self,
        thread_id: Uuid,
        limit: i64,
    ) -> Result<Vec<MessageReadReceipt>, Report> {
        let mut transaction = self.0.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *transaction)
            .await?;
        let rows = sqlx::query!(
            r#"SELECT r.message_id, r.open_count, r.first_opened_at, r.last_opened_at,
                r.open_count - r.recorded_open_count AS "historical_open_count!"
            FROM email_message_read_receipts r
            JOIN email_messages m ON m.id = r.message_id
            WHERE m.thread_id = $1 AND m.is_sent
            ORDER BY m.internal_date_ts DESC NULLS LAST, r.message_id
            LIMIT $2"#,
            thread_id,
            limit,
        )
        .fetch_all(&mut *transaction)
        .await?;
        transaction.commit().await?;
        rows.into_iter()
            .map(|row| {
                Ok(MessageReadReceipt {
                    message_id: row.message_id,
                    open_count: u32::try_from(row.open_count)?,
                    first_opened_at: row.first_opened_at,
                    last_opened_at: row.last_opened_at,
                    historical_open_count: u32::try_from(row.historical_open_count)?,
                })
            })
            .collect()
    }

    #[tracing::instrument(skip_all, err, fields(message_id = %message_id))]
    async fn message_events(
        &self,
        thread_id: Uuid,
        message_id: Uuid,
        before: Option<&ReadReceiptCursor>,
        limit: i64,
    ) -> Result<Vec<ReadReceiptEvent>, Report> {
        let mut transaction = self.0.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *transaction)
            .await?;
        let rows = sqlx::query_file!(
            "src/read_receipts_pg/message_events.sql",
            message_id,
            thread_id,
            before.map(|cursor| cursor.observed_at),
            before.map(|cursor| cursor.id),
            limit,
        )
        .fetch_all(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(rows
            .into_iter()
            .map(|row| ReadReceiptEvent {
                id: row.id,
                message_id: row.message_id,
                observed_at: row.observed_at,
                device: row.device.into(),
                source: row.source.into(),
                user_id: row.user_id,
                reader_name: row.reader_name,
            })
            .collect())
    }

    #[tracing::instrument(skip_all, err)]
    async fn recent_events(
        &self,
        link_ids: &[Uuid],
        before: Option<&ReadReceiptCursor>,
        limit: i64,
    ) -> Result<Vec<RecentReadReceipt>, Report> {
        let mut transaction = self.0.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *transaction)
            .await?;
        let rows = sqlx::query_file!(
            "src/read_receipts_pg/recent_events.sql",
            link_ids,
            before.map(|cursor| cursor.observed_at),
            before.map(|cursor| cursor.id),
            limit,
        )
        .fetch_all(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(rows
            .into_iter()
            .map(|row| RecentReadReceipt {
                event: ReadReceiptEvent {
                    id: row.id,
                    message_id: row.message_id,
                    observed_at: row.observed_at,
                    device: row.device.into(),
                    source: row.source.into(),
                    user_id: row.user_id,
                    reader_name: row.reader_name,
                },
                thread_id: row.thread_id,
                link_id: row.link_id,
            })
            .collect())
    }
}
