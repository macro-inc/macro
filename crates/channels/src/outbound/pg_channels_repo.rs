/// Silent historical persistence and transaction-aware activity updates.
pub mod historical;
#[cfg(feature = "list")]
#[cfg(feature = "list")]
mod references;

#[cfg(test)]
mod tests;

mod access_requests;
mod agent_dm;
mod channel_agents;
mod one_to_one_dms;

#[cfg(feature = "attachment")]
use crate::domain::ports::ChannelAttachmentRepo;
#[cfg(feature = "list")]
use crate::domain::ports::{ChannelListRepo, ChannelListUserRepo};
use crate::domain::{
    models::{
        Activity, ActivityType, AttachmentChannelReference, AttachmentCommentReference,
        AttachmentEntityReference, AttachmentGenericReference, BotId, BotSenderProfile,
        ChannelAttachment, ChannelAttachmentType, ChannelInfo, ChannelListItem, ChannelMessage,
        ChannelMetadata, ChannelParticipant, ChannelPreviewRow, ChannelType,
        ChannelWithParticipants, CountedReaction, CreateChannelRequest, CreateEntityMentionOptions,
        CreatedChannel, EntityMention, GetChannelsParams, GetThreadReplyRowsParams, LatestMessage,
        MessageAttachment, NameLookup, ParticipantRole, PatchChannelRequest, RecentChannelMessage,
        ReferencedShareItemType, ThreadData, ThreadInfo, ThreadReply, ThreadReplyRow,
        TopLevelMessageRow, UserName, fallback_user_name,
    },
    ports::ChannelRepo,
};
use anyhow::Context;
use channel_sender::ChannelSender;
use chrono::{DateTime, Utc};
#[cfg(feature = "list")]
use filter_ast::Expr;
#[cfg(feature = "list")]
use item_filters::ast::{
    LiteralTree,
    channel::{ChannelLiteral, ChannelThreadLiteral},
};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use models_pagination::{CreatedAt, Query};
#[cfg(feature = "list")]
use recursion::CollapsibleExt;
use sqlx::{Executor, PgPool, Postgres};
#[cfg(feature = "list")]
use sqlx::{QueryBuilder, Row, postgres::PgRow};
use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use uuid::Uuid;

/// Add or revive an active participant, returning whether membership changed.
async fn add_participant<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    channel_id: Uuid,
    user_id: &str,
    role: ParticipantRole,
) -> anyhow::Result<bool> {
    let result = sqlx::query!(
        r#"
        INSERT INTO comms_channel_participants (channel_id, user_id, role)
        VALUES ($1, $2, $3)
        ON CONFLICT (channel_id, user_id) DO UPDATE
        SET role = EXCLUDED.role,
            joined_at = now(),
            left_at = NULL
        WHERE comms_channel_participants.left_at IS NOT NULL
        "#,
        channel_id,
        user_id,
        role as ParticipantRole,
    )
    .execute(executor)
    .await
    .context("unable to add participant to channel")?;
    Ok(result.rows_affected() > 0)
}

/// Record channel activity so the channel sorts as recently updated.
async fn touch_channel_updated_at<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    channel_id: Uuid,
) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        UPDATE comms_channels
        SET updated_at = $2
        WHERE id = $1
        "#,
        channel_id,
        Utc::now(),
    )
    .execute(executor)
    .await
    .context("unable to update the channel updated_at timestamp")?;
    Ok(())
}

/// Postgres-backed repository for channels.
#[derive(Clone)]
pub struct PgChannelsRepo {
    pool: PgPool,
}

impl PgChannelsRepo {
    /// Create a new repo with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[cfg(feature = "list")]
fn bot_profile_for_sender(
    profiles: &HashMap<BotId, BotSenderProfile>,
    sender_id: &str,
) -> Option<BotSenderProfile> {
    use bot_id::BotIdStr;

    let bot_id = BotIdStr::parse_from_str(sender_id).ok()?.bot_id();
    profiles.get(&bot_id).cloned()
}

/// Intermediate row for channel-level attachments.
#[derive(Debug, sqlx::FromRow)]
struct ChannelAttachmentRow {
    id: Uuid,
    channel_id: Uuid,
    message_id: Uuid,
    sender_id: String,
    entity_type: String,
    entity_id: String,
    width: Option<i32>,
    height: Option<i32>,
    created_at: chrono::DateTime<chrono::Utc>,
}

/// Intermediate row for channel participants.
#[derive(Debug, sqlx::FromRow)]
struct ParticipantRow {
    channel_id: Uuid,
    user_id: String,
    role: ParticipantRole,
    joined_at: chrono::DateTime<chrono::Utc>,
    left_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Intermediate row for channel info.
#[derive(Debug, sqlx::FromRow)]
struct ChannelInfoRow {
    id: Uuid,
    name: Option<String>,
    channel_type: ChannelType,
    org_id: Option<i64>,
    team_id: Option<Uuid>,
}

/// Intermediate row for batch channel preview lookups.
#[derive(Debug, sqlx::FromRow)]
struct ChannelPreviewQueryRow {
    profile_picture_id: Option<Uuid>,
    id: Uuid,
    name: Option<String>,
    channel_type: ChannelType,
    org_id: Option<i64>,
    team_id: Option<Uuid>,
    has_access: bool,
}

/// Intermediate row for user display-name lookups.
#[derive(Debug, sqlx::FromRow)]
struct UserDisplayNameRow {
    user_profile_id: String,
    first_name: Option<String>,
    last_name: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct UserIdRow {
    user_id: String,
}

#[derive(Debug, sqlx::FromRow)]
struct MacroUserIdRow {
    user_id: String,
}

#[derive(Debug, sqlx::FromRow)]
struct ChannelIdRow {
    id: Uuid,
}

#[derive(Debug, sqlx::FromRow)]
struct ExistsRow {
    exists: bool,
}

async fn create_activity<'e, E>(executor: E, channel_id: Uuid, user_id: &str) -> anyhow::Result<()>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query!(
        r#"
        INSERT INTO comms_activity (id, user_id, channel_id, created_at, updated_at)
        VALUES ($1, $2, $3, NOW(), NOW())
        "#,
        macro_uuid::generate_uuid_v7(),
        user_id,
        channel_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

async fn get_channel_participants_for_thread_id(
    pool: &PgPool,
    thread_id: Uuid,
) -> anyhow::Result<Vec<MacroUserIdStr<'static>>> {
    let rows = sqlx::query_as!(
        MacroUserIdRow,
        r#"
        SELECT DISTINCT id AS "user_id!" FROM (
            SELECT m.sender_id AS id
            FROM comms_messages m
            JOIN comms_channel_participants cp
              ON m.parent_entity_type = 'channel' AND m.parent_entity_id = cp.channel_id::text AND cp.user_id = m.sender_id
            WHERE (m.id = $1 OR m.thread_id = $1)
              AND m.deleted_at IS NULL
              AND m.kind = 'message'
              AND cp.left_at IS NULL
            UNION
            SELECT em.entity_id AS id
            FROM comms_entity_mentions em
            JOIN comms_messages m ON m.id::text = em.source_entity_id
            JOIN comms_channel_participants cp
              ON m.parent_entity_type = 'channel' AND m.parent_entity_id = cp.channel_id::text AND cp.user_id = em.entity_id
            WHERE (m.id = $1 OR m.thread_id = $1)
              AND m.deleted_at IS NULL
              AND em.source_entity_type = 'message'
              AND em.entity_type = 'user'
              AND cp.left_at IS NULL
        ) AS combined
        "#,
        thread_id,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| MacroUserIdStr::try_from(row.user_id).ok())
        .collect())
}

fn static_channel_name(
    channel_type: ChannelType,
    channel_name: Option<&str>,
    channel_id: Uuid,
) -> String {
    if let Some(name) = channel_name {
        return name.to_string();
    }

    match channel_type {
        ChannelType::Public => {
            tracing::warn!(channel_id=%channel_id, "public channel should have a name");
            "Public".to_string()
        }
        ChannelType::Team => {
            tracing::warn!(channel_id=%channel_id, "team channel should have a name");
            "Team".to_string()
        }
        ChannelType::Private | ChannelType::DirectMessage => String::new(),
    }
}

async fn resolve_channel_display_name(
    pool: &PgPool,
    info: &ChannelInfo,
    viewer_user_id: MacroUserIdStr<'_>,
) -> anyhow::Result<String> {
    match info.channel_type {
        ChannelType::Public | ChannelType::Team => Ok(static_channel_name(
            info.channel_type,
            info.name.as_deref(),
            info.id,
        )),
        ChannelType::Private
            if info
                .name
                .as_ref()
                .is_some_and(|name| !name.trim().is_empty()) =>
        {
            Ok(info.name.clone().unwrap_or_default())
        }
        ChannelType::Private | ChannelType::DirectMessage => {
            let principals = load_active_participant_principals(pool, info.id).await?;
            let user_ids: Vec<MacroUserIdStr<'static>> = principals
                .iter()
                .filter_map(|principal| MacroUserIdStr::try_from(principal.clone()).ok())
                .collect();
            let bot_ids: Vec<BotId> = principals
                .iter()
                .filter_map(|principal| {
                    bot_id::BotIdStr::parse_from_str(principal)
                        .ok()
                        .map(|id| id.bot_id())
                })
                .collect();
            let name_lookup = load_user_display_names(pool, &user_ids).await?;
            let bot_name_lookup = load_bot_display_names(pool, &bot_ids).await?;
            let display_name = |principal: &String| {
                principal_display_name(principal, &name_lookup, &bot_name_lookup)
            };

            if matches!(info.channel_type, ChannelType::DirectMessage)
                && principals
                    .iter()
                    .any(|principal| principal == viewer_user_id.as_ref())
            {
                if let Some(name) = principals
                    .iter()
                    .filter(|principal| principal.as_str() != viewer_user_id.as_ref())
                    .find_map(display_name)
                {
                    return Ok(name);
                }

                tracing::warn!(channel_id=%info.id, "direct message channel has no other participant");
                return Ok("Unknown".to_string());
            }

            Ok(principals
                .iter()
                .filter_map(display_name)
                .collect::<Vec<_>>()
                .join(", "))
        }
    }
}

/// Display name for a participant principal: users resolve through the name
/// lookup, bots through the bot-name lookup (Macro AI is code-defined).
/// Unrecognized principals yield `None`.
pub(super) fn principal_display_name(
    principal: &str,
    name_lookup: &NameLookup,
    bot_name_lookup: &HashMap<BotId, String>,
) -> Option<String> {
    if let Ok(user_id) = MacroUserIdStr::try_from(principal.to_string()) {
        return Some(id_to_display_name(&user_id, name_lookup));
    }
    let bot_id = bot_id::BotIdStr::parse_from_str(principal).ok()?.bot_id();
    if bot_id == bot_id::MACRO_AI_BOT_ID {
        return Some(bot_id::MACRO_AI_NAME.to_string());
    }
    Some(
        bot_name_lookup
            .get(&bot_id)
            .cloned()
            .unwrap_or_else(|| "Bot".to_string()),
    )
}

async fn load_active_participant_principals(
    pool: &PgPool,
    channel_id: Uuid,
) -> anyhow::Result<Vec<String>> {
    let rows = sqlx::query_as!(
        UserIdRow,
        r#"
        SELECT user_id
        FROM comms_channel_participants
        WHERE channel_id = $1 AND left_at IS NULL
        ORDER BY joined_at ASC, user_id ASC
        "#,
        channel_id,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|row| row.user_id).collect())
}

pub(super) async fn load_bot_display_names(
    pool: &PgPool,
    bot_ids: &[BotId],
) -> Result<HashMap<BotId, String>, sqlx::Error> {
    if bot_ids.is_empty() {
        return Ok(HashMap::new());
    }
    // First-party bots have no row; their names come from the registry.
    let mut names: HashMap<BotId, String> = bot_ids
        .iter()
        .filter_map(|bot_id| bot_id::system_bot(*bot_id).map(|bot| (*bot_id, bot.name.to_owned())))
        .collect();
    let uuids: Vec<Uuid> = bot_ids
        .iter()
        .filter(|bot_id| !bot_id::is_system_bot(**bot_id))
        .map(|bot_id| bot_id.as_uuid())
        .collect();
    if uuids.is_empty() {
        return Ok(names);
    }
    let rows = sqlx::query!(
        r#"
        SELECT id, name
        FROM bots
        WHERE id = ANY($1) AND deleted_at IS NULL
        "#,
        &uuids,
    )
    .fetch_all(pool)
    .await?;
    names.extend(
        rows.into_iter()
            .map(|row| (BotId::new_from_uuid(row.id), row.name)),
    );
    Ok(names)
}

