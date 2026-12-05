//! Postgres adapter for the `activity_events` table (MacroDB).

mod team_feed;
#[cfg(test)]
mod test;
mod timeline;

mod agent_activity;
mod entity_history;
mod ids;
mod user_activity;

use std::collections::HashMap;
use std::num::{NonZeroU32, NonZeroU64};
use std::str::FromStr;

use chrono::{DateTime, Utc};
use model_entity::EntityType;
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::{
    models::{
        ActionDecodeError, Activity, ActivityRecord, Actor, NON_TOUCH_ACTION_TAGS, PurgedActivity,
        RecordedAction,
    },
    overview::{ActivityOverview, ActivityWindow, DayCount, EntityRank, TOP_ENTITY_LIMIT},
    ports::{
        ActivityFeedPage, ActivityRange, ActivityReads, ActivityReceipt, ActivityRepo,
        EntityActivityMap, SubjectActivityPresence,
    },
};

/// Writes activities to MacroDB.
#[derive(Debug, Clone)]
pub struct PgActivityRepo {
    pool: PgPool,
}

impl PgActivityRepo {
    /// Builds the adapter over a MacroDB pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// Insert activities through a pool or an existing transaction.
///
/// The caller owns commit and rollback when passing a transaction connection.
pub async fn insert_activities<'e, E>(
    executor: E,
    activities: &[Activity],
) -> Result<(), sqlx::Error>
where
    E: sqlx::PgExecutor<'e>,
{
    if activities.is_empty() {
        return Ok(());
    }

    let mut ids = Vec::with_capacity(activities.len());
    let mut correlations = Vec::with_capacity(activities.len());
    let mut verbs = Vec::with_capacity(activities.len());
    let mut actor_ids = Vec::with_capacity(activities.len());
    let mut subject_ids = Vec::with_capacity(activities.len());
    let mut actions = Vec::with_capacity(activities.len());
    let mut payloads = Vec::with_capacity(activities.len());
    let mut entity_types = Vec::with_capacity(activities.len());
    let mut entity_ids = Vec::with_capacity(activities.len());
    let mut occurred_ats = Vec::with_capacity(activities.len());
    for activity in activities {
        let (action, payload) = activity.action.to_columns();
        ids.push(activity.id);
        correlations.push(activity.agent_correlation_id);
        verbs.push(activity.agent_verb.map(|verb| verb.to_string()));
        actor_ids.push(activity.actor.as_ref().to_owned());
        subject_ids.push(activity.subject_id.clone());
        actions.push(action.to_owned());
        payloads.push(payload);
        entity_types.push(activity.entity_type.as_ref().to_owned());
        entity_ids.push(activity.entity_id.clone());
        occurred_ats.push(activity.occurred_at);
    }

    sqlx::query!(
        r#"
        INSERT INTO activity_events
            (id, actor_id, subject_id, action, action_payload,
             entity_type, entity_id, occurred_at, agent_correlation_id, agent_verb)
        SELECT * FROM UNNEST(
            $1::uuid[], $2::text[], $3::text[], $4::text[], $5::jsonb[],
            $6::text[], $7::text[], $8::timestamptz[], $9::uuid[], $10::text[])
        ON CONFLICT (id) DO NOTHING
        "#,
        &ids,
        &actor_ids,
        &subject_ids,
        &actions,
        payloads.as_slice() as &[Option<serde_json::Value>],
        &entity_types,
        &entity_ids,
        &occurred_ats,
        correlations.as_slice() as &[Option<Uuid>],
        verbs.as_slice() as &[Option<String>],
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Remove entity history through a pool or the owning domain's transaction,
/// returning who the removed rows may still be shown to.
#[tracing::instrument(
    name = "activity.purge",
    skip_all,
    fields(
        entity_count = entities.len(),
        subject_count = tracing::field::Empty,
        teammate_count = tracing::field::Empty,
    ),
    err
)]
pub async fn purge_entities<'e, E>(
    executor: E,
    entities: &[(EntityType, String)],
) -> Result<PurgedActivity, sqlx::Error>
where
    E: sqlx::PgExecutor<'e>,
{
    let mut purged = PurgedActivity::default();
    if entities.is_empty() {
        return Ok(purged);
    }

    let entity_types: Vec<String> = entities
        .iter()
        .map(|(entity_type, _)| entity_type.as_ref().to_owned())
        .collect();
    let entity_ids: Vec<String> = entities.iter().map(|(_, id)| id.clone()).collect();

    let rows = sqlx::query_file!(
        "src/outbound/pg_activity_repo/purge.sql",
        &entity_types,
        &entity_ids,
    )
    .fetch_all(executor)
    .await?;

    // A row with an entity is a subject's; one without is a teammate's.
    for row in rows {
        match (row.entity_type, row.entity_id) {
            (Some(entity_type), Some(entity_id)) => {
                let Ok(entity_type) = EntityType::from_str(&entity_type) else {
                    continue;
                };
                purged
                    .subjects
                    .entry(row.user_id)
                    .or_default()
                    .insert((entity_type, entity_id));
            }
            _ => {
                purged.teammates.insert(row.user_id);
            }
        }
    }
    let span = tracing::Span::current();
    span.record("subject_count", purged.subjects.len());
    span.record("teammate_count", purged.teammates.len());
    Ok(purged)
}

