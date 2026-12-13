//! Switching a personal or team Status catalog to its own copies of the
//! built-in options, on the first edit of a built-in.
//!
//! The edit copies every built-in into the catalog inside its own transaction,
//! under the catalog's lock, and queues a `status_catalog_repoints` row. Until
//! that job moves the catalog's tasks, readers show a task's built-in as its
//! catalog's copy ([`show_catalog_copies`]) and writers already store the copy
//! (`status_facts::task_catalog_status_option`), so nobody waits on the job.

#[cfg(test)]
mod test;

use std::collections::HashMap;

use anyhow::Context as _;
use properties_core::status_repoints::{RepointJob, RepointOwner, StatusRepointRepository};
use sqlx::{PgConnection, PgExecutor, PgPool};
use system_properties_core::model::{StatusOption, SystemPropertyKey};
use uuid::Uuid;

/// The channel a queued repoint notifies, on commit.
pub const REPOINT_CHANNEL: &str = "status_catalog_repoints";

/// How long a claim keeps other workers off a job.
const CLAIM: &str = "30 minutes";

/// Longest stored error text.
const MAX_ERROR_CHARS: usize = 500;

/// The system catalog's Status options, the ones a catalog copies.
pub(crate) const BUILT_IN_STATUSES: [Uuid; 7] = [
    StatusOption::NOT_STARTED_UUID,
    StatusOption::IN_PROGRESS_UUID,
    StatusOption::IN_REVIEW_UUID,
    StatusOption::COMPLETED_UUID,
    StatusOption::CANCELED_UUID,
    StatusOption::BACKLOG_UUID,
    StatusOption::DUPLICATE_UUID,
];

/// Copies every built-in Status option the catalog has no copy of yet, and
/// queues the repoint of its tasks when it made any. Returns each built-in's
/// copy, archived ones included. The caller holds the catalog's lock.
pub(crate) async fn switch_catalog(
    conn: &mut PgConnection,
    owner_user_id: Option<&str>,
    owner_team_id: Option<Uuid>,
) -> anyhow::Result<HashMap<Uuid, Uuid>> {
    // One copy per source per owner (a unique index): an existing copy wins.
    let copied = sqlx::query!(
        r#"
        INSERT INTO property_options (
            id, property_definition_id, display_order, string_value, color,
            option_group, owner_user_id, owner_team_id, source_option_id
        )
        SELECT gen_random_uuid(), built_in.property_definition_id, built_in.display_order,
            built_in.string_value, built_in.color, built_in.option_group, $2, $3, built_in.id
        FROM property_options built_in
        WHERE built_in.property_definition_id = $1
            -- The owner index's key, so the built-ins are read without
            -- walking every catalog's options.
            AND COALESCE(built_in.owner_user_id, '') = ''
            AND COALESCE(built_in.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                = '00000000-0000-0000-0000-000000000000'::uuid
            AND built_in.owner_user_id IS NULL
            AND built_in.owner_team_id IS NULL
        ON CONFLICT DO NOTHING
        "#,
        SystemPropertyKey::STATUS_UUID,
        owner_user_id,
        owner_team_id,
    )
    .execute(&mut *conn)
    .await?
    .rows_affected();

    if copied > 0 {
        queue_repoint(&mut *conn, owner_user_id, owner_team_id).await?;
    }
    copies(&mut *conn, owner_user_id, owner_team_id).await
}

/// Each built-in's copy in the catalog.
async fn copies(
    executor: impl PgExecutor<'_>,
    owner_user_id: Option<&str>,
    owner_team_id: Option<Uuid>,
) -> anyhow::Result<HashMap<Uuid, Uuid>> {
    let rows = sqlx::query!(
        r#"
        SELECT copy.source_option_id AS "source_option_id!", copy.id
        FROM property_options copy
        WHERE copy.property_definition_id = $1
            AND COALESCE(copy.owner_user_id, '') = COALESCE($2, '')
            AND COALESCE(copy.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                = COALESCE($3, '00000000-0000-0000-0000-000000000000'::uuid)
            AND copy.source_option_id IS NOT NULL
        "#,
        SystemPropertyKey::STATUS_UUID,
        owner_user_id,
        owner_team_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.source_option_id, row.id))
        .collect())
}

