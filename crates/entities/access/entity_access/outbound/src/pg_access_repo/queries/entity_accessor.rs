//! Bounded membership checks for one principal against an entity's accessors.
//!
//! Each query answers "is this principal in the set the matching
//! `get_*_users` query lists" without listing the set. They start from the
//! entity (or channel) key, so the rows read are that entity's grants and the
//! granting channels' or teams' members, never the principal's other grants.
//!
//! The principal is a canonical, lowercased `macro|<email>`. Listing parses
//! each stored id with `MacroUserIdStr`, which lowercases it, so a stored
//! `macro|` id matches when its lowercase equals the principal; the exact
//! comparison comes first because stored ids are normally already lowercase.
//! The case-folded comparison runs as a filter after the entity or channel
//! index narrows the rows, which is why no expression index is needed.
//! Nothing here goes through a process cache: callers see changes at once.

use entity_access_core::models::AccessLevel;
use entity_kind::EntityType;
use macro_user_id::cowlike::CowLike as _;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Whether `principal_id` holds a direct `user` grant, is an active
/// participant of a granting channel, or is a member of a granting team (for
/// a CRM pipeline, one with CRM access, as `entity_audiences` lists them).
///
/// The exact id is probed first: stored ids are normally canonical, so a hit
/// is one index probe per arm. Only a miss also tries the case-folded
/// comparison, which filters every member of the granting channels and teams.
#[tracing::instrument(err, skip(pool, principal_id))]
pub async fn is_entity_user(
    pool: &PgPool,
    entity_id: &Uuid,
    entity_type: EntityType,
    principal_id: &str,
) -> Result<bool, sqlx::Error> {
    let exact = sqlx::query_scalar!(
        r#"
        SELECT (
            EXISTS (
                SELECT 1 FROM entity_access ea
                WHERE ea.entity_id = $1 AND ea.entity_type = $2 AND ea.source_type = 'user'
                  AND ea.source_id = $3
            )
            OR EXISTS (
                SELECT 1 FROM entity_access ea
                JOIN comms_channel_participants cp
                  ON cp.channel_id = ea.source_id::uuid AND cp.user_id = $3
                WHERE ea.entity_id = $1 AND ea.entity_type = $2 AND ea.source_type = 'channel'
                  AND cp.left_at IS NULL
            )
            OR EXISTS (
                SELECT 1 FROM entity_access ea
                JOIN team_user tu ON tu.team_id = ea.source_id::uuid AND tu.user_id = $3
                WHERE ea.entity_id = $1 AND ea.entity_type = $2 AND ea.source_type = 'team'
                  AND ($2 <> 'crm_pipeline' OR tu.crm_access OR tu.team_role <> 'member')
            )
        ) AS "is_user!"
        "#,
        entity_id,
        entity_type.as_ref(),
        principal_id,
    )
    .fetch_one(pool)
    .await?;
    if exact {
        return Ok(true);
    }
    sqlx::query_scalar!(
        r#"
        SELECT (
            EXISTS (
                SELECT 1 FROM entity_access ea
                WHERE ea.entity_id = $1 AND ea.entity_type = $2 AND ea.source_type = 'user'
                  AND ea.source_id LIKE 'macro|%' AND lower(ea.source_id) = $3
            )
            OR EXISTS (
                SELECT 1 FROM entity_access ea
                JOIN comms_channel_participants cp ON cp.channel_id = ea.source_id::uuid
                WHERE ea.entity_id = $1 AND ea.entity_type = $2 AND ea.source_type = 'channel'
                  AND cp.left_at IS NULL
                  AND cp.user_id LIKE 'macro|%' AND lower(cp.user_id) = $3
            )
            OR EXISTS (
                SELECT 1 FROM entity_access ea
                JOIN team_user tu ON tu.team_id = ea.source_id::uuid
                WHERE ea.entity_id = $1 AND ea.entity_type = $2 AND ea.source_type = 'team'
                  AND tu.user_id LIKE 'macro|%' AND lower(tu.user_id) = $3
                  AND ($2 <> 'crm_pipeline' OR tu.crm_access OR tu.team_role <> 'member')
            )
        ) AS "is_user!"
        "#,
        entity_id,
        entity_type.as_ref(),
        principal_id,
    )
    .fetch_one(pool)
    .await
}

