//! Canonical viewer source-id lookup for access-gated entity-property reads.

use sqlx::PgExecutor;

/// Returns every `entity_access.source_id` that grants access to `user_id`:
/// active channel memberships, team memberships, and the user's own id.
pub(crate) async fn load_viewer_source_ids<'e, E>(
    executor: E,
    user_id: &str,
) -> Result<Vec<String>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_scalar!(
        r#"
        WITH viewer AS MATERIALIZED (SELECT $1::text AS id OFFSET 0)
        SELECT cp.channel_id::text AS "source_id!"
        FROM viewer
        CROSS JOIN LATERAL (
            SELECT channel_id
            FROM comms_channel_participants
            WHERE user_id = viewer.id AND left_at IS NULL
            OFFSET 0
        ) cp
        UNION ALL
        SELECT t.team_id::text AS "source_id!"
        FROM team_user t
        WHERE t.user_id = $1
        UNION ALL
        SELECT $1::text AS "source_id!"
        "#,
        user_id,
    )
    .fetch_all(executor)
    .await
}