/// Queues the catalog's repoint, carrying the current trace so the job joins
/// it. A queued row already covers the catalog. The notification goes out on
/// commit.
async fn queue_repoint(
    conn: &mut PgConnection,
    owner_user_id: Option<&str>,
    owner_team_id: Option<Uuid>,
) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        INSERT INTO status_catalog_repoints (id, owner_user_id, owner_team_id, trace_parent)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (
            COALESCE(owner_user_id, ''),
            COALESCE(owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
        ) DO NOTHING
        "#,
        Uuid::now_v7(),
        owner_user_id,
        owner_team_id,
        current_traceparent(),
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!("SELECT pg_notify($1, '')", REPOINT_CHANNEL)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// The current span's W3C `traceparent`, when it is in a trace.
fn current_traceparent() -> Option<String> {
    let mut headers = http::HeaderMap::new();
    macro_tower_layers::inject_trace_headers(&mut headers);
    headers
        .get("traceparent")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

/// A task id, its Status value, and optionally its stored source.
pub type ShownStatus<'a> = (
    &'a str,
    &'a mut serde_json::Value,
    Option<&'a mut Option<Uuid>>,
);

/// Shows each task's built-in Status option as its catalog's copy, when the
/// catalog has one, archived or not: the value a finished repoint would
/// store. `rows` are Status values (`{"type": "SelectString", "value": [id]}`)
/// with their task ids; others are left alone. A shown copy also sets the
/// row's stored source, when given, to the built-in.
pub async fn show_catalog_copies<'a>(
    executor: impl PgExecutor<'_>,
    rows: impl IntoIterator<Item = ShownStatus<'a>>,
) -> Result<(), sqlx::Error> {
    let mut built_in: Vec<(&'a mut serde_json::Value, Option<&'a mut Option<Uuid>>)> = Vec::new();
    let mut task_ids: Vec<String> = Vec::new();
    let mut option_ids: Vec<Uuid> = Vec::new();
    for (task_id, values, source) in rows {
        let Some(option_id) = values
            .get("value")
            .and_then(|value| value.get(0))
            .and_then(serde_json::Value::as_str)
            .and_then(|id| Uuid::parse_str(id).ok())
        else {
            continue;
        };
        if BUILT_IN_STATUSES.contains(&option_id) {
            task_ids.push(task_id.to_owned());
            option_ids.push(option_id);
            built_in.push((values, source));
        }
    }
    if built_in.is_empty() {
        return Ok(());
    }

    // Each task: its binding by key, then one probe of the per-owner source
    // index on all its columns. As a join, Postgres drove it by the source
    // alone and filtered every catalog's copies per task. A binding's catalog
    // is its user's when personal, its team's when team (`status_facts`).
    let copies = sqlx::query!(
        r#"
        SELECT input.position AS "position!", copy.id AS "id!"
        FROM unnest($1::text[], $2::uuid[]) WITH ORDINALITY AS input(task_id, option_id, position)
        JOIN task_catalog_bindings binding ON binding.document_id = input.task_id
        CROSS JOIN LATERAL (
            SELECT own.id FROM property_options own
            WHERE own.source_option_id = input.option_id
                AND COALESCE(own.owner_user_id, '') = CASE WHEN binding.scope_kind = 'personal'
                    THEN COALESCE(binding.user_id, '') ELSE '' END
                AND COALESCE(own.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                    = CASE WHEN binding.scope_kind = 'team'
                    THEN COALESCE(binding.team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                    ELSE '00000000-0000-0000-0000-000000000000'::uuid END
            LIMIT 1
        ) copy
        "#,
        &task_ids,
        &option_ids,
    )
    .fetch_all(executor)
    .await?;
    for copy in copies {
        let Some(index) = usize::try_from(copy.position - 1).ok() else {
            continue;
        };
        let (Some((values, source)), Some(option_id)) =
            (built_in.get_mut(index), option_ids.get(index))
        else {
            continue;
        };
        if let Some(value) = values.get_mut("value") {
            *value = serde_json::json!([copy.id.to_string()]);
            if let Some(source) = source {
                **source = Some(*option_id);
            }
        }
    }
    Ok(())
}

/// Stores repoint jobs in `status_catalog_repoints` and moves tasks with the
/// status catalog switch's statements.
#[derive(Clone)]
pub struct PgStatusRepointRepository {
    pool: PgPool,
}

impl PgStatusRepointRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl StatusRepointRepository for PgStatusRepointRepository {
    async fn claim(&self) -> anyhow::Result<Option<RepointJob>> {
        let row = sqlx::query!(
            r#"
            UPDATE status_catalog_repoints job
            SET attempts = job.attempts + 1,
                claimed_until = now() + $1::text::interval
            WHERE job.id = (
                SELECT due.id FROM status_catalog_repoints due
                WHERE due.next_attempt_at <= now()
                    AND (due.claimed_until IS NULL OR due.claimed_until < now())
                ORDER BY due.next_attempt_at
                LIMIT 1
                FOR UPDATE SKIP LOCKED
            )
            RETURNING job.id, job.owner_user_id, job.owner_team_id, job.attempts,
                job.trace_parent
            "#,
            CLAIM,
        )
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let owner = match (row.owner_user_id, row.owner_team_id) {
            (Some(user_id), None) => RepointOwner::User(user_id),
            (None, Some(team_id)) => RepointOwner::Team(team_id),
            _ => anyhow::bail!("repoint {} has no single owner", row.id),
        };
        Ok(Some(RepointJob {
            id: row.id,
            owner,
            attempt: u32::try_from(row.attempts).unwrap_or(u32::MAX),
            trace_parent: row.trace_parent,
        }))
    }

    async fn tasks_to_move(&self, owner: &RepointOwner) -> anyhow::Result<Vec<Uuid>> {
        let (user_id, team_id) = owner_columns(owner);
        let built_ins: Vec<String> = BUILT_IN_STATUSES.iter().map(Uuid::to_string).collect();
        // Each binding probes its one Status row (`LIMIT 1`); a join would hash
        // every Status row instead.
        let ids = sqlx::query_scalar!(
            r#"
            SELECT status.id AS "id!"
            FROM (
                SELECT document_id FROM task_catalog_bindings
                WHERE scope_kind = 'personal' AND user_id = $1
                UNION ALL
                SELECT document_id FROM task_catalog_bindings
                WHERE scope_kind = 'team' AND team_id = $2
            ) binding
            CROSS JOIN LATERAL (
                SELECT status.id, status.values FROM entity_properties status
                WHERE status.entity_id = binding.document_id
                    AND status.entity_type = 'TASK'
                    AND status.property_definition_id = $3
                LIMIT 1
            ) status
            WHERE status.values->'value'->>0 = ANY($4)
            "#,
            user_id,
            team_id,
            SystemPropertyKey::STATUS_UUID,
            &built_ins,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(ids)
    }

    async fn move_tasks(&self, owner: &RepointOwner, status_ids: &[Uuid]) -> anyhow::Result<u64> {
        let (user_id, team_id) = owner_columns(owner);
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        sqlx::query!("SET LOCAL statement_timeout = '30s'")
            .execute(&mut *tx)
            .await?;
        let copies = copies(&mut *tx, user_id, team_id).await?;
        let (from, to): (Vec<String>, Vec<Uuid>) = copies
            .into_iter()
            .map(|(built_in, copy)| (built_in.to_string(), copy))
            .unzip();
        // Only rows still on a built-in move, so a rerun resumes. The stored
        // group and source come from the copy, and `updated_at` puts each moved
        // value in the search reindex window.
        let moved = sqlx::query!(
            r#"
            UPDATE entity_properties status
            SET values = jsonb_set(status.values, '{value}', jsonb_build_array(copy.id)),
                status_option_group = copy.option_group,
                status_source_option_id = copy.source_option_id,
                updated_at = now()
            FROM unnest($1::text[], $2::uuid[]) AS mapping(from_id, to_id)
            JOIN property_options copy ON copy.id = mapping.to_id
            WHERE status.id = ANY($3)
                AND status.values->'value'->>0 = mapping.from_id
            "#,
            &from,
            &to,
            status_ids,
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        tx.commit().await?;
        Ok(moved)
    }

    async fn complete(&self, job: &RepointJob) -> anyhow::Result<()> {
        sqlx::query!("DELETE FROM status_catalog_repoints WHERE id = $1", job.id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn retry_later(&self, job: &RepointJob, error: &str) -> anyhow::Result<()> {
        let error: String = error.chars().take(MAX_ERROR_CHARS).collect();
        // 30 seconds, doubling per attempt, at most an hour.
        let delay_seconds = 30_i64.saturating_mul(1_i64 << job.attempt.min(7)).min(3600);
        sqlx::query!(
            r#"
            UPDATE status_catalog_repoints
            SET next_attempt_at = now() + make_interval(secs => $2),
                claimed_until = NULL,
                last_error = $3
            WHERE id = $1
            "#,
            job.id,
            delay_seconds as f64,
            error,
        )
        .execute(&self.pool)
        .await
        .context("could not schedule the repoint's retry")?;
        Ok(())
    }
}

fn owner_columns(owner: &RepointOwner) -> (Option<&str>, Option<Uuid>) {
    match owner {
        RepointOwner::User(user_id) => (Some(user_id.as_str()), None),
        RepointOwner::Team(team_id) => (None, Some(*team_id)),
    }
}
