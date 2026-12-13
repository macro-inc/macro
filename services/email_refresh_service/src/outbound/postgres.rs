use sqlx::types::uuid;
use sqlx::{Pool, Postgres, Type};

use crate::domain::ports::LinkRepository;

#[derive(Type, Debug, Clone, Copy)]
#[sqlx(type_name = "email_user_provider_enum", rename_all = "UPPERCASE")]
enum DbUserProvider {
    Gmail,
    /// Microsoft Outlook and Microsoft 365.
    Outlook,
}

pub(crate) struct PostgresLinkRepository {
    db: Pool<Postgres>,
}

impl PostgresLinkRepository {
    pub(crate) fn new(db: Pool<Postgres>) -> Self {
        Self { db }
    }
}

impl LinkRepository for PostgresLinkRepository {
    type Error = sqlx::Error;

    async fn fetch_refresh_link_ids(
        &self,
        current_hour: i32,
    ) -> Result<Vec<uuid::Uuid>, Self::Error> {
        let provider_filter = DbUserProvider::Gmail;
        // uses the index idx_links_active_provider_hash_bucket
        sqlx::query_scalar!(
            r#"
        SELECT
            id as "link_id"
        FROM email_links
        WHERE
            is_sync_active = TRUE
            AND provider = $1
            AND (abs(hashtext(id::text)) % 24) = $2
        "#,
            provider_filter as _,
            current_hour
        )
        .fetch_all(&self.db)
        .await
    }

    async fn fetch_health_check_link_ids(
        &self,
        interval_hours: i32,
        bucket: i32,
    ) -> Result<Vec<uuid::Uuid>, Self::Error> {
        let provider_filter = DbUserProvider::Gmail;
        // uses the index idx_links_active_provider_hash_bucket
        sqlx::query_scalar!(
            r#"
        SELECT
            id as "link_id"
        FROM email_links
        WHERE
            is_sync_active = TRUE
            AND provider = $1
            AND (abs(hashtext(id::text)::bigint) % $2::int4) = $3::int4
        "#,
            provider_filter as _,
            interval_hours,
            bucket
        )
        .fetch_all(&self.db)
        .await
    }

    async fn fetch_unused_link_ids(
        &self,
        days: i32,
        limit: i64,
    ) -> Result<Vec<uuid::Uuid>, Self::Error> {
        fetch_unused_link_ids(&self.db, days, limit).await
    }

    async fn fetch_inactive_link_ids(
        &self,
        days: i32,
        limit: i64,
    ) -> Result<Vec<uuid::Uuid>, Self::Error> {
        fetch_inactive_link_ids(&self.db, days, limit).await
    }

    async fn fetch_ownerless_link_ids(&self, limit: i64) -> Result<Vec<uuid::Uuid>, Self::Error> {
        fetch_ownerless_link_ids(&self.db, limit).await
    }
}

/// Fetch links whose owner's "User" row is gone and whose removal has not
/// started. Every owner is a "User" row while its link exists, a promoted
/// shared mailbox's included: that row is deleted only after its link.
pub(crate) async fn fetch_ownerless_link_ids(
    pool: &Pool<Postgres>,
    limit: i64,
) -> Result<Vec<uuid::Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
            SELECT
                l.id AS "link_id!"
            FROM
                public.email_links l
            WHERE
                l.disconnect_requested_at IS NULL
                AND l.deleting_at IS NULL
                AND NOT EXISTS (SELECT 1 FROM public."User" u WHERE u.id = l.macro_id)
                AND l.provider IN ('GMAIL', 'OUTLOOK', 'IMAP')
            ORDER BY
                l.id
            LIMIT $1
            "#,
        limit
    )
    .fetch_all(pool)
    .await
}

/// Fetch at most `limit` link IDs, in id order, that were created > X days ago and have
/// never viewed a thread. A link whose removal started within the last day is skipped, so
/// an hourly run does not queue a purge that is still running; one started earlier is
/// returned again, so a stalled purge is retried once a day.
pub(crate) async fn fetch_unused_link_ids(
    pool: &Pool<Postgres>,
    delete_unused_after_days: i32,
    limit: i64,
) -> Result<Vec<uuid::Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
            SELECT
                l.id AS "link_id!"
            FROM
                public.email_links l
            LEFT JOIN
                public.email_user_history h ON l.id = h.link_id
            WHERE
                l.macro_id NOT LIKE '%@macro.com'
                AND l.created_at < NOW() - (make_interval(days => $1))
                AND l.provider IN ('GMAIL', 'OUTLOOK', 'IMAP')
                AND (l.deleting_at IS NULL OR l.deleting_at < NOW() - INTERVAL '1 day')
            GROUP BY
                l.id
            HAVING
                COUNT(h.link_id) = 0
            ORDER BY
                l.id
            LIMIT $2
            "#,
        delete_unused_after_days,
        limit
    )
    .fetch_all(pool)
    .await
}

/// Fetch at most `limit` link IDs, in id order, where the latest thread viewed was > Y days
/// ago. Skips a link whose removal started within the last day, as
/// [`fetch_unused_link_ids`] does.
pub(crate) async fn fetch_inactive_link_ids(
    pool: &Pool<Postgres>,
    delete_inactive_after_days: i32,
    limit: i64,
) -> Result<Vec<uuid::Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
            SELECT
                l.id AS "link_id!"
            FROM
                public.email_links l
            JOIN
                public.email_user_history h ON l.id = h.link_id
            WHERE
                l.macro_id NOT LIKE '%@macro.com'
                AND l.provider IN ('GMAIL', 'OUTLOOK', 'IMAP')
                AND (l.deleting_at IS NULL OR l.deleting_at < NOW() - INTERVAL '1 day')
            GROUP BY
                l.id
            HAVING
                MAX(h.updated_at) < NOW() - (make_interval(days => $1))
            ORDER BY
                l.id
            LIMIT $2
            "#,
        delete_inactive_after_days,
        limit
    )
    .fetch_all(pool)
    .await
}
