//! The work log in Postgres: `teammate_work_log` and its entity links.
//!
//! Reads also take each row's billed runtime minutes from `time_entry`
//! (runtime entries of the row's wake, `time_entry_runtime_user_date`) and the
//! reader's team from `team_agents` and `team_user`, read-only.

#[cfg(test)]
mod test;

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::{
    models::{EntityLink, NewWorkLog, WorkLogCursor, WorkLogEntry, WorkLogKind, WriteOutcome},
    ports::WorkLogRepo,
};

/// Postgres implementation of [`WorkLogRepo`].
#[derive(Clone)]
pub struct PgWorkLog {
    pool: PgPool,
}

impl PgWorkLog {
    /// The work log on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

struct Row {
    id: Uuid,
    wake_id: Option<Uuid>,
    task_id: Option<String>,
    kind: WorkLogKind,
    summary: String,
    detail: Option<serde_json::Value>,
    occurred_at: DateTime<Utc>,
}

impl WorkLogRepo for PgWorkLog {
    type Err = sqlx::Error;

    #[tracing::instrument(name = "teammate.work_log.insert", skip_all, err)]
    async fn insert(&self, row: &NewWorkLog) -> Result<Option<WriteOutcome>, Self::Err> {
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query!(
            r#"
            INSERT INTO teammate_work_log
                (id, agent_user_id, team_id, wake_id, task_id, kind, summary, detail, occurred_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, COALESCE($9, now()))
            ON CONFLICT (id) DO NOTHING
            "#,
            row.id,
            row.agent.as_ref(),
            row.team_id,
            row.wake_id,
            row.task_id,
            row.kind as WorkLogKind,
            row.summary,
            row.detail,
            row.occurred_at,
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if inserted == 0 {
            let owner = sqlx::query_scalar!(
                "SELECT agent_user_id FROM teammate_work_log WHERE id = $1",
                row.id,
            )
            .fetch_optional(&mut *tx)
            .await?;
            return Ok(
                (owner.as_deref() == Some(row.agent.as_ref())).then_some(WriteOutcome::Replayed)
            );
        }
        let types: Vec<String> = row
            .links
            .iter()
            .map(|link| link.entity_type.to_string())
            .collect();
        let ids: Vec<String> = row
            .links
            .iter()
            .map(|link| link.entity_id.clone())
            .collect();
        sqlx::query!(
            r#"
            INSERT INTO teammate_work_log_entity (log_id, entity_type, entity_id)
            SELECT $1, entity_type, entity_id
            FROM UNNEST($2::text[], $3::text[]) AS link(entity_type, entity_id)
            ON CONFLICT DO NOTHING
            "#,
            row.id,
            &types,
            &ids,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(WriteOutcome::Written))
    }

    #[tracing::instrument(name = "teammate.work_log.page", skip(self, agent), err)]
    async fn page(
        &self,
        agent: &MacroUserIdStr<'_>,
        before: Option<WorkLogCursor>,
        limit: u8,
    ) -> Result<Vec<WorkLogEntry>, Self::Err> {
        let (before_at, before_id) = before.map(|cursor| (cursor.occurred_at, cursor.id)).unzip();
        let rows = sqlx::query_as!(
            Row,
            r#"
            SELECT id, wake_id, task_id, kind AS "kind: WorkLogKind", summary, detail, occurred_at
            FROM teammate_work_log
            WHERE agent_user_id = $1
              AND (occurred_at, id) < (COALESCE($2::timestamptz, 'infinity'), COALESCE($3::uuid, 'ffffffff-ffff-ffff-ffff-ffffffffffff'))
            ORDER BY occurred_at DESC, id DESC
            LIMIT $4
            "#,
            agent.as_ref(),
            before_at,
            before_id,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }

        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let mut links: HashMap<Uuid, Vec<EntityLink>> = HashMap::new();
        for link in sqlx::query!(
            r#"
            SELECT log_id, entity_type, entity_id
            FROM teammate_work_log_entity
            WHERE log_id = ANY($1)
            ORDER BY log_id, entity_type, entity_id
            "#,
            &ids,
        )
        .fetch_all(&self.pool)
        .await?
        {
            // A type this build doesn't know is left out, never guessed.
            if let Ok(entity_type) = link.entity_type.parse::<EntityType>() {
                links.entry(link.log_id).or_default().push(EntityLink {
                    entity_type,
                    entity_id: link.entity_id,
                });
            }
        }

        let wakes: Vec<Uuid> = rows.iter().filter_map(|row| row.wake_id).collect();
        let minutes: HashMap<Uuid, i64> = sqlx::query!(
            r#"
            SELECT wake_id AS "wake_id!", sum(minutes)::bigint AS "minutes!"
            FROM time_entry
            WHERE user_id = $1 AND source = 'runtime' AND wake_id = ANY($2)
            GROUP BY wake_id
            "#,
            agent.as_ref(),
            &wakes,
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| (row.wake_id, row.minutes))
        .collect();

        Ok(rows
            .into_iter()
            .map(|row| WorkLogEntry {
                links: links.remove(&row.id).unwrap_or_default(),
                wake_minutes: row
                    .wake_id
                    .and_then(|wake| minutes.get(&wake))
                    .and_then(|minutes| u32::try_from(*minutes).ok()),
                id: row.id,
                wake_id: row.wake_id,
                task_id: row.task_id,
                kind: row.kind,
                summary: row.summary,
                detail: row.detail,
                occurred_at: row.occurred_at,
            })
            .collect())
    }

    async fn shared_team(
        &self,
        agent: &MacroUserIdStr<'_>,
        reader: &MacroUserIdStr<'_>,
    ) -> Result<Option<Uuid>, Self::Err> {
        sqlx::query_scalar!(
            r#"
            SELECT ta.team_id
            FROM team_agents ta
            JOIN team_user tu ON tu.team_id = ta.team_id AND tu.user_id = $2
            WHERE ta.user_id = $1
            "#,
            agent.as_ref(),
            reader.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await
    }
}