/// Whether an entity's history records more appearance changes than `known`,
/// through a pool or the owning domain's transaction. Reads at most one entry
/// past `known`, however long the history, so a domain that counts the changes
/// it made learns whether anyone else made one.
pub async fn appearance_changes_exceed<'e, E>(
    executor: E,
    entity_type: EntityType,
    entity_id: &str,
    known: u32,
) -> Result<bool, sqlx::Error>
where
    E: sqlx::PgExecutor<'e>,
{
    let known = i64::from(known);
    let seen = sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "seen!"
        FROM (
            SELECT 1
            FROM activity_events
            WHERE entity_type = $1
                AND entity_id = $2
                AND action = 'appearance_changed'
            LIMIT $3
        ) AS recorded
        "#,
        entity_type.as_ref(),
        entity_id,
        known + 1,
    )
    .fetch_one(executor)
    .await?;
    Ok(seen > known)
}

impl ActivityRepo for PgActivityRepo {
    type Err = sqlx::Error;

    async fn insert_activities(
        &self,
        activities: &[Activity],
    ) -> Result<Vec<ActivityReceipt>, Self::Err> {
        insert_activities(&self.pool, activities).await?;
        Ok(Vec::new())
    }

    async fn purge_entities(
        &self,
        entities: &[(EntityType, String)],
    ) -> Result<PurgedActivity, Self::Err> {
        purge_entities(&self.pool, entities).await
    }
}

/// One `activity_events` row as fetched, before decoding.
struct StoredRow {
    agent_correlation_id: Option<Uuid>,
    agent_verb: Option<String>,
    id: Uuid,
    actor_id: String,
    action: String,
    action_payload: Option<serde_json::Value>,
    subject_id: String,
    entity_type: String,
    entity_id: String,
    occurred_at: DateTime<Utc>,
}

impl StoredRow {
    /// Decodes the raw row, forward-tolerantly for the action and
    /// skip-with-warn for corruption the model can't represent: one bad row
    /// must not fail a whole page.
    fn decode(self) -> Option<ActivityRecord> {
        let entity_type = EntityType::from_str(&self.entity_type)
            .inspect_err(|error| {
                tracing::warn!(
                    activity_id = %self.id,
                    entity_type = %self.entity_type,
                    ?error,
                    "skipping activity row with unknown entity type"
                );
            })
            .ok()?;
        let actor = Actor::try_from(self.actor_id)
            .inspect_err(|error| {
                tracing::warn!(
                    activity_id = %self.id,
                    ?error,
                    "skipping activity row with unparseable actor"
                );
            })
            .ok()?;
        let (action, decode_error) = RecordedAction::from_columns(self.action, self.action_payload);
        // An unknown tag is expected during rollouts (newer writer); a known
        // tag that won't decode is corruption or a payload shape change.
        if let Some(error) = decode_error
            && !matches!(error, ActionDecodeError::UnknownTag)
        {
            tracing::warn!(
                activity_id = %self.id,
                ?error,
                "known action tag with undecodable payload"
            );
        }
        Some(ActivityRecord {
            id: self.id,
            agent_correlation_id: self.agent_correlation_id,
            agent_verb: self
                .agent_verb
                .as_deref()
                .and_then(|verb| verb.parse().ok()),
            actor,
            subject_id: self.subject_id,
            entity_type,
            entity_id: self.entity_id,
            action,
            occurred_at: self.occurred_at,
        })
    }
}