/// Whether `principal_id` holds a direct `user` grant that was not inherited
/// from a project.
#[tracing::instrument(err, skip(pool, principal_id))]
pub async fn is_direct_entity_user(
    pool: &PgPool,
    entity_id: &Uuid,
    entity_type: EntityType,
    principal_id: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1 FROM entity_access ea
            WHERE ea.entity_id = $1 AND ea.entity_type = $2 AND ea.source_type = 'user'
              AND ea.granted_from_project_id IS NULL
              AND (ea.source_id = $3
                   OR (ea.source_id LIKE 'macro|%' AND lower(ea.source_id) = $3))
        ) AS "is_user!"
        "#,
        entity_id,
        entity_type.as_ref(),
        principal_id,
    )
    .fetch_one(pool)
    .await
}

/// Whether `principal_id` is an active participant of a channel: the exact
/// id first (one index probe), the case-folded comparison only on a miss.
#[tracing::instrument(err, skip(pool, principal_id))]
pub async fn is_channel_user(
    pool: &PgPool,
    channel_id: &Uuid,
    principal_id: &str,
) -> Result<bool, sqlx::Error> {
    let exact = sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1 FROM comms_channel_participants cp
            WHERE cp.channel_id = $1 AND cp.user_id = $2 AND cp.left_at IS NULL
        ) AS "is_user!"
        "#,
        channel_id,
        principal_id,
    )
    .fetch_one(pool)
    .await?;
    if exact {
        return Ok(true);
    }
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1 FROM comms_channel_participants cp
            WHERE cp.channel_id = $1 AND cp.left_at IS NULL
              AND cp.user_id LIKE 'macro|%' AND lower(cp.user_id) = $2
        ) AS "is_user!"
        "#,
        channel_id,
        principal_id,
    )
    .fetch_one(pool)
    .await
}

/// Explicit accessors whose grant is at least `min_level`: direct user
/// grants, active participants of granting channels and members of granting
/// teams (for a CRM pipeline, those with CRM access), each counted only
/// through a grant at that level or above. One
/// set-based read; link-share access never counts.
#[tracing::instrument(err, skip(pool))]
pub async fn entity_users_at_least(
    pool: &PgPool,
    entity_id: &Uuid,
    entity_type: EntityType,
    min_level: AccessLevel,
) -> Result<Vec<MacroUserIdStr<'static>>, sqlx::Error> {
    let users = sqlx::query_scalar!(
        r#"
        SELECT user_id AS "user_id!" FROM (
            SELECT ea.source_id AS user_id FROM entity_access ea
            WHERE ea.entity_id = $1 AND ea.entity_type = $2 AND ea.source_type = 'user'
              AND ea.access_level >= $3::text::"AccessLevel"

            UNION

            SELECT cp.user_id FROM entity_access ea
            JOIN comms_channel_participants cp
              ON cp.channel_id = ea.source_id::uuid AND cp.left_at IS NULL
            WHERE ea.entity_id = $1 AND ea.entity_type = $2 AND ea.source_type = 'channel'
              AND ea.access_level >= $3::text::"AccessLevel"

            UNION

            SELECT tu.user_id FROM entity_access ea
            JOIN team_user tu ON tu.team_id = ea.source_id::uuid
            WHERE ea.entity_id = $1 AND ea.entity_type = $2 AND ea.source_type = 'team'
              AND ea.access_level >= $3::text::"AccessLevel"
              AND ($2 <> 'crm_pipeline' OR tu.crm_access OR tu.team_role <> 'member')
        ) AS granted
        "#,
        entity_id,
        entity_type.as_ref(),
        min_level.to_string(),
    )
    .fetch_all(pool)
    .await?;

    let mut users: Vec<MacroUserIdStr<'static>> = users
        .iter()
        .filter_map(|user| {
            MacroUserIdStr::parse_from_str(user)
                .ok()
                .map(|user| user.into_owned())
        })
        .collect();
    users.sort_unstable_by(|a, b| a.as_ref().cmp(b.as_ref()));
    users.dedup();
    Ok(users)
}