pub(super) async fn load_user_display_names(
    pool: &PgPool,
    user_ids: &[MacroUserIdStr<'static>],
) -> Result<NameLookup, sqlx::Error> {
    if user_ids.is_empty() {
        return Ok(NameLookup::new());
    }

    let user_id_strings: Vec<String> = user_ids
        .iter()
        .map(|user_id| user_id.as_ref().to_string())
        .collect();
    let user_ids_by_string: HashMap<_, _> = user_ids
        .iter()
        .map(|user_id| (user_id.as_ref().to_string(), user_id.clone()))
        .collect();

    let rows = sqlx::query_as!(
        UserDisplayNameRow,
        r#"
        SELECT u.id AS user_profile_id, mui.first_name, mui.last_name
        FROM macro_user_info mui
        JOIN "User" u ON mui.macro_user_id = u.macro_user_id
        WHERE u.id = ANY($1)
        "#,
        &user_id_strings,
    )
    .fetch_all(pool)
    .await?;

    let mut lookup = NameLookup::with_capacity(rows.len());
    for row in rows {
        let Some(name) = display_name(row.first_name.as_deref(), row.last_name.as_deref()) else {
            continue;
        };
        let Some(user_id) = user_ids_by_string.get(&row.user_profile_id) else {
            continue;
        };
        lookup.insert(user_id.clone(), name);
    }

    Ok(lookup)
}

fn display_name(first_name: Option<&str>, last_name: Option<&str>) -> Option<String> {
    const NA: &str = "N/A";
    match (
        first_name.filter(|value| *value != NA),
        last_name.filter(|value| *value != NA),
    ) {
        (None, None) => None,
        (None, Some(last_name)) => Some(last_name.to_string()),
        (Some(first_name), None) => Some(first_name.to_string()),
        (Some(first_name), Some(last_name)) => Some(format!("{first_name} {last_name}")),
    }
}

fn id_to_display_name(user_id: &MacroUserIdStr<'static>, name_lookup: &NameLookup) -> String {
    match name_lookup.get(user_id) {
        Some(name) if !name.trim().is_empty() => name.clone(),
        _ => fallback_user_name(user_id),
    }
}

/// Candidate set of channels the viewer participates in.
///
/// Reads the viewer's memberships with their activity, then each channel by
/// primary key, with both behind `OFFSET 0` fences. A plain join lets the
/// planner push a page's cursor onto `comms_channels` and scan that whole
/// table for it, which on default cost settings it did for most keyset pages
/// of a viewer in 15,000 channels. Fenced, a page reads the viewer's channels
/// and no others, whatever the plan. The activity join sits inside the
/// membership fence so the viewer's activity is read once by user rather than
/// probed once per channel, which doubled the reads of a page sorted by view
/// time.
#[cfg(feature = "list")]
static CHANNEL_LIST_PREFIX: &str = r#"
    WITH user_channels AS (
        SELECT c.*, m.viewed_at
        FROM (
            SELECT cp.channel_id, a.viewed_at
            FROM comms_channel_participants cp
            LEFT JOIN comms_activity a ON a.channel_id = cp.channel_id AND a.user_id = $1
            WHERE cp.user_id = $1 AND cp.left_at IS NULL
            OFFSET 0
        ) m
        CROSS JOIN LATERAL (
            SELECT c.*
            FROM comms_channels c
            WHERE c.id = m.channel_id
            OFFSET 0
        ) c
        WHERE TRUE
"#;

/// Candidate set of channels the viewer participates in, for a filter on the
/// viewer's notification state ([`build_channel_notification_state_clause`]),
/// including one that also names ids or teams.
///
/// The same unfenced join every joined page used before
/// [`CHANNEL_LIST_PREFIX`]. On statistics that put the viewer at one
/// notification, the planner here hashed the viewer's channel notifications
/// once against the candidates (110 ms for a `NOT done` over 15,000 channels
/// and 147,000 done notifications), where behind the fences it rescanned them
/// for every candidate and ran past the 15 s timeout. It keeps that earlier
/// join's plans, including the cursor on `comms_channels` the fences prevent.
#[cfg(feature = "list")]
static CHANNEL_LIST_PREFIX_BY_CHANNEL: &str = r#"
    WITH user_channels AS (
        SELECT c.*, a.viewed_at
        FROM comms_channels c
        INNER JOIN comms_channel_participants cp ON cp.channel_id = c.id
        LEFT JOIN comms_activity a ON a.channel_id = c.id AND a.user_id = $1
        WHERE cp.user_id = $1 AND cp.left_at IS NULL
"#;

/// Candidate set of channels the viewer participates in, for a filter whose
/// every match is a channel it names by id or a channel of a team it names
/// ([`channel_filter_keys_channels`]).
///
/// Reads those channels first, by `comms_channels_pkey` or
/// `idx_comms_channels_team_id`, with the filter inside an `OFFSET 0` fence,
/// then keeps the ones the viewer participates in. Starting from the
/// viewer's memberships would read all of them to answer for one id. The
/// filter is completed by [`CHANNEL_LIST_KEYED_CLOSE`].
#[cfg(feature = "list")]
static CHANNEL_LIST_PREFIX_KEYED: &str = r#"
    WITH user_channels AS (
        SELECT c.*, a.viewed_at
        FROM (
            SELECT c.*
            FROM comms_channels c
            WHERE TRUE
"#;

#[cfg(feature = "list")]
static CHANNEL_LIST_KEYED_CLOSE: &str = r#"
            OFFSET 0
        ) c
        LEFT JOIN LATERAL (
            SELECT a.viewed_at
            FROM comms_activity a
            WHERE a.channel_id = c.id AND a.user_id = $1
            OFFSET 0
        ) a ON TRUE
        WHERE EXISTS (
            SELECT 1
            FROM comms_channel_participants cp
            WHERE cp.channel_id = c.id
              AND cp.user_id = $1
              AND cp.left_at IS NULL
        )
"#;

/// Candidate set used when the filter mentions [`ChannelLiteral::IsParticipant`]
/// without requiring it and admits only channels it names by id (a by-id read):
/// every channel the user can open, as entity access decides. That is the
/// channels they participate in, team channels of their teams (view-only until
/// they join), and public channels. A by-id read then answers like the REST
/// channel read, while lists, favorites and CRM associations, which do not
/// mention participation, stay bounded by membership.
///
/// The named ids bound the rows, so the viewer's activity is looked up per
/// candidate behind an `OFFSET 0` fence. A plain join lets a generic plan on
/// stale statistics hash or nested-loop the viewer's whole activity against
/// every candidate (1.9 s at 4,000 ids for a viewer in 15,000 channels).
#[cfg(feature = "list")]
static CHANNEL_LIST_PREFIX_NAMED_CHANNELS: &str = r#"
    WITH user_channels AS (
        SELECT c.*, a.viewed_at
        FROM comms_channels c
        LEFT JOIN LATERAL (
            SELECT a.viewed_at
            FROM comms_activity a
            WHERE a.channel_id = c.id AND a.user_id = $1
            OFFSET 0
        ) a ON TRUE
        WHERE (
            c.channel_type = 'public'
            OR EXISTS (
                SELECT 1
                FROM comms_channel_participants cp
                WHERE cp.channel_id = c.id
                  AND cp.user_id = $1
                  AND cp.left_at IS NULL
            )
            OR (
                c.channel_type = 'team'
                AND EXISTS (
                    SELECT 1
                    FROM team_user tu
                    WHERE tu.team_id = c.team_id
                      AND tu.user_id = $1
                )
            )
        )
"#;

/// Candidate set used when the filter mentions [`ChannelLiteral::IsParticipant`]:
/// channels the user actively participates in, plus team channels of their teams
/// they have not joined (so `IsParticipant(false)` has rows to match).
#[cfg(feature = "list")]
static CHANNEL_LIST_PREFIX_WITH_TEAM_CHANNELS: &str = r#"
    WITH user_channels AS (
        SELECT c.*, a.viewed_at
        FROM comms_channels c
        LEFT JOIN comms_activity a ON a.channel_id = c.id AND a.user_id = $1
        WHERE (
            EXISTS (
                SELECT 1
                FROM comms_channel_participants cp
                WHERE cp.channel_id = c.id
                  AND cp.user_id = $1
                  AND cp.left_at IS NULL
            )
            OR (
                c.channel_type = 'team'
                AND EXISTS (
                    SELECT 1
                    FROM team_user tu
                    WHERE tu.team_id = c.team_id
                      AND tu.user_id = $1
                )
            )
        )
"#;

#[cfg(feature = "list")]
static CHANNEL_LIST_SELECT: &str = r#"
    ),
    paged_channels AS (
        SELECT uc.*
        FROM user_channels uc
        WHERE
            ($4::timestamptz IS NULL)
            OR
            ((CASE $2
                WHEN 'created_at' THEN uc.created_at
                WHEN 'viewed_at' THEN COALESCE(uc.viewed_at, '1970-01-01 00:00:00+00')
                WHEN 'viewed_updated' THEN COALESCE(uc.viewed_at, uc.updated_at)
                ELSE uc.updated_at
            END), uc.id::text) < ($4, $5)
        ORDER BY (CASE $2
            WHEN 'created_at' THEN uc.created_at
            WHEN 'viewed_at' THEN COALESCE(uc.viewed_at, '1970-01-01 00:00:00+00')
            WHEN 'viewed_updated' THEN COALESCE(uc.viewed_at, uc.updated_at)
            ELSE uc.updated_at
        END) DESC, uc.id::text DESC
        LIMIT $3
    )
    SELECT
        pc.id as "id",
        pc.name as "name",
        pc.channel_type as "channel_type",
        pc.org_id as "org_id",
        pc.team_id as "team_id",
        pc.auto_join_team as "auto_join_team",
        pc.created_at as "created_at",
        pc.updated_at as "updated_at",
        pc.owner_id as "owner_id",
        cpj.participants as "participants_json",
        EXISTS (
            SELECT 1
            FROM comms_channel_participants cp_active
            WHERE cp_active.channel_id = pc.id
              AND cp_active.user_id = $1
              AND cp_active.left_at IS NULL
        ) as "is_participant"
    FROM paged_channels pc
    -- Per channel: a grouped join over the whole page is re-aggregated once
    -- per page row when the page is estimated at one row.
    LEFT JOIN LATERAL (
        SELECT ARRAY_AGG(
            json_build_object(
                'channel_id', cp.channel_id,
                'user_id', cp.user_id,
                'role', cp.role,
                'joined_at', cp.joined_at,
                'left_at', cp.left_at
            )
        ) as participants
        FROM comms_channel_participants cp
        WHERE cp.channel_id = pc.id
          AND cp.left_at IS NULL
    ) cpj ON TRUE
    ORDER BY (CASE $2
        WHEN 'created_at' THEN pc.created_at
        WHEN 'viewed_at' THEN COALESCE(pc.viewed_at, '1970-01-01 00:00:00+00')
        WHEN 'viewed_updated' THEN COALESCE(pc.viewed_at, pc.updated_at)
        ELSE pc.updated_at
    END) DESC, pc.id::text DESC
"#;

/// Matches channels where the user has a live notification in `state`.
///
/// Each candidate channel is one seek on `idx_user_notification_viewer_entity`,
/// whose key is the user, the entity and the state, so the cost is bounded by
/// the user's channels. Collecting the user's notified channels into an array
/// first reads every notification the user has in `state`: the planner reaches
/// them through `(user_id, state)` and discards other entity types on the heap,
/// which for a user with many pull request notifications is most of the read.
#[cfg(feature = "list")]
fn build_channel_notification_state_clause(state: item_filters::NotificationState) -> String {
    let predicate = notification_state_predicate(state);
    format!(
        r#"EXISTS (
            SELECT 1
            FROM user_notification un
            WHERE un.user_id = $1
              AND un.deleted_at IS NULL
              AND un.event_item_type = 'channel'
              AND un.event_item_id = (c.id)::text
              AND {predicate}
        )"#
    )
}

#[cfg(feature = "list")]
fn notification_state_bit(state: item_filters::NotificationState) -> u8 {
    match state {
        item_filters::NotificationState::Unseen => 1,
        item_filters::NotificationState::Seen => 2,
        item_filters::NotificationState::Done => 4,
    }
}

/// States matched by a subtree made only of notification literals joined by OR.
#[cfg(feature = "list")]
fn notification_state_set<T>(
    expr: &Expr<T>,
    state_of: impl Fn(&T) -> Option<item_filters::NotificationState> + Copy,
) -> Option<u8> {
    match expr {
        Expr::Literal(literal) => state_of(literal).map(notification_state_bit),
        Expr::Or(left, right) => {
            Some(notification_state_set(left, state_of)? | notification_state_set(right, state_of)?)
        }
        Expr::And(..) | Expr::Not(_) => None,
    }
}

#[cfg(feature = "list")]
fn collect_conjuncts<'a, T>(expr: &'a Expr<T>, conjuncts: &mut Vec<&'a Expr<T>>) {
    match expr {
        Expr::And(left, right) => {
            collect_conjuncts(left, conjuncts);
            collect_conjuncts(right, conjuncts);
        }
        _ => conjuncts.push(expr),
    }
}

/// Drops each notification conjunct that a narrower one on the same AND chain
/// implies. The Home unread feed sends `(unseen OR seen) AND unseen`, which
/// matches exactly what `unseen` does, but every notification conjunct is its
/// own read of the user's notifications.
#[cfg(feature = "list")]
fn drop_implied_notification_conjuncts<T: Clone>(
    expr: &Expr<T>,
    state_of: impl Fn(&T) -> Option<item_filters::NotificationState> + Copy,
) -> Expr<T> {
    let mut conjuncts = Vec::new();
    collect_conjuncts(expr, &mut conjuncts);
    let sets: Vec<Option<u8>> = conjuncts
        .iter()
        .map(|conjunct| notification_state_set(conjunct, state_of))
        .collect();
    let implied = |index: usize, set: u8| {
        sets.iter().enumerate().any(|(other_index, other)| {
            other.is_some_and(|other| {
                other_index != index
                    && other & set == other
                    && (other != set || other_index < index)
            })
        })
    };
    conjuncts
        .into_iter()
        .enumerate()
        .filter(|(index, _)| sets[*index].is_none_or(|set| !implied(*index, set)))
        .map(|(_, conjunct)| conjunct.clone())
        .reduce(Expr::and)
        .unwrap_or_else(|| expr.clone())
}

#[cfg(feature = "list")]
fn channel_literal_state(literal: &ChannelLiteral) -> Option<item_filters::NotificationState> {
    match literal {
        ChannelLiteral::NotificationState(state) => Some(*state),
        _ => None,
    }
}

#[cfg(feature = "list")]
fn channel_thread_literal_state(
    literal: &ChannelThreadLiteral,
) -> Option<item_filters::NotificationState> {
    match literal {
        ChannelThreadLiteral::NotificationState(state) => Some(*state),
        _ => None,
    }
}

#[cfg(feature = "list")]
fn build_channel_list_filter(ast: Option<&Expr<ChannelLiteral>>) -> String {
    let Some(expr) = ast else {
        return String::new();
    };
    let formatting = expr.collapse_frames(|frame: filter_ast::ExprFrame<String, _>| match frame {
        filter_ast::ExprFrame::And(a, b) => match (a.is_empty(), b.is_empty()) {
            (true, true) => String::new(),
            (true, false) => b,
            (false, true) => a,
            (false, false) => format!("({a} AND {b})"),
        },
        filter_ast::ExprFrame::Or(a, b) => match (a.is_empty(), b.is_empty()) {
            (true, true) => String::new(),
            (true, false) => b,
            (false, true) => a,
            (false, false) => format!("({a} OR {b})"),
        },
        filter_ast::ExprFrame::Not(a) => {
            if a.is_empty() {
                String::new()
            } else {
                format!("(NOT {a})")
            }
        }
        filter_ast::ExprFrame::Literal(ChannelLiteral::ChannelId(id)) => format!("c.id = '{id}'"),
        filter_ast::ExprFrame::Literal(ChannelLiteral::OrganizationId(org_id)) => {
            format!("c.org_id = {org_id}")
        }
        filter_ast::ExprFrame::Literal(ChannelLiteral::TeamId(team_id)) => {
            format!("c.team_id = '{team_id}'")
        }
        filter_ast::ExprFrame::Literal(ChannelLiteral::ChannelType(ct)) => {
            format!("c.channel_type = '{ct}'")
        }
        filter_ast::ExprFrame::Literal(ChannelLiteral::ThreadId(_))
        | filter_ast::ExprFrame::Literal(ChannelLiteral::Mention(_))
        | filter_ast::ExprFrame::Literal(ChannelLiteral::Sender(_))
        | filter_ast::ExprFrame::Literal(ChannelLiteral::Importance(true)) => String::new(),
        filter_ast::ExprFrame::Literal(ChannelLiteral::Importance(false)) => "1=0".to_string(),
        filter_ast::ExprFrame::Literal(ChannelLiteral::IsParticipant(is_participant)) => {
            let negation = if is_participant { "" } else { "NOT " };
            format!(
                r#"({negation}EXISTS (
                    SELECT 1
                    FROM comms_channel_participants fcp
                    WHERE fcp.channel_id = c.id
                      AND fcp.user_id = $1
                      AND fcp.left_at IS NULL
                ))"#
            )
        }
        filter_ast::ExprFrame::Literal(ChannelLiteral::NotificationState(state)) => {
            build_channel_notification_state_clause(state)
        }
    });
    if formatting.is_empty() {
        String::new()
    } else {
        format!(" AND {formatting}")
    }
}

/// Whether the filter mentions [`ChannelLiteral::IsParticipant`] anywhere in the AST.
#[cfg(feature = "list")]
fn channel_filter_mentions_participation(expr: &Expr<ChannelLiteral>) -> bool {
    expr.collapse_frames(|frame: filter_ast::ExprFrame<bool, _>| match frame {
        filter_ast::ExprFrame::And(a, b) | filter_ast::ExprFrame::Or(a, b) => a || b,
        filter_ast::ExprFrame::Not(a) => a,
        filter_ast::ExprFrame::Literal(ChannelLiteral::IsParticipant(_)) => true,
        filter_ast::ExprFrame::Literal(_) => false,
    })
}

/// Whether every channel the filter can match is one it names with
/// [`ChannelLiteral::ChannelId`], so the read is bounded by its ids.
#[cfg(feature = "list")]
fn channel_filter_names_channels(expr: &Expr<ChannelLiteral>) -> bool {
    expr.collapse_frames(|frame: filter_ast::ExprFrame<bool, _>| match frame {
        filter_ast::ExprFrame::And(a, b) => a || b,
        filter_ast::ExprFrame::Or(a, b) => a && b,
        filter_ast::ExprFrame::Not(_) => false,
        filter_ast::ExprFrame::Literal(ChannelLiteral::ChannelId(_)) => true,
        filter_ast::ExprFrame::Literal(_) => false,
    })
}

/// Whether every channel the filter can match is one it names with
/// [`ChannelLiteral::ChannelId`] or belongs to a team it names with
/// [`ChannelLiteral::TeamId`], so an index on `comms_channels` can find them.
///
/// Judges the predicate [`build_channel_list_filter`] renders: literals it
/// leaves out (a sender, mention, thread or `importance: true`) drop out of
/// their AND or OR here too, `importance: false` (rendered `1=0`) matches
/// no channel, and a NOT flips which side keys, so `NOT NOT id`,
/// `id OR sender` and `id OR importance: false` still read the one channel.
#[cfg(feature = "list")]
fn channel_filter_keys_channels(expr: &Expr<ChannelLiteral>) -> bool {
    /// Whether the rendered subtree keys channels, and whether its negation
    /// does.
    type Sides = (bool, bool);
    /// `None` when the subtree renders to nothing.
    type Keys = Option<Sides>;
    type Join = fn(Sides, Sides) -> Sides;
    let either = |a: Keys, b: Keys, join: Join| match (a, b) {
        (None, other) | (other, None) => other,
        (Some(a), Some(b)) => Some(join(a, b)),
    };
    expr.collapse_frames(|frame: filter_ast::ExprFrame<Keys, _>| match frame {
        filter_ast::ExprFrame::And(a, b) => either(a, b, |a, b| (a.0 || b.0, a.1 && b.1)),
        filter_ast::ExprFrame::Or(a, b) => either(a, b, |a, b| (a.0 && b.0, a.1 || b.1)),
        filter_ast::ExprFrame::Not(a) => a.map(|(keys, negation_keys)| (negation_keys, keys)),
        filter_ast::ExprFrame::Literal(
            ChannelLiteral::ChannelId(_) | ChannelLiteral::TeamId(_),
        ) => Some((true, false)),
        filter_ast::ExprFrame::Literal(
            ChannelLiteral::ThreadId(_)
            | ChannelLiteral::Mention(_)
            | ChannelLiteral::Sender(_)
            | ChannelLiteral::Importance(true),
        ) => None,
        // Rendered as `1=0`: it matches nothing, so it keys vacuously, and its
        // negation matches everything.
        filter_ast::ExprFrame::Literal(ChannelLiteral::Importance(false)) => Some((true, false)),
        filter_ast::ExprFrame::Literal(_) => Some((false, false)),
    })
    .is_some_and(|(keys, _)| keys)
}

/// Whether the filter mentions [`ChannelLiteral::NotificationState`] anywhere.
#[cfg(feature = "list")]
fn channel_filter_mentions_notification_state(expr: &Expr<ChannelLiteral>) -> bool {
    expr.collapse_frames(|frame: filter_ast::ExprFrame<bool, _>| match frame {
        filter_ast::ExprFrame::And(a, b) | filter_ast::ExprFrame::Or(a, b) => a || b,
        filter_ast::ExprFrame::Not(a) => a,
        filter_ast::ExprFrame::Literal(ChannelLiteral::NotificationState(_)) => true,
        filter_ast::ExprFrame::Literal(_) => false,
    })
}

/// Whether `IsParticipant(true)` is on the top-level AND chain, so only
/// channels the user participates in can match.
#[cfg(feature = "list")]
fn channel_filter_requires_participation(expr: &Expr<ChannelLiteral>) -> bool {
    match expr {
        Expr::And(left, right) => {
            channel_filter_requires_participation(left)
                || channel_filter_requires_participation(right)
        }
        Expr::Literal(ChannelLiteral::IsParticipant(true)) => true,
        _ => false,
    }
}

/// The filter without its top-level `IsParticipant(true)` conjuncts, which
/// joined candidates already satisfy; `None` when nothing else is left.
/// Each conjunct is otherwise one more membership read per candidate.
#[cfg(feature = "list")]
fn drop_required_participation(expr: &Expr<ChannelLiteral>) -> Option<Expr<ChannelLiteral>> {
    let mut conjuncts = Vec::new();
    collect_conjuncts(expr, &mut conjuncts);
    conjuncts
        .into_iter()
        .filter(|conjunct| !matches!(conjunct, Expr::Literal(ChannelLiteral::IsParticipant(true))))
        .cloned()
        .reduce(Expr::and)
}

/// Which channels a channel list reads before its filter applies.
#[cfg(feature = "list")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChannelCandidates {
    /// Channels the user participates in ([`CHANNEL_LIST_PREFIX`]).
    Joined,
    /// Channels the user participates in, for a filter on notification state
    /// ([`CHANNEL_LIST_PREFIX_BY_CHANNEL`]).
    JoinedByChannel,
    /// Channels the user participates in, read from the ids or teams the
    /// filter names ([`CHANNEL_LIST_PREFIX_KEYED`]).
    JoinedKeyed,
    /// Joined channels and their teams' channels
    /// ([`CHANNEL_LIST_PREFIX_WITH_TEAM_CHANNELS`]).
    WithTeamChannels,
    /// Every channel the user can open, bounded by the ids the filter names
    /// ([`CHANNEL_LIST_PREFIX_NAMED_CHANNELS`]).
    Named,
}