impl ActivityReads for PgActivityRepo {
    type Err = sqlx::Error;

    async fn subject_feed(
        &self,
        subject_id: &str,
        cursor: Option<(DateTime<Utc>, Uuid)>,
        limit: NonZeroU32,
    ) -> Result<ActivityFeedPage, Self::Err> {
        // One extra raw row as the has-more probe. The page boundary and the
        // next cursor come from the raw rows, before decoding: a corrupt row
        // shrinks the visible page but never ends pagination.
        let limit = limit.get();
        let fetch = i64::from(limit) + 1;
        // Two static queries instead of one `$x IS NULL OR …` merge, which
        // would defeat the (subject_id, occurred_at DESC, id DESC) index.
        let mut rows = match cursor {
            None => {
                sqlx::query_as!(
                    StoredRow,
                    r#"
                    SELECT id, agent_correlation_id, agent_verb, actor_id, action, action_payload,
                           subject_id, entity_type, entity_id, occurred_at
                    FROM activity_events
                    WHERE subject_id = $1
                    AND action <> 'appearance_changed'
                    ORDER BY occurred_at DESC, id DESC
                    LIMIT $2
                    "#,
                    subject_id,
                    fetch,
                )
                .fetch_all(&self.pool)
                .await?
            }
            Some((cursor_at, cursor_id)) => {
                sqlx::query_as!(
                    StoredRow,
                    r#"
                    SELECT id, agent_correlation_id, agent_verb, actor_id, action, action_payload,
                           subject_id, entity_type, entity_id, occurred_at
                    FROM activity_events
                    WHERE subject_id = $1 AND (occurred_at, id) < ($2, $3)
                    AND action <> 'appearance_changed'
                    ORDER BY occurred_at DESC, id DESC
                    LIMIT $4
                    "#,
                    subject_id,
                    cursor_at,
                    cursor_id,
                    fetch,
                )
                .fetch_all(&self.pool)
                .await?
            }
        };

        let has_more = rows.len() > limit as usize;
        rows.truncate(limit as usize);
        let next = has_more
            .then(|| rows.last().map(|row| (row.occurred_at, row.id)))
            .flatten();
        Ok(ActivityFeedPage {
            records: rows.into_iter().filter_map(StoredRow::decode).collect(),
            next,
        })
    }

    async fn teammate_feed(
        &self,
        viewer_id: &str,
        cursor: Option<(DateTime<Utc>, Uuid)>,
        limit: NonZeroU32,
    ) -> Result<ActivityFeedPage, Self::Err> {
        team_feed::teammate_feed(&self.pool, viewer_id, cursor, limit, team_feed::TEAM_SCAN).await
    }