#[cfg(feature = "list")]
impl ChannelCandidates {
    /// The candidates for `filter`, and the part of it left to apply to them.
    fn for_filter(filter: Option<Expr<ChannelLiteral>>) -> (Self, Option<Expr<ChannelLiteral>>) {
        let Some(expr) = filter else {
            return (Self::Joined, None);
        };
        if channel_filter_mentions_participation(&expr)
            && !channel_filter_requires_participation(&expr)
        {
            let candidates = if channel_filter_names_channels(&expr) {
                Self::Named
            } else {
                Self::WithTeamChannels
            };
            return (candidates, Some(expr));
        }
        // Notification state comes first: behind the keyed fence the planner
        // can read the viewer's notifications once per candidate channel
        // (team AND NOT done ran past the 15 s timeout on stale statistics).
        match drop_required_participation(&expr) {
            Some(rest) if channel_filter_mentions_notification_state(&rest) => {
                (Self::JoinedByChannel, Some(rest))
            }
            Some(rest) if channel_filter_keys_channels(&rest) => (Self::JoinedKeyed, Some(rest)),
            rest => (Self::Joined, rest),
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::Joined => CHANNEL_LIST_PREFIX,
            Self::JoinedByChannel => CHANNEL_LIST_PREFIX_BY_CHANNEL,
            Self::JoinedKeyed => CHANNEL_LIST_PREFIX_KEYED,
            Self::WithTeamChannels => CHANNEL_LIST_PREFIX_WITH_TEAM_CHANNELS,
            Self::Named => CHANNEL_LIST_PREFIX_NAMED_CHANNELS,
        }
    }

    /// SQL that follows the filter, before [`CHANNEL_LIST_SELECT`].
    fn close(self) -> &'static str {
        match self {
            Self::JoinedKeyed => CHANNEL_LIST_KEYED_CLOSE,
            Self::Joined | Self::JoinedByChannel | Self::WithTeamChannels | Self::Named => "",
        }
    }
}

#[cfg(feature = "list")]
fn build_channel_list_query(
    filter_ast: &LiteralTree<ChannelLiteral>,
) -> QueryBuilder<'static, Postgres> {
    // QueryBuilder is required because the channel filter is an AST with arbitrary
    // AND/OR/NOT shape. Dynamic literals are constrained to parsed domain types.
    let filter = filter_ast
        .as_deref()
        .map(|expr| drop_implied_notification_conjuncts(expr, channel_literal_state));
    let (candidates, filter) = ChannelCandidates::for_filter(filter);
    let mut builder = QueryBuilder::new(candidates.prefix());
    builder.push(build_channel_list_filter(filter.as_ref()));
    builder.push(candidates.close());
    builder.push(CHANNEL_LIST_SELECT);
    builder
}

#[cfg(feature = "list")]
fn push_channel_thread_sort_expr(
    builder: &mut QueryBuilder<'static, Postgres>,
    sort_method_str: String,
) {
    builder.push("(CASE ");
    builder.push_bind(sort_method_str);
    builder.push(
        " WHEN 'created_at' THEN m.created_at ELSE GREATEST(m.updated_at, COALESCE(thread_stats.latest_reply_updated_at, m.updated_at)) END)",
    );
}

#[cfg(feature = "list")]
fn push_channel_thread_filter_expr(
    builder: &mut QueryBuilder<'static, Postgres>,
    expr: &Expr<ChannelThreadLiteral>,
    user_id: &MacroUserIdStr<'_>,
) {
    match expr {
        Expr::And(a, b) => {
            builder.push("(");
            push_channel_thread_filter_expr(builder, a, user_id);
            builder.push(" AND ");
            push_channel_thread_filter_expr(builder, b, user_id);
            builder.push(")");
        }
        Expr::Or(a, b) => {
            builder.push("(");
            push_channel_thread_filter_expr(builder, a, user_id);
            builder.push(" OR ");
            push_channel_thread_filter_expr(builder, b, user_id);
            builder.push(")");
        }
        Expr::Not(a) => {
            builder.push("(NOT ");
            push_channel_thread_filter_expr(builder, a, user_id);
            builder.push(")");
        }
        Expr::Literal(ChannelThreadLiteral::ThreadId(id)) => {
            builder.push("m.id = ");
            builder.push_bind(*id);
        }
        Expr::Literal(ChannelThreadLiteral::ChannelId(channel_id)) => {
            builder.push("c.id = ");
            builder.push_bind(*channel_id);
        }
        Expr::Literal(ChannelThreadLiteral::RootSender(sender)) => {
            builder.push("m.sender_id = ");
            builder.push_bind(sender.as_ref().to_string());
        }
        Expr::Literal(ChannelThreadLiteral::Participant(participant)) => {
            push_channel_thread_participant_filter_expr(builder, participant);
        }
        Expr::Literal(ChannelThreadLiteral::HasReplies(has_replies)) => {
            // Counts replies the same way as `thread_stats` in the rows query.
            builder.push(
                r#"(EXISTS (
                    SELECT 1
                    FROM comms_messages reply
                    WHERE reply.thread_id = m.id
                      AND reply.deleted_at IS NULL
                ) = "#,
            );
            builder.push_bind(*has_replies);
            builder.push(")");
        }
        Expr::Literal(ChannelThreadLiteral::NotificationState(state)) => {
            push_channel_thread_notification_filter_expr(
                builder,
                user_id,
                notification_state_predicate(*state),
            );
        }
    }
}

#[cfg(feature = "list")]
fn notification_state_predicate(state: item_filters::NotificationState) -> &'static str {
    match state {
        item_filters::NotificationState::Unseen => "un.state = 'unseen'",
        item_filters::NotificationState::Seen => "un.state = 'seen'",
        item_filters::NotificationState::Done => "un.state = 'done'",
    }
}

/// A user is a participant of a thread when they are still an active member of the
/// channel AND they sent the root message or any reply, or were @-mentioned anywhere
/// in the thread.
///
/// Group mentions (e.g. @here) are covered indirectly: the client expands them into
/// per-user mention rows for every channel member at send time, so they match the
/// mention arm below. That expansion is a send-time snapshot made by a single
/// producer (the web client) — members who join the channel later, and messages from
/// producers that don't expand (bots, webhooks), are missed. TODO: persist group
/// mentions as `entity_type = 'group'` rows in `comms_entity_mentions` (parsed
/// server-side from the `<m-group-mention>` content tag, see `mention_utils`) and
/// add an arm here treating every active channel member as a participant of threads
/// containing one.
#[cfg(feature = "list")]
fn push_channel_thread_participant_filter_expr(
    builder: &mut QueryBuilder<'static, Postgres>,
    participant: &MacroUserIdStr<'_>,
) {
    let participant = participant.as_ref().to_string();
    builder.push(
        r#"(EXISTS (
            SELECT 1
            FROM comms_channel_participants pcp
            WHERE pcp.channel_id = m.channel_message_parent_id
              AND pcp.channel_id::text = m.parent_entity_id
              AND pcp.user_id = "#,
    );
    builder.push_bind(participant.clone());
    // The root and its replies are checked apart: one `tm.id = m.id OR
    // tm.thread_id = m.id` scan cannot use either index on its own.
    builder.push(
        r#"
              AND pcp.left_at IS NULL
        ) AND ((m.deleted_at IS NULL AND "#,
    );
    push_channel_message_participation_expr(builder, "m", &participant);
    builder.push(
        r#") OR EXISTS (
            SELECT 1
            FROM comms_messages tm
            WHERE tm.thread_id = m.id
              AND tm.deleted_at IS NULL
              AND "#,
    );
    push_channel_message_participation_expr(builder, "tm", &participant);
    builder.push(")))");
}

/// Whether `participant` sent or is @-mentioned in the message aliased `message`.
/// Starting a call doesn't count as sending: a call's root stands for the call.
#[cfg(feature = "list")]
fn push_channel_message_participation_expr(
    builder: &mut QueryBuilder<'static, Postgres>,
    message: &'static str,
    participant: &str,
) {
    builder.push(format!(
        "(({message}.kind = 'message' AND {message}.sender_id = "
    ));
    builder.push_bind(participant.to_owned());
    builder.push(format!(
        r#")
            OR EXISTS (
                SELECT 1
                FROM comms_entity_mentions em
                WHERE em.source_entity_type = 'message'
                  AND em.source_entity_id = {message}.id::text
                  AND em.entity_type = 'user'
                  AND em.entity_id = "#
    ));
    builder.push_bind(participant.to_owned());
    builder.push("))");
}

#[cfg(feature = "list")]
fn push_channel_thread_notification_filter_expr(
    builder: &mut QueryBuilder<'static, Postgres>,
    user_id: &MacroUserIdStr<'_>,
    predicate_sql: &str,
) {
    builder.push(
        r#"EXISTS (
            SELECT 1
            FROM notification n
            JOIN user_notification un ON un.notification_id = n.id
            WHERE un.user_id = "#,
    );
    builder.push_bind(user_id.as_ref().to_string());
    builder.push(
        r#"
              AND un.deleted_at IS NULL
              AND n.event_item_type = 'channel'
              AND n.event_item_id = c.id::text
              AND n.secondary_event_item_type = 'channel_message'
              AND n.secondary_event_item_id = m.id::text
              AND "#,
    );
    builder.push(predicate_sql);
    builder.push(")");
}

#[cfg(feature = "list")]
const UUID_TEXT_PATTERN: &str = r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$";

/// Positive notification states, plus predicates that were ANDed onto them.
///
/// `Unsafe` is a NOT, or an OR that mixes a notification with anything else.
/// Those trees are not "the user's notified roots" and stay on the channel scan.
#[cfg(feature = "list")]
#[derive(Debug)]
enum ThreadNotifPlan<'a> {
    Absent,
    Ready {
        ids_sql: String,
        residuals: Vec<&'a Expr<ChannelThreadLiteral>>,
    },
    Unsafe,
}

#[cfg(feature = "list")]
fn channel_thread_expr_mentions_notification(expr: &Expr<ChannelThreadLiteral>) -> bool {
    match expr {
        Expr::Literal(ChannelThreadLiteral::NotificationState(_)) => true,
        Expr::Literal(_) => false,
        Expr::Not(inner) => channel_thread_expr_mentions_notification(inner),
        Expr::And(left, right) | Expr::Or(left, right) => {
            channel_thread_expr_mentions_notification(left)
                || channel_thread_expr_mentions_notification(right)
        }
    }
}

/// Root ids of channel-message notifications in `state_predicate`.
///
/// `$1` is the requesting user, the first bind `build_channel_thread_notification_query`
/// pushes. Message sends never carry a thread and are most of a user's channel
/// notifications, so skipping them by the copied event type lets
/// `idx_user_notification_channel_threads` return only rows that can name a
/// root before any `notification` lookup.
/// Each arm fences the user's rows and the notification lookup with
/// `OFFSET 0`. Without the inner fence Postgres hashes every `channel_message`
/// notification in the table when that type's statistics are too low. AND is
/// `INTERSECT` because two states can be witnessed by different notification
/// rows. OR is `UNION`.
#[cfg(feature = "list")]
fn channel_message_notification_ids_sql(state_predicate: &str) -> String {
    format!(
        r#"SELECT DISTINCT n.secondary_event_item_id::uuid AS root_id,
                  n.event_item_id AS channel_id
           FROM (
               SELECT un.notification_id
               FROM user_notification un
               WHERE un.user_id = $1
                 AND un.deleted_at IS NULL
                 AND un.event_item_type = 'channel'
                 AND un.notification_event_type <> 'channel_message_send'
                 AND {state_predicate}
               OFFSET 0
           ) un
           JOIN LATERAL (
               SELECT n.secondary_event_item_id, n.event_item_id
               FROM notification n
               WHERE n.id = un.notification_id
                 AND n.event_item_type = 'channel'
                 AND n.secondary_event_item_type = 'channel_message'
                 AND n.secondary_event_item_id ~ '{UUID_TEXT_PATTERN}'
               OFFSET 0
           ) n ON TRUE"#
    )
}

#[cfg(feature = "list")]
fn classify_channel_thread_notification(expr: &Expr<ChannelThreadLiteral>) -> ThreadNotifPlan<'_> {
    match expr {
        Expr::Literal(ChannelThreadLiteral::NotificationState(state)) => ThreadNotifPlan::Ready {
            ids_sql: channel_message_notification_ids_sql(notification_state_predicate(*state)),
            residuals: Vec::new(),
        },
        Expr::Literal(_) => ThreadNotifPlan::Absent,
        Expr::Not(inner) => {
            if channel_thread_expr_mentions_notification(inner) {
                ThreadNotifPlan::Unsafe
            } else {
                ThreadNotifPlan::Absent
            }
        }
        Expr::Or(left, right) => {
            match (
                classify_channel_thread_notification(left),
                classify_channel_thread_notification(right),
            ) {
                (
                    ThreadNotifPlan::Ready {
                        ids_sql: left_ids,
                        residuals: left_residuals,
                    },
                    ThreadNotifPlan::Ready {
                        ids_sql: right_ids,
                        residuals: right_residuals,
                    },
                ) if left_residuals.is_empty() && right_residuals.is_empty() => {
                    ThreadNotifPlan::Ready {
                        ids_sql: format!("({left_ids}) UNION ({right_ids})"),
                        residuals: Vec::new(),
                    }
                }
                (ThreadNotifPlan::Absent, ThreadNotifPlan::Absent) => ThreadNotifPlan::Absent,
                _ => ThreadNotifPlan::Unsafe,
            }
        }
        Expr::And(left, right) => {
            match (
                classify_channel_thread_notification(left),
                classify_channel_thread_notification(right),
            ) {
                (ThreadNotifPlan::Unsafe, _) | (_, ThreadNotifPlan::Unsafe) => {
                    ThreadNotifPlan::Unsafe
                }
                (ThreadNotifPlan::Absent, ThreadNotifPlan::Absent) => ThreadNotifPlan::Absent,
                (
                    ThreadNotifPlan::Ready {
                        ids_sql,
                        mut residuals,
                    },
                    ThreadNotifPlan::Absent,
                ) => {
                    residuals.push(right);
                    ThreadNotifPlan::Ready { ids_sql, residuals }
                }
                (
                    ThreadNotifPlan::Absent,
                    ThreadNotifPlan::Ready {
                        ids_sql,
                        mut residuals,
                    },
                ) => {
                    residuals.push(left);
                    ThreadNotifPlan::Ready { ids_sql, residuals }
                }
                (
                    ThreadNotifPlan::Ready {
                        ids_sql: left_ids,
                        mut residuals,
                    },
                    ThreadNotifPlan::Ready {
                        ids_sql: right_ids,
                        residuals: right_residuals,
                    },
                ) => {
                    residuals.extend(right_residuals);
                    ThreadNotifPlan::Ready {
                        ids_sql: format!("({left_ids}) INTERSECT ({right_ids})"),
                        residuals,
                    }
                }
            }
        }
    }
}

#[cfg(feature = "list")]
fn push_channel_thread_keyset(
    builder: &mut QueryBuilder<'static, Postgres>,
    sort_method_str: String,
    cursor_timestamp: Option<DateTime<Utc>>,
    cursor_id_str: Option<String>,
    query_limit: Option<i64>,
) {
    builder.push(" AND (");
    builder.push_bind(cursor_timestamp);
    builder.push("::timestamptz IS NULL OR (");
    push_channel_thread_sort_expr(builder, sort_method_str.clone());
    builder.push(", m.id::text) < (");
    builder.push_bind(cursor_timestamp);
    builder.push(", ");
    builder.push_bind(cursor_id_str);
    builder.push(")) ORDER BY ");
    push_channel_thread_sort_expr(builder, sort_method_str);
    builder.push(" DESC, m.id::text DESC LIMIT ");
    builder.push_bind(query_limit);
}

/// Threads the user was notified about, then the same activity sort as the scan.
/// Active channel membership is always applied: a notification does not keep a
/// thread in a channel the user has left.
#[cfg(feature = "list")]
fn build_channel_thread_notification_query(
    params: &GetThreadReplyRowsParams,
    ids_sql: String,
    residuals: &[&Expr<ChannelThreadLiteral>],
    sort_method_str: String,
    query_limit: Option<i64>,
    cursor_timestamp: Option<DateTime<Utc>>,
    cursor_id_str: Option<String>,
) -> QueryBuilder<'static, Postgres> {
    let mut builder = QueryBuilder::new(format!(
        r#"
        WITH notified AS MATERIALIZED (
            {ids_sql}
        )
        SELECT
            m.id AS id,
            m.parent_entity_id::uuid AS channel_id,
            m.sender_id AS sender_id,
            m.triggered_by_user_id AS triggered_by_user_id,
            m.content AS content,
            m.detected_language AS detected_language,
            m.created_at AS created_at,
            m.updated_at AS updated_at,
            m.edited_at::timestamptz AS edited_at,
            m.deleted_at::timestamptz AS deleted_at
        FROM comms_messages m
        JOIN notified
          ON notified.root_id = m.id
         AND notified.channel_id = m.parent_entity_id
        -- The generated uuid parent reaches the channel and participant keys;
        -- the text comparisons keep the exact matching of the stored ids.
        JOIN comms_channels c
          ON c.id = m.channel_message_parent_id
         AND c.id::text = m.parent_entity_id
        LEFT JOIN LATERAL (
            SELECT MAX(reply.updated_at) AS latest_reply_updated_at
            FROM comms_messages reply
            WHERE reply.thread_id = m.id
              AND reply.deleted_at IS NULL
        ) thread_stats ON TRUE
        WHERE m.thread_id IS NULL
          AND m.deleted_at IS NULL
          AND m.parent_entity_type = 'channel'
          AND EXISTS (
              SELECT 1
              FROM comms_channel_participants cp
              WHERE cp.channel_id = m.channel_message_parent_id
                AND cp.channel_id::text = m.parent_entity_id
                AND cp.user_id = "#
    ));
    // First bind. The `$1` literals inside `ids_sql` are this same user.
    builder.push_bind(params.user().as_ref().to_string());
    builder.push(
        r#"
                AND cp.left_at IS NULL
          )
        "#,
    );
    for residual in residuals {
        builder.push(" AND ");
        push_channel_thread_filter_expr(&mut builder, residual, params.user());
    }
    push_channel_thread_keyset(
        &mut builder,
        sort_method_str,
        cursor_timestamp,
        cursor_id_str,
        query_limit,
    );
    builder
}

#[cfg(feature = "list")]
fn build_channel_thread_rows_query(
    params: &GetThreadReplyRowsParams,
) -> QueryBuilder<'static, Postgres> {
    // Dynamic QueryBuilder is required because the channel-thread filter is an AST with
    // arbitrary AND/OR/NOT shape. All runtime values are still passed as bind parameters.
    let cursor = params.query();
    let sort_method_str = cursor.sort_method().to_string();
    let query_limit = params.limit().map(i64::from);
    let (cursor_id, cursor_timestamp) = cursor.vals();
    let cursor_id_str = cursor_id.map(|id| id.to_string());
    let cursor_timestamp = cursor_timestamp.cloned();

    let filter = cursor
        .filter()
        .as_deref()
        .map(|expr| drop_implied_notification_conjuncts(expr, channel_thread_literal_state));
    if let Some(expr) = filter.as_ref()
        && let ThreadNotifPlan::Ready { ids_sql, residuals } =
            classify_channel_thread_notification(expr)
    {
        return build_channel_thread_notification_query(
            params,
            ids_sql,
            &residuals,
            sort_method_str,
            query_limit,
            cursor_timestamp,
            cursor_id_str,
        );
    }

    let mut builder = QueryBuilder::new(
        r#"
        WITH user_channels AS (
            SELECT DISTINCT c.*
            FROM comms_channels c
            INNER JOIN comms_channel_participants cp ON cp.channel_id = c.id
            WHERE cp.user_id = "#,
    );
    builder.push_bind(params.user().as_ref().to_string());
    builder.push(
        r#" AND cp.left_at IS NULL
        )
        SELECT
            m.id AS id,
            m.parent_entity_id::uuid AS channel_id,
            m.sender_id AS sender_id,
            m.triggered_by_user_id AS triggered_by_user_id,
            m.content AS content,
            m.detected_language AS detected_language,
            m.created_at AS created_at,
            m.updated_at AS updated_at,
            m.edited_at::timestamptz AS edited_at,
            m.deleted_at::timestamptz AS deleted_at
        FROM comms_messages m
        INNER JOIN user_channels c ON m.parent_entity_type = 'channel' AND m.parent_entity_id = c.id::text
        LEFT JOIN LATERAL (
            SELECT MAX(reply.updated_at) AS latest_reply_updated_at
            FROM comms_messages reply
            WHERE reply.thread_id = m.id
              AND reply.deleted_at IS NULL
        ) thread_stats ON TRUE
        WHERE m.thread_id IS NULL
          AND m.deleted_at IS NULL
        "#,
    );

    if let Some(expr) = filter.as_ref() {
        builder.push(" AND ");
        push_channel_thread_filter_expr(&mut builder, expr, params.user());
    }

    push_channel_thread_keyset(
        &mut builder,
        sort_method_str,
        cursor_timestamp,
        cursor_id_str,
        query_limit,
    );

    builder
}

#[cfg(feature = "list")]
struct ChannelListRow {
    id: Uuid,
    name: Option<String>,
    channel_type: ChannelType,
    org_id: Option<i64>,
    team_id: Option<Uuid>,
    auto_join_team: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    owner_id: String,
    participants_json: Option<Vec<serde_json::Value>>,
    is_participant: bool,
}