    async fn entity_activity(
        &self,
        _viewer: &macro_user_id::user_id::MacroUserIdStr<'_>,
        keys: &[(EntityType, String)],
        per_entity_limit: u32,
    ) -> Result<EntityActivityMap, Self::Err> {
        if keys.is_empty() {
            return Ok(HashMap::new());
        }

        // Dedupe: a repeated key would run its lateral twice and stack
        // 2x the limit into that entity's map entry.
        let mut seen = std::collections::HashSet::new();
        let unique: Vec<&(EntityType, String)> =
            keys.iter().filter(|key| seen.insert(*key)).collect();
        let entity_types: Vec<String> = unique
            .iter()
            .map(|(entity_type, _)| entity_type.as_ref().to_owned())
            .collect();
        let entity_ids: Vec<String> = unique.iter().map(|(_, id)| id.clone()).collect();

        // One lateral scan of the (entity_type, entity_id, occurred_at DESC,
        // id DESC) index per requested entity, in a single round trip.
        let rows = sqlx::query_as!(
            StoredRow,
            r#"
            SELECT a.id AS "id!", a.agent_correlation_id, a.agent_verb, a.actor_id AS "actor_id!",
                   a.action AS "action!", a.action_payload,
                   a.subject_id AS "subject_id!",
                   a.entity_type AS "entity_type!", a.entity_id AS "entity_id!",
                   a.occurred_at AS "occurred_at!"
            FROM UNNEST($1::text[], $2::text[]) AS k(entity_type, entity_id)
            JOIN LATERAL (
                SELECT * FROM activity_events e
                WHERE e.entity_type = k.entity_type AND e.entity_id = k.entity_id
                ORDER BY e.occurred_at DESC, e.id DESC
                LIMIT $3
            ) a ON TRUE
            ORDER BY a.occurred_at DESC, a.id DESC
            "#,
            &entity_types,
            &entity_ids,
            i64::from(per_entity_limit),
        )
        .fetch_all(&self.pool)
        .await?;

        let mut by_entity = EntityActivityMap::new();
        for row in rows {
            let Some(record) = row.decode() else { continue };
            by_entity
                .entry((record.entity_type, record.entity_id.clone()))
                .or_default()
                .push(record);
        }
        Ok(by_entity)
    }
    async fn subject_overview(
        &self,
        subject_id: &str,
        window: ActivityWindow,
    ) -> Result<ActivityOverview, Self::Err> {
        let zone = window.zone.name();
        let rankable_entity_types = rankable_entity_types();
        // `timestamp AT TIME ZONE` picks the later UTC instant when local
        // midnight is repeated (Havana 2027-11-07 is 04:00Z and 05:00Z).
        // Widen the sargable envelope, then keep rows by local date so the
        // first midnight is included and the exclusive end stays exclusive.
        let day_rows = sqlx::query!(
            r#"
            SELECT (occurred_at AT TIME ZONE $1)::date AS "day!",
                   count(*)::bigint AS "n!"
            FROM activity_events
            WHERE subject_id = $2
              AND action <> 'appearance_changed'
              AND occurred_at >= ($3::date::timestamp AT TIME ZONE $1)
                               - INTERVAL '26 hours'
              AND occurred_at <  ($4::date::timestamp AT TIME ZONE $1)
              AND (occurred_at AT TIME ZONE $1)::date >= $3::date
              AND (occurred_at AT TIME ZONE $1)::date <  $4::date
            GROUP BY 1
            ORDER BY 1
            "#,
            zone,
            subject_id,
            window.start,
            window.end,
        )
        .fetch_all(&self.pool)
        .await?;

        let rank_rows = sqlx::query!(
            r#"
            SELECT entity_type, entity_id, count(*)::bigint AS "n!"
            FROM activity_events
            WHERE subject_id = $2
              AND action <> 'appearance_changed'
              AND occurred_at >= ($3::date::timestamp AT TIME ZONE $1)
                               - INTERVAL '26 hours'
              AND occurred_at <  ($4::date::timestamp AT TIME ZONE $1)
              AND (occurred_at AT TIME ZONE $1)::date >= $3::date
              AND (occurred_at AT TIME ZONE $1)::date <  $4::date
              AND entity_type = ANY($5::text[])
            GROUP BY 1, 2
            ORDER BY count(*) DESC, entity_type ASC, entity_id ASC
            LIMIT $6
            "#,
            zone,
            subject_id,
            window.start,
            window.end,
            &rankable_entity_types,
            TOP_ENTITY_LIMIT,
        )
        .fetch_all(&self.pool)
        .await?;

        let days = day_rows
            .into_iter()
            .map(|row| {
                Ok(DayCount {
                    day: row.day,
                    count: positive_count(row.n)?,
                })
            })
            .collect::<Result<Vec<_>, sqlx::Error>>()?;

        let mut top_entities = Vec::with_capacity(rank_rows.len());
        for row in rank_rows {
            let Some(entity_type) = EntityType::from_str(&row.entity_type)
                .inspect_err(|error| {
                    tracing::warn!(
                        entity_type = %row.entity_type,
                        entity_id = %row.entity_id,
                        ?error,
                        "skipping activity rank with unknown entity type"
                    );
                })
                .ok()
            else {
                continue;
            };
            top_entities.push(EntityRank {
                entity_type,
                entity_id: row.entity_id,
                count: positive_count(row.n)?,
            });
        }

        ActivityOverview::new(window, days, top_entities)
            .map_err(|error| sqlx::Error::Decode(Box::new(error)))
    }