#[cfg(feature = "list")]
impl ChannelListRow {
    fn into_channel_with_participants(self) -> Result<ChannelWithParticipants, sqlx::Error> {
        let channel = ChannelListItem {
            id: self.id,
            name: self.name,
            channel_type: self.channel_type,
            org_id: self.org_id,
            team_id: self.team_id,
            auto_join_team: self.auto_join_team,
            created_at: self.created_at,
            updated_at: self.updated_at,
            owner_id: MacroUserIdStr::parse_from_str(&self.owner_id)
                .map_err(|e| sqlx::Error::Decode(Box::new(e)))?
                .into_owned(),
        };

        let participants = self
            .participants_json
            .map(|json_array| {
                json_array
                    .iter()
                    .filter_map(|json_value| {
                        serde_json::from_value::<ChannelParticipant>(json_value.clone()).ok()
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        Ok(ChannelWithParticipants {
            channel,
            participants,
            is_participant: self.is_participant,
        })
    }
}

#[cfg(feature = "list")]
/// Intermediate row for the merged thread data query (stats + preview replies).
#[derive(Debug, sqlx::FromRow)]
struct ThreadDataRow {
    id: Uuid,
    thread_id: Uuid,
    sender_id: String,
    triggered_by_user_id: Option<String>,
    content: String,
    detected_language: Option<String>,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
    edited_at: Option<chrono::DateTime<chrono::Utc>>,
    reply_count: i64,
    latest_reply_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[cfg(feature = "list")]
/// Intermediate row for grouped reactions.
#[derive(Debug, sqlx::FromRow)]
struct ReactionRow {
    message_id: Uuid,
    emoji: String,
    user_id: String,
}

#[cfg(feature = "list")]
/// Intermediate row for attachments.
#[derive(Debug, sqlx::FromRow)]
struct AttachmentRow {
    id: Uuid,
    message_id: Uuid,
    entity_type: String,
    entity_id: String,
    width: Option<i32>,
    height: Option<i32>,
    created_at: chrono::DateTime<chrono::Utc>,
}

#[cfg(feature = "list")]
impl PgChannelsRepo {
    #[tracing::instrument(err, skip(self))]
    async fn get_thread_data(
        &self,
        parent_ids: &[Uuid],
        preview_count: u16,
    ) -> anyhow::Result<HashMap<Uuid, ThreadData>> {
        if parent_ids.is_empty() {
            return Ok(HashMap::new());
        }

        let rows = sqlx::query_as!(
            ThreadDataRow,
            r#"
            SELECT
                id AS "id!", thread_id AS "thread_id!", sender_id AS "sender_id!",
                triggered_by_user_id,
                content AS "content!", detected_language, created_at AS "created_at!", updated_at AS "updated_at!",
                edited_at::timestamptz AS "edited_at?",
                reply_count AS "reply_count!", latest_reply_at AS "latest_reply_at?"
            FROM (
                SELECT
                    r.id,
                    r.thread_id,
                    r.sender_id,
                    r.triggered_by_user_id,
                    r.content,
                    r.detected_language,
                    r.created_at,
                    r.updated_at,
                    r.edited_at,
                    COUNT(*) OVER (PARTITION BY r.thread_id) AS reply_count,
                    MAX(r.created_at) OVER (PARTITION BY r.thread_id)::timestamptz AS latest_reply_at,
                    ROW_NUMBER() OVER (
                        PARTITION BY r.thread_id
                        ORDER BY r.created_at ASC, r.id ASC
                    ) AS rn
                FROM comms_messages r
                WHERE r.thread_id = ANY($1) AND r.deleted_at IS NULL
            ) sub
            WHERE rn <= $2
            ORDER BY thread_id, created_at ASC, id ASC
            "#,
            parent_ids,
            i64::from(preview_count) as i64,
        )
        .fetch_all(&self.pool)
        .await?;

        let mut map: HashMap<Uuid, ThreadData> = HashMap::new();
        for r in rows {
            let entry = map.entry(r.thread_id).or_insert_with(|| ThreadData {
                reply_count: r.reply_count,
                latest_reply_at: r.latest_reply_at,
                preview_replies: Vec::new(),
            });
            entry.preview_replies.push(ThreadReplyRow {
                id: r.id,
                thread_id: r.thread_id,
                sender_id: r.sender_id,
                triggered_by: r.triggered_by_user_id,
                content: r.content,
                detected_language: r.detected_language,
                created_at: r.created_at,
                updated_at: r.updated_at,
                edited_at: r.edited_at,
            });
        }

        Ok(map)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_reactions_batch(
        &self,
        message_ids: &[Uuid],
    ) -> anyhow::Result<HashMap<Uuid, Vec<CountedReaction>>> {
        if message_ids.is_empty() {
            return Ok(HashMap::new());
        }

        let rows = sqlx::query_as!(
            ReactionRow,
            r#"
            SELECT message_id, emoji, user_id
            FROM comms_reactions
            WHERE message_id = ANY($1)
            ORDER BY created_at ASC
            "#,
            message_ids,
        )
        .fetch_all(&self.pool)
        .await?;

        // Group by message_id, then fold by emoji within each message. Rows arrive
        // ordered by created_at ASC, so an IndexMap preserves first-reacted order per
        // emoji instead of the random order a HashMap would iterate in.
        let mut map: HashMap<Uuid, IndexMap<String, Vec<String>>> = HashMap::new();
        for r in rows {
            map.entry(r.message_id)
                .or_default()
                .entry(r.emoji)
                .or_default()
                .push(r.user_id);
        }

        Ok(map
            .into_iter()
            .map(|(msg_id, emoji_map)| {
                let reactions = emoji_map
                    .into_iter()
                    .map(|(emoji, users)| CountedReaction { emoji, users })
                    .collect();
                (msg_id, reactions)
            })
            .collect())
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_attachments_batch(
        &self,
        message_ids: &[Uuid],
    ) -> anyhow::Result<HashMap<Uuid, Vec<MessageAttachment>>> {
        if message_ids.is_empty() {
            return Ok(HashMap::new());
        }

        let rows = sqlx::query_as!(
            AttachmentRow,
            r#"
            SELECT id, message_id, entity_type, entity_id,
                   width AS "width?", height AS "height?", created_at
            FROM comms_attachments
            WHERE message_id = ANY($1)
            ORDER BY created_at ASC
            "#,
            message_ids,
        )
        .fetch_all(&self.pool)
        .await?;

        let mut map: HashMap<Uuid, Vec<MessageAttachment>> = HashMap::new();
        for r in rows {
            map.entry(r.message_id)
                .or_default()
                .push(MessageAttachment {
                    id: r.id,
                    entity_type: r.entity_type,
                    entity_id: r.entity_id,
                    width: r.width,
                    height: r.height,
                    created_at: r.created_at,
                });
        }

        Ok(map)
    }

    async fn get_bot_profiles(
        &self,
        bot_ids: &[BotId],
    ) -> anyhow::Result<HashMap<BotId, BotSenderProfile>> {
        if bot_ids.is_empty() {
            return Ok(HashMap::new());
        }

        // First-party bots have no row; their profiles come from the registry.
        let mut profiles: HashMap<BotId, BotSenderProfile> = bot_ids
            .iter()
            .filter_map(|id| {
                bot_id::system_bot(*id).map(|bot| {
                    (
                        *id,
                        BotSenderProfile {
                            name: bot.name.to_owned(),
                            avatar_url: None,
                        },
                    )
                })
            })
            .collect();
        let ids: Vec<Uuid> = bot_ids
            .iter()
            .filter(|id| !bot_id::is_system_bot(**id))
            .map(|id| id.as_uuid())
            .collect();
        if ids.is_empty() {
            return Ok(profiles);
        }
        // Soft-deleted bots are included on purpose so historical messages
        // keep their sender identity.
        let rows = sqlx::query!(
            r#"
            SELECT id, name, avatar_url
            FROM bots
            WHERE id = ANY($1)
            "#,
            &ids,
        )
        .fetch_all(&self.pool)
        .await
        .context("unable to fetch bot profiles")?;

        profiles.extend(rows.into_iter().map(|row| {
            (
                BotId::new_from_uuid(row.id),
                BotSenderProfile {
                    name: row.name,
                    avatar_url: row.avatar_url,
                },
            )
        }));
        Ok(profiles)
    }
}

#[cfg(feature = "list")]
impl ChannelListRepo for PgChannelsRepo {
    async fn get_reference_sources(
        &self,
        targets: &[crate::domain::models::ReferenceTarget],
    ) -> Result<Vec<crate::domain::models::ReferenceSource>, rootcause::Report> {
        self.query_reference_sources(targets).await
    }

    async fn get_user_channels_with_participants(
        &self,
        params: GetChannelsParams,
    ) -> Result<Vec<ChannelWithParticipants>, rootcause::Report> {
        let user_id = params.user();
        let query_limit = params.limit().map(i64::from);
        let cursor = params.query();
        let sort_method_str = cursor.sort_method().to_string();
        let (cursor_id, cursor_timestamp) = cursor.vals();
        let cursor_id_str = cursor_id.as_ref().map(|u| u.to_string());

        let mut builder = build_channel_list_query(cursor.filter());
        let query = builder
            .build()
            .bind(user_id.as_ref())
            .bind(sort_method_str)
            .bind(query_limit)
            .bind(cursor_timestamp)
            .bind(cursor_id_str)
            // Unnamed statement: a generic plan cannot see how many notifications
            // the user has and nested-loops a large backlog row by row, several
            // times slower than the hash join a custom plan picks.
            .persistent(false)
            .try_map(|row: PgRow| {
                ChannelListRow {
                    id: row.try_get("id")?,
                    name: row.try_get("name")?,
                    channel_type: row.try_get("channel_type")?,
                    org_id: row.try_get("org_id")?,
                    team_id: row.try_get("team_id")?,
                    auto_join_team: row.try_get("auto_join_team")?,
                    created_at: row.try_get("created_at")?,
                    updated_at: row.try_get("updated_at")?,
                    owner_id: row.try_get("owner_id")?,
                    participants_json: row.try_get("participants_json")?,
                    is_participant: row.try_get("is_participant")?,
                }
                .into_channel_with_participants()
            });
        // Every shape's cost follows the viewer's data: a joined page sorts
        // their memberships, and a by-id read reaches channels they never
        // joined. The pool sets no timeout, so bound each a little above
        // Soup's 12 s client timeout, or a page the client gave up on keeps
        // running while its retry starts another.
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await?;
        let channels = query.fetch_all(&mut *tx).await?;
        tx.commit().await?;
        Ok(channels)
    }

    async fn get_latest_channel_messages_batch(
        &self,
        channel_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, LatestMessage>, rootcause::Report> {
        if channel_ids.is_empty() {
            return Ok(HashMap::new());
        }

        let rows = sqlx::query!(
            r#"
        WITH input_ids AS (
            SELECT UNNEST($1::uuid[]) AS channel_id
        )
        SELECT
            i.channel_id                                          AS "channel_id!",
            l.message_id                                           AS "l_message_id?: uuid::Uuid",
            l.thread_id                                            AS "l_thread_id?: uuid::Uuid",
            l.sender_id                                            AS "l_sender_id?: String",
            l.content                                              AS "l_content?: String",
            l.detected_language                                    AS "l_detected_language?: String",
            l.created_at                                           AS "l_created_at?: chrono::DateTime<chrono::Utc>",
            l.updated_at                                           AS "l_updated_at?: chrono::DateTime<chrono::Utc>",
            l.deleted_at                                           AS "l_deleted_at?: chrono::DateTime<chrono::Utc>",
            l.mentions                                             AS "l_mentions?: Vec<String>",
            n.message_id                                           AS "n_message_id?: uuid::Uuid",
            n.thread_id                                            AS "n_thread_id?: uuid::Uuid",
            n.sender_id                                            AS "n_sender_id?: String",
            n.content                                              AS "n_content?: String",
            n.detected_language                                    AS "n_detected_language?: String",
            n.created_at                                           AS "n_created_at?: chrono::DateTime<chrono::Utc>",
            n.updated_at                                           AS "n_updated_at?: chrono::DateTime<chrono::Utc>",
            n.deleted_at                                           AS "n_deleted_at?: chrono::DateTime<chrono::Utc>",
            n.mentions                                             AS "n_mentions?: Vec<String>"
        FROM input_ids i
        LEFT JOIN LATERAL (
            SELECT
                m.id AS message_id,
                m.thread_id,
                m.sender_id,
                m.content,
                m.detected_language,
                m.created_at,
                m.updated_at,
                m.deleted_at::timestamptz AS deleted_at,
                COALESCE(
                    ARRAY(
                        SELECT entity_type || ':' || entity_id
                        FROM comms_entity_mentions em
                        WHERE em.source_entity_type = 'message'
                          AND em.source_entity_id = m.id::text
                    ),
                    '{}'::text[]
                ) AS mentions
            FROM comms_messages m
            WHERE m.parent_entity_type = 'channel' AND m.parent_entity_id = i.channel_id::text
              AND m.deleted_at IS NULL
            ORDER BY m.created_at DESC
            LIMIT 1
        ) l ON TRUE
        LEFT JOIN LATERAL (
            SELECT
                m.id AS message_id,
                m.thread_id,
                m.sender_id,
                m.content,
                m.detected_language,
                m.created_at,
                m.updated_at,
                m.deleted_at::timestamptz AS deleted_at,
                COALESCE(
                    ARRAY(
                        SELECT entity_type || ':' || entity_id
                        FROM comms_entity_mentions em
                        WHERE em.source_entity_type = 'message'
                          AND em.source_entity_id = m.id::text
                    ),
                    '{}'::text[]
                ) AS mentions
            FROM comms_messages m
            WHERE m.parent_entity_type = 'channel' AND m.parent_entity_id = i.channel_id::text
              AND m.deleted_at IS NULL
              AND m.thread_id IS NULL
            ORDER BY m.created_at DESC
            LIMIT 1
        ) n ON TRUE
        "#,
            channel_ids
        )
        .fetch_all(&self.pool)
        .await?;

        let build_message = |message_id: Option<Uuid>,
                             thread_id: Option<Uuid>,
                             sender_id: Option<String>,
                             content: Option<String>,
                             detected_language: Option<String>,
                             created_at: Option<DateTime<Utc>>,
                             updated_at: Option<DateTime<Utc>>,
                             deleted_at: Option<DateTime<Utc>>,
                             mentions: Option<Vec<String>>| {
            match (message_id, sender_id, content, created_at, updated_at) {
                (
                    Some(message_id),
                    Some(sender_id),
                    Some(content),
                    Some(created_at),
                    Some(updated_at),
                ) => Some(RecentChannelMessage {
                    message_id,
                    thread_id,
                    sender_id,
                    content,
                    detected_language,
                    created_at,
                    updated_at,
                    deleted_at,
                    mentions: mentions.unwrap_or_default(),
                }),
                (None, _, _, _, _) => None,
                _ => {
                    tracing::warn!("incomplete latest message row; skipping");
                    None
                }
            }
        };

        Ok(rows
            .into_iter()
            .map(|row| {
                (
                    row.channel_id,
                    LatestMessage {
                        latest_message: build_message(
                            row.l_message_id,
                            row.l_thread_id,
                            row.l_sender_id,
                            row.l_content,
                            row.l_detected_language,
                            row.l_created_at,
                            row.l_updated_at,
                            row.l_deleted_at,
                            row.l_mentions,
                        ),
                        latest_non_thread_message: build_message(
                            row.n_message_id,
                            row.n_thread_id,
                            row.n_sender_id,
                            row.n_content,
                            row.n_detected_language,
                            row.n_created_at,
                            row.n_updated_at,
                            row.n_deleted_at,
                            row.n_mentions,
                        ),
                    },
                )
            })
            .collect())
    }

    async fn get_channel_list_activities(
        &self,
        user_id: MacroUserIdStr<'_>,
    ) -> Result<Vec<Activity>, rootcause::Report> {
        Ok(sqlx::query!(
            r#"
        SELECT
            a.id as "id!: Uuid",
            a.user_id as "user_id!: String",
            a.channel_id as "channel_id!: Uuid",
            a.viewed_at as "viewed_at?: DateTime<Utc>",
            a.interacted_at as "interacted_at?: DateTime<Utc>",
            a.created_at as "created_at!: DateTime<Utc>",
            a.updated_at as "updated_at!: DateTime<Utc>"
        FROM comms_activity a
        WHERE a.user_id = $1
        ORDER BY
            GREATEST(
                COALESCE(a.viewed_at, '1970-01-01'::timestamp),
                COALESCE(a.interacted_at, '1970-01-01'::timestamp)
            ) DESC,
            a.created_at DESC
        LIMIT 100
        "#,
            user_id.as_ref()
        )
        .map(|row| Activity {
            id: row.id,
            user_id: row.user_id,
            channel_id: row.channel_id,
            created_at: row.created_at,
            updated_at: row.updated_at,
            viewed_at: row.viewed_at,
            interacted_at: row.interacted_at,
        })
        .fetch_all(&self.pool)
        .await?)
    }

    async fn get_channel_activities(
        &self,
        user_id: MacroUserIdStr<'_>,
        channels: &[Uuid],
    ) -> Result<Vec<Activity>, rootcause::Report> {
        // One `(user_id, channel_id)` probe per listed channel. A plain
        // `channel_id = ANY($2)` beside `user_id = $1` gets a generic plan
        // that reads every activity row the user has and tests each against
        // the whole array (120 ms at 4,000 ids for a user in 15,000
        // channels); the fenced lateral keeps it to the ids passed in.
        Ok(sqlx::query!(
            r#"
        SELECT
            a.id as "id!: Uuid",
            a.user_id as "user_id!: String",
            a.channel_id as "channel_id!: Uuid",
            a.viewed_at as "viewed_at?: DateTime<Utc>",
            a.interacted_at as "interacted_at?: DateTime<Utc>",
            a.created_at as "created_at!: DateTime<Utc>",
            a.updated_at as "updated_at!: DateTime<Utc>"
        FROM unnest($2::uuid[]) AS listed(channel_id)
        CROSS JOIN LATERAL (
            SELECT
                a.id, a.user_id, a.channel_id, a.viewed_at, a.interacted_at,
                a.created_at, a.updated_at
            FROM comms_activity a
            WHERE a.user_id = $1
              AND a.channel_id = listed.channel_id
            OFFSET 0
        ) a
        "#,
            user_id.as_ref(),
            channels,
        )
        .map(|row| Activity {
            id: row.id,
            user_id: row.user_id,
            channel_id: row.channel_id,
            created_at: row.created_at,
            updated_at: row.updated_at,
            viewed_at: row.viewed_at,
            interacted_at: row.interacted_at,
        })
        .fetch_all(&self.pool)
        .await?)
    }

    async fn get_thread_messages(
        &self,
        params: GetThreadReplyRowsParams,
    ) -> Result<Vec<ChannelMessage>, rootcause::Report> {
        use bot_id::BotIdStr;

        let parents: Vec<TopLevelMessageRow> = build_channel_thread_rows_query(&params)
            .build()
            .try_map(|row: PgRow| {
                Ok(TopLevelMessageRow {
                    id: row.try_get("id")?,
                    channel_id: row.try_get("channel_id")?,
                    sender_id: row.try_get("sender_id")?,
                    triggered_by: row.try_get::<Option<String>, _>("triggered_by_user_id")?,
                    content: row.try_get("content")?,
                    detected_language: row.try_get("detected_language")?,
                    created_at: row.try_get("created_at")?,
                    updated_at: row.try_get("updated_at")?,
                    edited_at: row.try_get("edited_at")?,
                    deleted_at: row.try_get("deleted_at")?,
                })
            })
            .fetch_all(&self.pool)
            .await?;

        let parent_ids: Vec<Uuid> = parents.iter().map(|parent| parent.id).collect();
        if parent_ids.is_empty() {
            return Ok(Vec::new());
        }

        let thread_data = self
            .get_thread_data(&parent_ids, 3)
            .await
            .map_err(|error| rootcause::report!(error))?;

        let mut all_ids = parent_ids.clone();
        let mut sender_ids: Vec<&str> = parents
            .iter()
            .map(|parent| parent.sender_id.as_str())
            .collect();
        for data in thread_data.values() {
            for reply in &data.preview_replies {
                all_ids.push(reply.id);
                sender_ids.push(reply.sender_id.as_str());
            }
        }

        let bot_ids: Vec<BotId> = sender_ids
            .into_iter()
            .filter_map(|sender_id| BotIdStr::parse_from_str(sender_id).ok())
            .map(|x| x.bot_id())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();

        let (reactions, attachments, bot_profiles) = tokio::join!(
            self.get_reactions_batch(&all_ids),
            self.get_attachments_batch(&all_ids),
            self.get_bot_profiles(&bot_ids),
        );

        let reactions = reactions.map_err(|error| rootcause::report!(error))?;
        let attachments = attachments.map_err(|error| rootcause::report!(error))?;
        let bot_profiles = bot_profiles.map_err(|error| rootcause::report!(error))?;

        Ok(parents
            .into_iter()
            .map(|parent| {
                let data = thread_data.get(&parent.id);
                let preview = data
                    .map(|data| {
                        data.preview_replies
                            .iter()
                            .map(|reply| ThreadReply {
                                id: reply.id,
                                sender_id: reply.sender_id.clone(),
                                triggered_by: reply.triggered_by.clone(),
                                bot_profile: bot_profile_for_sender(
                                    &bot_profiles,
                                    &reply.sender_id,
                                ),
                                content: reply.content.clone(),
                                detected_language: reply.detected_language.clone(),
                                created_at: reply.created_at,
                                updated_at: reply.updated_at,
                                edited_at: reply.edited_at,
                                reactions: reactions.get(&reply.id).cloned().unwrap_or_default(),
                                attachments: attachments
                                    .get(&reply.id)
                                    .cloned()
                                    .unwrap_or_default(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();

                ChannelMessage {
                    id: parent.id,
                    channel_id: parent.channel_id,
                    sender_id: parent.sender_id.clone(),
                    triggered_by: parent.triggered_by.clone(),
                    bot_profile: bot_profile_for_sender(&bot_profiles, &parent.sender_id),
                    content: parent.content,
                    detected_language: parent.detected_language,
                    created_at: parent.created_at,
                    updated_at: parent.updated_at,
                    edited_at: parent.edited_at,
                    deleted_at: parent.deleted_at,
                    thread: ThreadInfo {
                        reply_count: data.map_or(0, |data| data.reply_count),
                        latest_reply_at: data.and_then(|data| data.latest_reply_at),
                        preview,
                    },
                    reactions: reactions.get(&parent.id).cloned().unwrap_or_default(),
                    attachments: attachments.get(&parent.id).cloned().unwrap_or_default(),
                }
            })
            .collect())
    }
}

#[cfg(feature = "list")]
impl ChannelListUserRepo for PgChannelsRepo {
    async fn get_names_for_ids(
        &self,
        ids: HashSet<MacroUserIdStr<'_>>,
    ) -> Result<Vec<UserName>, rootcause::Report> {
        let ids = ids.into_iter().map(|s| s.to_string()).collect::<Vec<_>>();
        Ok(sqlx::query!(
            r#"
        SELECT
            u.id as user_profile_id,
            mui.first_name,
            mui.last_name
        FROM macro_user_info mui
        JOIN "User" u ON mui.macro_user_id = u.macro_user_id
        WHERE u.id = ANY($1)
        "#,
            &ids
        )
        .try_map(|row| {
            Ok(UserName {
                id: MacroUserIdStr::parse_from_str(&row.user_profile_id)
                    .map_err(|e| sqlx::Error::Decode(Box::new(e)))?
                    .into_owned(),
                first_name: row.first_name,
                last_name: row.last_name,
            })
        })
        .fetch_all(&self.pool)
        .await?)
    }
}

#[cfg(feature = "attachment")]
impl ChannelAttachmentRepo for PgChannelsRepo {
    type Err = anyhow::Error;

    #[tracing::instrument(skip(self), err)]
    async fn get_channel_name_for_attachment(
        &self,
        channel_id: Uuid,
    ) -> Result<Option<String>, Self::Err> {
        sqlx::query_scalar!("SELECT name FROM comms_channels WHERE id = $1", channel_id)
            .fetch_optional(&self.pool)
            .await
            .map(|row| row.flatten())
            .map_err(Into::into)
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_recent_messages_for_attachment(
        &self,
        channel_id: Uuid,
        limit: u32,
    ) -> Result<Vec<RecentChannelMessage>, Self::Err> {
        Ok(sqlx::query!(
            r#"
        SELECT
            m.id AS "message_id!",
            m.thread_id,
            m.sender_id AS "sender_id!",
            m.content AS "content!",
            m.detected_language,
            m.created_at AS "created_at!",
            m.updated_at AS "updated_at!",
            m.deleted_at::timestamptz AS "deleted_at?",
            COALESCE(
                ARRAY(
                    SELECT entity_type || ':' || entity_id
                    FROM comms_entity_mentions em
                    WHERE em.source_entity_type = 'message'
                      AND em.source_entity_id = m.id::text
                ),
                '{}'::text[]
            ) AS "mentions!"
        FROM comms_messages m
        WHERE m.parent_entity_type = 'channel' AND m.parent_entity_id = $1::uuid::text
          AND m.deleted_at IS NULL
        ORDER BY m.created_at DESC
        LIMIT $2
        "#,
            channel_id,
            i64::from(limit)
        )
        .map(|row| RecentChannelMessage {
            message_id: row.message_id,
            thread_id: row.thread_id,
            sender_id: row.sender_id,
            content: row.content,
            detected_language: row.detected_language,
            created_at: row.created_at,
            updated_at: row.updated_at,
            deleted_at: row.deleted_at,
            mentions: row.mentions,
        })
        .fetch_all(&self.pool)
        .await?)
    }
}

impl ChannelRepo for PgChannelsRepo {
    async fn set_channel_picture(
        &self,
        channel_id: Uuid,
        picture_id: Option<Uuid>,
    ) -> Result<bool, Self::Err> {
        let result = sqlx::query!(
            "UPDATE comms_channels SET profile_picture_id = $2, updated_at = NOW() WHERE id = $1 AND profile_picture_id IS DISTINCT FROM $2",
            channel_id,
            picture_id,
        )
        .execute(&self.pool)
        .await
        .context("unable to update channel picture")?;
        Ok(result.rows_affected() > 0)
    }

    type Err = anyhow::Error;

    #[tracing::instrument(err, skip(self))]
    async fn get_channel_attachments(
        &self,
        channel_id: Uuid,
        query: &Query<Uuid, CreatedAt, ()>,
        limit: u16,
        attachment_type: Option<ChannelAttachmentType>,
    ) -> Result<Vec<ChannelAttachment>, Self::Err> {
        let (cursor_created_at, cursor_id) = match query.vals() {
            (Some(id), Some(val)) => (Some(*val), Some(*id)),
            _ => (None, None),
        };

        let is_static_filter = attachment_type.map(|t| t == ChannelAttachmentType::Static);

        let rows = sqlx::query_as!(
            ChannelAttachmentRow,
            r#"
            SELECT a.id, m.parent_entity_id::uuid AS "channel_id!", a.message_id, m.sender_id,
                a.entity_type, a.entity_id,
                a.width AS "width?", a.height AS "height?", a.created_at
            FROM comms_attachments a
            JOIN comms_messages m ON m.id = a.message_id
            WHERE m.parent_entity_type = 'channel' AND m.parent_entity_id = $1::uuid::text
              AND m.deleted_at IS NULL
              AND ($2::timestamptz IS NULL OR (a.created_at, a.id) < ($2, $3))
              AND ($5::bool IS NULL
                   OR ($5 = true AND a.entity_type LIKE 'static/%')
                   OR ($5 = false AND a.entity_type NOT LIKE 'static/%'))
            ORDER BY a.created_at DESC, a.id DESC
            LIMIT $4
            "#,
            channel_id,
            cursor_created_at,
            cursor_id,
            i64::from(limit) as i64,
            is_static_filter,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| ChannelAttachment {
                id: r.id,
                channel_id: r.channel_id,
                message_id: r.message_id,
                sender_id: r.sender_id,
                entity_type: r.entity_type,
                entity_id: r.entity_id,
                width: r.width,
                height: r.height,
                created_at: r.created_at,
            })
            .collect())
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_channel_participants(
        &self,
        channel_id: Uuid,
    ) -> Result<Vec<ChannelParticipant>, Self::Err> {
        let rows = sqlx::query_as!(
            ParticipantRow,
            r#"
            SELECT
                channel_id,
                user_id,
                role AS "role: ParticipantRole",
                joined_at,
                left_at::timestamptz AS "left_at?"
            FROM comms_channel_participants
            WHERE channel_id = $1 AND left_at IS NULL
            ORDER BY joined_at ASC
            "#,
            channel_id,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let user_id = MacroUserIdStr::try_from(row.user_id).ok()?;
                Some(ChannelParticipant {
                    channel_id: row.channel_id,
                    user_id: user_id.as_ref().to_string(),
                    role: row.role,
                    joined_at: row.joined_at,
                    left_at: row.left_at,
                })
            })
            .collect())
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn get_attachment_references(
        &self,
        entity_type: &str,
        entity_id: &str,
        user_id: &str,
    ) -> Result<Vec<AttachmentEntityReference>, Self::Err> {
        let entity_types = ReferencedShareItemType::reference_lookup_types(entity_type);
        let attachment_references_fut = async {
            sqlx::query_as!(
                AttachmentChannelReference,
                r#"
                SELECT
                    m.parent_entity_id::uuid         AS "channel_id!: uuid::Uuid",
                    c.name                           AS "channel_name?",            -- Option<String>
                    a.message_id                     AS "message_id: uuid::Uuid",
                    m.thread_id                      AS "thread_id?: uuid::Uuid",
                    m.sender_id                      AS "sender_id!",               -- String
                    m.content                        AS "message_content!",         -- String
                    m.created_at                     AS "message_created_at!: chrono::DateTime<chrono::Utc>",
                    a.created_at                     AS "attachment_created_at!: chrono::DateTime<chrono::Utc>"
                FROM comms_attachments a
                JOIN comms_messages m ON a.message_id = m.id
                JOIN comms_channels c ON m.parent_entity_type = 'channel' AND m.parent_entity_id = c.id::text
                JOIN comms_channel_participants cp ON cp.channel_id = c.id
                WHERE a.entity_type = ANY($1)
                  AND a.entity_id  = $2
                  AND cp.user_id   = $3
                  AND cp.left_at  IS NULL
                  AND m.deleted_at IS NULL
                ORDER BY a.created_at DESC
                "#,
                &entity_types,
                entity_id,
                user_id,
            )
            .fetch_all(&self.pool)
            .await
            .context("failed to get attachment references")
        };

        let mention_references_fut = async {
            sqlx::query_as!(
                AttachmentChannelReference,
                r#"
                SELECT
                    m.parent_entity_id::uuid         AS "channel_id!: uuid::Uuid",
                    c.name                           AS "channel_name?",            -- Option<String>
                    m.id                             AS "message_id: uuid::Uuid",
                    m.thread_id                      AS "thread_id?: uuid::Uuid",
                    m.sender_id                      AS "sender_id!",               -- String
                    m.content                        AS "message_content!",         -- String
                    m.created_at                     AS "message_created_at!: chrono::DateTime<chrono::Utc>",
                    em.created_at                    AS "attachment_created_at!: chrono::DateTime<chrono::Utc>"
                FROM comms_entity_mentions em
                JOIN comms_messages m ON (em.source_entity_id = m.id::text AND em.source_entity_type = 'message')
                JOIN comms_channels c ON m.parent_entity_type = 'channel' AND m.parent_entity_id = c.id::text
                JOIN comms_channel_participants cp ON cp.channel_id = c.id
                WHERE em.entity_type = ANY($1)
                  AND em.entity_id  = $2
                  AND cp.user_id   = $3
                  AND cp.left_at  IS NULL
                  AND m.deleted_at IS NULL
                ORDER BY em.created_at DESC
                "#,
                &entity_types,
                entity_id,
                user_id,
            )
            .fetch_all(&self.pool)
            .await
            .context("failed to get mention references")
        };

        let generic_references_fut = async {
            sqlx::query!(
                r#"
                SELECT DISTINCT ON (em.source_entity_type, em.source_entity_id)
                    em.source_entity_type,
                    em.source_entity_id,
                    em.entity_type,
                    em.entity_id,
                    em.user_id,
                    em.created_at
                FROM comms_entity_mentions em
                WHERE em.entity_type = ANY($1)
                  AND em.entity_id  = $2
                  AND em.source_entity_type != 'message'
                ORDER BY em.source_entity_type, em.source_entity_id, em.created_at DESC
                "#,
                &entity_types,
                entity_id,
            )
            .fetch_all(&self.pool)
            .await
            .context("failed to get generic entity references")
        };

        // Comments on documents, initiatives, CRM records, and calls: every
        // parent is returned and the domain service authorizes it, since a
        // comment's visibility follows its parent rather than channel membership.
        let comment_references_fut = async {
            sqlx::query_as!(
                AttachmentCommentReference,
                r#"
                SELECT
                    m.parent_entity_type             AS "parent_entity_type!",
                    m.parent_entity_id               AS "parent_entity_id!",
                    m.id                             AS "message_id!: uuid::Uuid",
                    m.thread_id                      AS "thread_id?: uuid::Uuid",
                    m.sender_id                      AS "sender_id!",
                    m.content                        AS "message_content!",
                    m.created_at                     AS "message_created_at!: chrono::DateTime<chrono::Utc>",
                    r.created_at                     AS "attachment_created_at!: chrono::DateTime<chrono::Utc>"
                FROM (
                    -- The CASE keeps non-message source ids out of the uuid cast.
                    SELECT CASE WHEN em.source_entity_type = 'message' THEN em.source_entity_id::uuid END AS message_id,
                           em.created_at
                    FROM comms_entity_mentions em
                    WHERE em.source_entity_type = 'message'
                      AND em.entity_type = ANY($1)
                      AND em.entity_id  = $2
                    UNION ALL
                    SELECT a.message_id, a.created_at
                    FROM comms_attachments a
                    WHERE a.entity_type = ANY($1)
                      AND a.entity_id  = $2
                ) r
                JOIN comms_messages m ON m.id = r.message_id
                WHERE m.parent_entity_type <> 'channel'
                  AND m.deleted_at IS NULL
                ORDER BY r.created_at DESC
                "#,
                &entity_types,
                entity_id,
            )
            .fetch_all(&self.pool)
            .await
            .context("failed to get comment references")
        };

        let (attachment_references, mention_references, comment_references, generic_rows) = tokio::try_join!(
            attachment_references_fut,
            mention_references_fut,
            comment_references_fut,
            generic_references_fut,
        )?;

        let generic_references = generic_rows
            .into_iter()
            .map(|row| AttachmentGenericReference {
                source_entity_type: row.source_entity_type,
                source_entity_id: row.source_entity_id,
                entity_type: row.entity_type,
                entity_id: row.entity_id,
                user_id: row.user_id,
                created_at: row.created_at,
            })
            .collect::<Vec<_>>();

        let mut references: Vec<AttachmentEntityReference> = attachment_references
            .into_iter()
            .map(AttachmentEntityReference::Channel)
            .collect();
        references.extend(
            mention_references
                .into_iter()
                .map(AttachmentEntityReference::Channel),
        );
        references.extend(
            comment_references
                .into_iter()
                .map(AttachmentEntityReference::Comment),
        );
        references.extend(
            generic_references
                .into_iter()
                .map(AttachmentEntityReference::Generic),
        );

        let created_at = |reference: &AttachmentEntityReference| match reference {
            AttachmentEntityReference::Channel(c) => c.attachment_created_at,
            AttachmentEntityReference::Comment(c) => c.attachment_created_at,
            AttachmentEntityReference::Generic(g) => g.created_at,
        };
        references.sort_by_key(|reference| std::cmp::Reverse(created_at(reference)));

        Ok(references)
    }

    async fn get_channel_info(&self, channel_id: Uuid) -> Result<ChannelInfo, Self::Err> {
        let row = sqlx::query_as!(
            ChannelInfoRow,
            r#"
            SELECT id, name, channel_type AS "channel_type: ChannelType", org_id, team_id
            FROM comms_channels
            WHERE id = $1
            "#,
            channel_id,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(ChannelInfo {
            id: row.id,
            name: row.name,
            channel_type: row.channel_type,
            org_id: row.org_id,
            team_id: row.team_id,
        })
    }

    async fn is_direct_agent_conversation(&self, channel_id: Uuid) -> Result<bool, Self::Err> {
        let direct = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM comms_channel_agents
                WHERE channel_id = $1
                  AND kind = 'direct'
            ) AS "direct!"
            "#,
            channel_id,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(direct)
    }

    async fn get_or_create_channel_join_code(&self, channel_id: Uuid) -> Result<Uuid, Self::Err> {
        let candidate_join_code = macro_uuid::generate_uuid_v7();
        let join_code = sqlx::query_scalar!(
            r#"
            UPDATE comms_channels
            SET join_code = COALESCE(join_code, $2)
            WHERE id = $1
            RETURNING join_code AS "join_code!"
            "#,
            channel_id,
            candidate_join_code,
        )
        .fetch_one(&self.pool)
        .await
        .context("failed to get or create channel join code")?;
        Ok(join_code)
    }

    async fn get_channel_info_by_join_code(
        &self,
        join_code: Uuid,
    ) -> Result<Option<ChannelInfo>, Self::Err> {
        let row = sqlx::query_as!(
            ChannelInfoRow,
            r#"
            SELECT id, name, channel_type AS "channel_type: ChannelType", org_id, team_id
            FROM comms_channels
            WHERE join_code = $1
            "#,
            join_code,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| ChannelInfo {
            id: row.id,
            name: row.name,
            channel_type: row.channel_type,
            org_id: row.org_id,
            team_id: row.team_id,
        }))
    }

    async fn get_channel_metadata(
        &self,
        channel_id: Uuid,
        viewer_user_id: MacroUserIdStr<'static>,
    ) -> Result<ChannelMetadata, Self::Err> {
        let info = self.get_channel_info(channel_id).await?;
        let channel_name = resolve_channel_display_name(&self.pool, &info, viewer_user_id).await?;
        Ok(ChannelMetadata {
            channel_type: info.channel_type,
            channel_name,
            named: info.named(),
        })
    }

    async fn batch_get_channel_previews(
        &self,
        channel_ids: &[String],
        viewer_user_id: &str,
        _org_id: Option<i64>,
    ) -> Result<Vec<ChannelPreviewRow>, Self::Err> {
        // Preserve text-lookup semantics: malformed and noncanonical IDs are absent.
        let mut channel_ids: Vec<Uuid> = channel_ids
            .iter()
            .filter_map(|id| {
                Uuid::parse_str(id)
                    .ok()
                    .filter(|parsed| parsed.to_string() == *id)
            })
            .collect();
        channel_ids.sort_unstable();
        channel_ids.dedup();
        let mut rows = Vec::new();
        // Bound each lookup while retaining complete results for larger callers.
        // The EXISTS fence keeps generic plans from hashing all viewer memberships.
        for ids in channel_ids.chunks(500) {
            let mut tx = self.pool.begin().await?;
            sqlx::query!("SET LOCAL statement_timeout = '15s'")
                .execute(&mut *tx)
                .await?;
            let batch = sqlx::query_as!(
                ChannelPreviewQueryRow,
                r#"
            SELECT
                c.id,
                c.name,
                c.profile_picture_id,
                c.channel_type AS "channel_type: ChannelType",
                c.org_id,
                c.team_id,
                CASE WHEN (
                    c.channel_type = 'public'
                    OR
                    (c.channel_type IN ('private', 'direct_message', 'team') AND EXISTS (
                        SELECT 1 FROM comms_channel_participants cp
                        WHERE cp.channel_id = c.id
                        AND cp.user_id = $2
                        AND cp.left_at IS NULL
                        OFFSET 0
                    ))
                ) THEN true ELSE false END AS "has_access!: bool"
            FROM comms_channels c
            WHERE c.id = ANY($1)
            "#,
                ids,
                viewer_user_id,
            )
            .fetch_all(&mut *tx)
            .await
            .context("unable to batch get channel previews")?;
            tx.commit().await?;
            rows.extend(batch);
        }

        Ok(rows
            .into_iter()
            .map(|row| ChannelPreviewRow {
                profile_picture_id: row.profile_picture_id,
                info: ChannelInfo {
                    id: row.id,
                    name: row.name,
                    channel_type: row.channel_type,
                    org_id: row.org_id,
                    team_id: row.team_id,
                },
                has_access: row.has_access,
            })
            .collect())
    }

    async fn resolve_channel_name(
        &self,
        info: &ChannelInfo,
        viewer_user_id: MacroUserIdStr<'static>,
    ) -> Result<String, Self::Err> {
        resolve_channel_display_name(&self.pool, info, viewer_user_id).await
    }

    async fn get_user_display_names(
        &self,
        user_ids: &[MacroUserIdStr<'static>],
    ) -> Result<NameLookup, Self::Err> {
        Ok(load_user_display_names(&self.pool, user_ids).await?)
    }

    async fn user_has_team(&self, user_id: String, team_id: Uuid) -> Result<bool, Self::Err> {
        let has_team = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM team_user
                WHERE user_id = $1 AND team_id = $2
            ) AS "has_team!"
            "#,
            user_id,
            team_id,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(has_team)
    }

    async fn get_user_team_id(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<Uuid>, Self::Err> {
        sqlx::query_scalar!(
            r#"
            SELECT team_id
            FROM team_user
            WHERE user_id = $1
            "#,
            user_id.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await
        .context("unable to get user's team")
    }

    async fn create_channel(
        &self,
        owner_id: MacroUserIdStr<'_>,
        _org_id: Option<i64>,
        req: CreateChannelRequest,
    ) -> Result<CreatedChannel, Self::Err> {
        let CreateChannelRequest {
            name,
            channel_type,
            team_id,
            auto_join_team,
            participants,
        } = req;
        let channel_type = ChannelType::from(channel_type);
        let channel_id = macro_uuid::generate_uuid_v7();
        let mut transaction = self.pool.begin().await?;
        sqlx::query!(
            r#"
            INSERT INTO comms_channels (
                id, name, owner_id, org_id, team_id, channel_type, auto_join_team
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#,
            channel_id,
            name.as_deref(),
            owner_id.as_ref(),
            None::<i64>,
            team_id,
            channel_type as ChannelType,
            auto_join_team,
        )
        .execute(&mut *transaction)
        .await
        .context("unable to create channel")?;

        sqlx::query!(
            r#"
            INSERT INTO comms_channel_participants (channel_id, role, user_id)
            VALUES ($1, $2, $3)
            "#,
            channel_id,
            ParticipantRole::Owner as ParticipantRole,
            owner_id.as_ref(),
        )
        .execute(&mut *transaction)
        .await
        .context("unable to create channel participant for owner")?;

        for participant in participants
            .into_iter()
            .filter(|participant| participant.as_ref() != owner_id.as_ref())
        {
            sqlx::query!(
                r#"
                INSERT INTO comms_channel_participants (channel_id, role, user_id)
                VALUES ($1, $2, $3)
                "#,
                channel_id,
                ParticipantRole::Member as ParticipantRole,
                participant.as_ref(),
            )
            .execute(&mut *transaction)
            .await
            .context("unable to create channel participant")?;
        }

        if auto_join_team {
            sqlx::query!(
                r#"
                INSERT INTO comms_channel_participants (channel_id, role, user_id)
                SELECT $1, 'member'::comms_participant_role, user_id
                FROM team_user
                WHERE team_id = $2
                ON CONFLICT (channel_id, user_id) DO NOTHING
                "#,
                channel_id,
                team_id,
            )
            .execute(&mut *transaction)
            .await
            .context("unable to add current team members to channel")?;
        }

        create_activity(&mut *transaction, channel_id, owner_id.as_ref())
            .await
            .context("unable to create activity for channel")?;

        let participant_user_ids = sqlx::query_scalar!(
            r#"
            SELECT user_id
            FROM comms_channel_participants
            WHERE channel_id = $1 AND left_at IS NULL
            ORDER BY user_id
            "#,
            channel_id,
        )
        .fetch_all(&mut *transaction)
        .await
        .context("unable to fetch created channel participants")?
        .into_iter()
        .map(MacroUserIdStr::try_from)
        .collect::<Result<Vec<_>, _>>()
        .context("created channel contains an invalid user id")?;

        transaction
            .commit()
            .await
            .context("unable to commit transaction")?;
        Ok(CreatedChannel {
            id: channel_id,
            participant_user_ids,
        })
    }

    async fn auto_join_by_team_id(
        &self,
        team_id: &Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Uuid>, Self::Err> {
        sqlx::query_scalar!(
            r#"
            INSERT INTO comms_channel_participants (channel_id, user_id, role)
            SELECT id, $2, 'member'::comms_participant_role
            FROM comms_channels
            WHERE team_id = $1 AND auto_join_team = TRUE
            ON CONFLICT (channel_id, user_id) DO UPDATE
            SET role = EXCLUDED.role,
                joined_at = NOW(),
                left_at = NULL
            WHERE comms_channel_participants.left_at IS NOT NULL
            RETURNING channel_id
            "#,
            team_id,
            user_id.as_ref(),
        )
        .fetch_all(&self.pool)
        .await
        .context("unable to auto-join team channels")
    }

    async fn leave_by_team_id(
        &self,
        team_id: &Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Uuid>, Self::Err> {
        sqlx::query_scalar!(
            r#"
            UPDATE comms_channel_participants AS cp
            SET left_at = NOW()
            FROM comms_channels AS cc
            WHERE cp.channel_id = cc.id
              AND cc.team_id = $1
              AND cp.user_id = $2
              AND cp.left_at IS NULL
            RETURNING cp.channel_id
            "#,
            team_id,
            user_id.as_ref(),
        )
        .fetch_all(&self.pool)
        .await
        .context("unable to leave team channels")
    }

    async fn restore_by_channel_ids(
        &self,
        user_id: &MacroUserIdStr<'_>,
        channel_ids: &[Uuid],
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE comms_channel_participants
            SET left_at = NULL
            WHERE user_id = $1
              AND channel_id = ANY($2)
              AND left_at IS NOT NULL
            "#,
            user_id.as_ref(),
            channel_ids,
        )
        .execute(&self.pool)
        .await
        .context("unable to restore channel memberships")?;
        Ok(())
    }

    async fn ensure_dm(
        &self,
        pair: crate::domain::dm::DmPair,
        creation: crate::domain::historical::DmCreation,
    ) -> Result<crate::domain::historical::EnsuredChannel, Self::Err> {
        historical::ensure_dm(self, pair, creation).await
    }

    async fn maybe_get_dm(
        &self,
        user_id: MacroUserIdStr<'_>,
        recipient_id: MacroUserIdStr<'_>,
    ) -> Result<Option<Uuid>, Self::Err> {
        let viewer = user_id.clone();
        let pair = crate::domain::dm::DmPair::new(user_id, recipient_id)?;
        // The read follows both people's memberships; bound it a little above
        // the 12 s timeout of the GraphQL clients that ask.
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await?;
        let channel_id =
            historical::find_dm(&mut tx, &pair, historical::DmRoster::Joined(&viewer)).await?;
        tx.commit().await?;
        Ok(channel_id)
    }

    async fn maybe_get_private_channel(
        &self,
        participants: HashSet<MacroUserIdStr<'_>>,
    ) -> Result<Option<Uuid>, Self::Err> {
        let participants: Vec<String> = participants
            .iter()
            .map(|participant| participant.as_ref().to_string())
            .collect();
        let row = sqlx::query_as!(
            ChannelIdRow,
            r#"
            SELECT id
            FROM comms_channels
            WHERE channel_type = 'private'::comms_channel_type
              AND (
                  (
                      SELECT COUNT(*)
                      FROM comms_channel_participants cp
                      WHERE cp.channel_id = comms_channels.id
                        AND cp.user_id = ANY($1)
                  ) = CARDINALITY($1)
                  AND (
                      SELECT COUNT(*)
                      FROM comms_channel_participants
                      WHERE channel_id = comms_channels.id
                  ) = CARDINALITY($1)
              )
            "#,
            &participants,
        )
        .fetch_optional(&self.pool)
        .await
        .context("unable to get private channel")?;
        Ok(row.map(|row| row.id))
    }

    async fn patch_channel(
        &self,
        channel_id: Uuid,
        user_id: String,
        team_id: Option<Uuid>,
        req: PatchChannelRequest,
    ) -> Result<Vec<String>, Self::Err> {
        let PatchChannelRequest {
            channel_name,
            convert_to_team_channel,
            auto_join_team,
        } = req;
        let enables_auto_join =
            auto_join_team == Some(true) && convert_to_team_channel != Some(false);
        if (convert_to_team_channel == Some(true) || enables_auto_join) && team_id.is_none() {
            anyhow::bail!("team id is required to patch team channel settings");
        }

        let requires_admin = convert_to_team_channel.is_some() || auto_join_team.is_some();

        let mut transaction = self.pool.begin().await?;
        let row = sqlx::query_as!(
            ExistsRow,
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM comms_channel_participants
                WHERE channel_id = $1
                  AND user_id = $2
                  AND left_at IS NULL
                  AND (
                      role IN (
                          'admin'::comms_participant_role,
                          'owner'::comms_participant_role
                      )
                      OR (
                          NOT $3
                          AND role = 'member'::comms_participant_role
                      )
                  )
            ) AS "exists!"
            "#,
            channel_id,
            user_id,
            requires_admin,
        )
        .fetch_one(&mut *transaction)
        .await
        .context("failed to check user authorization")?;

        if !row.exists {
            if requires_admin {
                anyhow::bail!(
                    "User is not authorized to perform this action, to patch channel settings you must be an admin or owner"
                );
            }
            anyhow::bail!(
                "User is not authorized to perform this action, to rename a channel you must be a member"
            );
        }

        sqlx::query!(
            r#"
            UPDATE comms_channels
            SET name = COALESCE($2, name),
                channel_type = CASE
                    WHEN $3 IS TRUE THEN 'team'::comms_channel_type
                    WHEN $3 IS FALSE AND channel_type = 'team'::comms_channel_type
                        THEN 'private'::comms_channel_type
                    ELSE channel_type
                END,
                team_id = CASE
                    WHEN $3 IS TRUE THEN $4
                    WHEN $3 IS FALSE AND channel_type = 'team'::comms_channel_type THEN NULL
                    ELSE team_id
                END,
                auto_join_team = CASE
                    WHEN $3 IS FALSE AND channel_type = 'team'::comms_channel_type THEN FALSE
                    ELSE COALESCE($5, auto_join_team)
                END,
                updated_at = NOW()
            WHERE id = $1
            "#,
            channel_id,
            channel_name,
            convert_to_team_channel,
            team_id,
            auto_join_team,
        )
        .execute(&mut *transaction)
        .await
        .context("unable to patch channel")?;

        let added_user_ids = if enables_auto_join {
            sqlx::query_scalar!(
                r#"
                INSERT INTO comms_channel_participants (channel_id, role, user_id)
                SELECT $1, 'member'::comms_participant_role, user_id
                FROM team_user
                WHERE team_id = $2
                ON CONFLICT (channel_id, user_id) DO UPDATE
                SET role = EXCLUDED.role,
                    joined_at = NOW(),
                    left_at = NULL
                WHERE comms_channel_participants.left_at IS NOT NULL
                RETURNING user_id
                "#,
                channel_id,
                team_id,
            )
            .fetch_all(&mut *transaction)
            .await
            .context("unable to add current team members to channel")?
        } else {
            Vec::new()
        };

        transaction
            .commit()
            .await
            .context("unable to commit channel patch")?;
        Ok(added_user_ids)
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn user_is_team_admin(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
    ) -> Result<bool, Self::Err> {
        sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM team_user
                WHERE user_id = $1 AND team_id = $2
                  AND team_role IN ('admin'::team_role, 'owner'::team_role)
            ) AS "is_admin!"
            "#,
            user_id.as_ref(),
            team_id,
        )
        .fetch_one(&self.pool)
        .await
        .context("failed to check team administration")
    }

    #[tracing::instrument(err, skip(self))]
    async fn delete_channel(&self, channel_id: Uuid) -> Result<(), Self::Err> {
        let result = sqlx::query!(
            r#"
            DELETE FROM comms_channels
            WHERE id = $1
            "#,
            channel_id,
        )
        .execute(&self.pool)
        .await
        .context("failed to delete channel")?;

        if result.rows_affected() == 0 {
            anyhow::bail!("channel not deleted because it does not exist");
        }
        Ok(())
    }

    async fn add_participant(
        &self,
        channel_id: Uuid,
        user_id: MacroUserIdStr<'_>,
        role: ParticipantRole,
    ) -> Result<bool, Self::Err> {
        add_participant(&self.pool, channel_id, user_id.as_ref(), role).await
    }

    async fn remove_participant(&self, channel_id: Uuid, user_id: String) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            DELETE FROM comms_channel_participants
            WHERE channel_id = $1 AND user_id = $2
            "#,
            channel_id,
            user_id,
        )
        .execute(&self.pool)
        .await
        .context("unable to remove participant from channel")?;
        Ok(())
    }

    async fn touch_channel_updated_at(&self, channel_id: Uuid) -> Result<(), Self::Err> {
        touch_channel_updated_at(&self.pool, channel_id).await
    }

    async fn is_agent_account(&self, user: MacroUserIdStr<'static>) -> Result<bool, Self::Err> {
        let is_agent = sqlx::query_scalar!(
            r#"SELECT "isAgent" FROM "User" WHERE id = $1"#,
            user.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await
        .context("failed to read whether a user is an agent account")?;
        Ok(is_agent.unwrap_or(false))
    }

    async fn create_entity_mention(
        &self,
        options: CreateEntityMentionOptions,
    ) -> Result<EntityMention, Self::Err> {
        let id = macro_uuid::generate_uuid_v7();
        let mention = sqlx::query_as!(
            EntityMention,
            r#"
            INSERT INTO comms_entity_mentions (id, source_entity_type, source_entity_id, entity_type, entity_id, user_id)
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING id, source_entity_type, source_entity_id, entity_type, entity_id, user_id, created_at
            "#,
            id,
            options.source_entity_type,
            options.source_entity_id,
            options.entity_type,
            options.entity_id,
            options.user_id,
        )
        .fetch_one(&self.pool)
        .await
        .context("failed to create entity mention")?;
        Ok(mention)
    }

    async fn get_entity_mention_by_id(&self, id: Uuid) -> Result<Option<EntityMention>, Self::Err> {
        let mention = sqlx::query_as!(
            EntityMention,
            r#"
            SELECT id, source_entity_type, source_entity_id, entity_type, entity_id, user_id, created_at
            FROM comms_entity_mentions
            WHERE id = $1
            "#,
            id,
        )
        .fetch_optional(&self.pool)
        .await
        .context("failed to fetch entity mention")?;
        Ok(mention)
    }

    async fn delete_entity_mention_by_id(
        &self,
        id: Uuid,
    ) -> Result<Option<EntityMention>, Self::Err> {
        let mention = sqlx::query_as!(
            EntityMention,
            r#"
            DELETE FROM comms_entity_mentions
            WHERE id = $1
            RETURNING id, source_entity_type, source_entity_id, entity_type, entity_id, user_id, created_at
            "#,
            id,
        )
        .fetch_optional(&self.pool)
        .await
        .context("failed to delete entity mention")?;
        Ok(mention)
    }

    async fn get_participants(
        &self,
        channel_id: Uuid,
    ) -> Result<Vec<ChannelParticipant>, Self::Err> {
        let rows = sqlx::query_as!(
            ParticipantRow,
            r#"
            SELECT
                user_id,
                channel_id,
                joined_at,
                left_at::timestamptz AS "left_at?",
                role AS "role: ParticipantRole"
            FROM comms_channel_participants
            WHERE channel_id = $1 AND left_at IS NULL
            ORDER BY joined_at DESC
            "#,
            channel_id,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|row| ChannelParticipant {
                channel_id: row.channel_id,
                user_id: row.user_id,
                role: row.role,
                joined_at: row.joined_at,
                left_at: row.left_at,
            })
            .collect())
    }

    async fn get_thread_participants(
        &self,
        thread_id: Uuid,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        get_channel_participants_for_thread_id(&self.pool, thread_id).await
    }

    async fn upsert_activity(
        &self,
        user_id: ChannelSender<'_>,
        channel_id: Uuid,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            INSERT INTO comms_activity (id, user_id, channel_id, interacted_at)
            VALUES ($1, $2, $3, NOW())
            ON CONFLICT (user_id, channel_id) DO UPDATE
            SET interacted_at = NOW(), updated_at = NOW()
            "#,
            macro_uuid::generate_uuid_v7(),
            user_id.as_ref(),
            channel_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn get_viewed_at(
        &self,
        user_id: MacroUserIdStr<'_>,
        channel_id: Uuid,
    ) -> Result<Option<DateTime<Utc>>, Self::Err> {
        // One row of the (user_id, channel_id) unique index. The column is a
        // timestamp without zone, read as UTC as `get_activities` reads it:
        // `query!` decodes an overridden column without the zone check.
        let row = sqlx::query!(
            r#"
        SELECT a.viewed_at as "viewed_at?: DateTime<Utc>"
        FROM comms_activity a
        WHERE a.user_id = $1 AND a.channel_id = $2
        "#,
            user_id.as_ref(),
            channel_id
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.and_then(|row| row.viewed_at))
    }

    async fn get_activities(&self, user_id: String) -> Result<Vec<Activity>, Self::Err> {
        let activities = sqlx::query!(
            r#"
        SELECT
            a.id as "id!: Uuid",
            a.user_id as "user_id!: String",
            a.channel_id as "channel_id!: Uuid",
            a.viewed_at as "viewed_at?: DateTime<Utc>",
            a.interacted_at as "interacted_at?: DateTime<Utc>",
            a.created_at as "created_at!: DateTime<Utc>",
            a.updated_at as "updated_at!: DateTime<Utc>"
        FROM comms_activity a
        WHERE a.user_id = $1
        ORDER BY
            GREATEST(
                COALESCE(a.viewed_at, '1970-01-01'::timestamp),
                COALESCE(a.interacted_at, '1970-01-01'::timestamp)
            ) DESC,
            a.created_at DESC
        LIMIT 100
        "#,
            user_id
        )
        .map(|row| Activity {
            id: row.id,
            user_id: row.user_id,
            channel_id: row.channel_id,
            created_at: row.created_at,
            updated_at: row.updated_at,
            viewed_at: row.viewed_at,
            interacted_at: row.interacted_at,
        })
        .fetch_all(&self.pool)
        .await?;
        Ok(activities)
    }

    async fn set_activity(
        &self,
        user_id: String,
        channel_id: Uuid,
        activity_type: ActivityType,
    ) -> Result<Activity, Self::Err> {
        let activity = match activity_type {
            ActivityType::View => {
                sqlx::query_as!(
                    Activity,
                    r#"
                INSERT INTO comms_activity (
                    id,
                    user_id,
                    channel_id,
                    viewed_at
                )
                VALUES (
                    $1, $2, $3, NOW()
                )
                ON CONFLICT (user_id, channel_id) DO UPDATE
                SET
                    viewed_at = NOW(),
                    updated_at = NOW()
                RETURNING
                    id as "id!: Uuid",
                    user_id as "user_id!: String",
                    channel_id as "channel_id!: Uuid",
                    created_at as "created_at!: DateTime<Utc>",
                    updated_at as "updated_at!: DateTime<Utc>",
                    viewed_at as "viewed_at?: DateTime<Utc>",
                    interacted_at as "interacted_at?: DateTime<Utc>"
                "#,
                    macro_uuid::generate_uuid_v7(),
                    user_id,
                    channel_id,
                )
                .fetch_one(&self.pool)
                .await?
            }
            ActivityType::Interact => {
                sqlx::query_as!(
                    Activity,
                    r#"
                INSERT INTO comms_activity (
                    id,
                    user_id,
                    channel_id,
                    interacted_at
                )
                VALUES (
                    $1, $2, $3, NOW()
                )
                ON CONFLICT (user_id, channel_id) DO UPDATE
                SET
                    interacted_at = NOW(),
                    updated_at = NOW()
                RETURNING
                    id as "id!: Uuid",
                    user_id as "user_id!: String",
                    channel_id as "channel_id!: Uuid",
                    created_at as "created_at!: DateTime<Utc>",
                    updated_at as "updated_at!: DateTime<Utc>",
                    viewed_at as "viewed_at?: DateTime<Utc>",
                    interacted_at as "interacted_at?: DateTime<Utc>"
                "#,
                    macro_uuid::generate_uuid_v7(),
                    user_id,
                    channel_id,
                )
                .fetch_one(&self.pool)
                .await?
            }
        };
        Ok(activity)
    }
}