    async fn subject_activity_range(
        &self,
        subject_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        limit: NonZeroU32,
    ) -> Result<ActivityRange, Self::Err> {
        let limit = limit.get();
        let fetch = i64::from(limit) + 1;
        let mut rows = sqlx::query_as!(
            StoredRow,
            r#"
            SELECT id, agent_correlation_id, agent_verb, actor_id, action, action_payload,
                   subject_id, entity_type, entity_id, occurred_at
            FROM activity_events
            WHERE subject_id = $1
              AND action <> 'appearance_changed'
              AND occurred_at >= $2
              AND occurred_at < $3
            ORDER BY occurred_at DESC, id DESC
            LIMIT $4
            "#,
            subject_id,
            from,
            to,
            fetch,
        )
        .fetch_all(&self.pool)
        .await?;

        let truncated = rows.len() > limit as usize;
        rows.truncate(limit as usize);
        Ok(ActivityRange {
            records: rows.into_iter().filter_map(StoredRow::decode).collect(),
            truncated,
        })
    }
}

impl SubjectActivityPresence for PgActivityRepo {
    type Err = sqlx::Error;

    // One range probe of idx_activity_events_subject that stops at the first touch.
    #[tracing::instrument(skip_all, err)]
    async fn touched_between(
        &self,
        subject_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<bool, Self::Err> {
        let skipped: Vec<String> = NON_TOUCH_ACTION_TAGS
            .iter()
            .map(|tag| (*tag).to_owned())
            .collect();
        sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM activity_events
                WHERE subject_id = $1
                  AND occurred_at >= $2
                  AND occurred_at < $3
                  AND action <> ALL($4)
            ) AS "touched!"
            "#,
            subject_id,
            from,
            to,
            &skipped,
        )
        .fetch_one(&self.pool)
        .await
    }
}

/// Compile-fails when [`EntityType`] grows a variant that is missing from
/// [`rankable_entity_types`].
#[allow(dead_code)]
const fn _rankable_entity_types_are_exhaustive(entity_type: EntityType) {
    match entity_type {
        EntityType::User
        | EntityType::Chat
        | EntityType::Channel
        | EntityType::ChannelMessage
        | EntityType::Document
        | EntityType::Project
        | EntityType::EmailThread
        | EntityType::CalendarEvent
        | EntityType::Team
        | EntityType::Call
        | EntityType::ForeignEntity
        | EntityType::StaticFile
        | EntityType::CrmCompany
        | EntityType::CrmContact
        | EntityType::Reminder
        | EntityType::Skill
        | EntityType::AgentSession
        | EntityType::ScheduledAction
        | EntityType::Initiative
        | EntityType::Database
        | EntityType::CrmPipeline
        | EntityType::DatabaseRow
        | EntityType::Form
        | EntityType::ExternalChat
        | EntityType::Harness => {}
    }
}

/// Snake-case names [`EntityType::from_str`] accepts.
fn rankable_entity_types() -> Vec<String> {
    [
        EntityType::User,
        EntityType::Chat,
        EntityType::Channel,
        EntityType::ChannelMessage,
        EntityType::Document,
        EntityType::Project,
        EntityType::EmailThread,
        EntityType::CalendarEvent,
        EntityType::Team,
        EntityType::Call,
        EntityType::ForeignEntity,
        EntityType::StaticFile,
        EntityType::CrmCompany,
        EntityType::CrmContact,
        EntityType::Reminder,
        EntityType::Skill,
        EntityType::AgentSession,
        EntityType::ScheduledAction,
        EntityType::Initiative,
        EntityType::Database,
        EntityType::DatabaseRow,
        EntityType::Form,
    ]
    .into_iter()
    .map(|entity_type| entity_type.as_ref().to_owned())
    .collect()
}

fn positive_count(value: i64) -> Result<NonZeroU64, sqlx::Error> {
    u64::try_from(value)
        .ok()
        .and_then(NonZeroU64::new)
        .ok_or_else(|| {
            sqlx::Error::Decode(
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("activity aggregate count must be positive, got {value}"),
                )
                .into(),
            )
        })
}
