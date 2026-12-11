//! The SQL of the switch. Every step is safe to repeat: copies insert with
//! `ON CONFLICT DO NOTHING`, and a repoint only moves tasks still on the options
//! it moves away from, so a rerun resumes where an interrupted run stopped.

#[cfg(test)]
mod test;

use std::time::Duration;

use anyhow::ensure;
use sqlx::PgPool;
use system_properties_core::model::SystemPropertyKey;
use uuid::Uuid;

/// The system catalog: today's five built-in options plus Backlog and Duplicate.
const SYSTEM_OPTION_COUNT: usize = 7;
const ATTEMPTS: u32 = 5;
/// Small task transactions, paused between: see `run_catalog`.
const TASKS_PER_TRANSACTION: usize = 50;
const PAUSE: Duration = Duration::from_millis(50);

/// A personal or team catalog of Status options, keyed like `task_catalog_bindings`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Catalog {
    Personal(String),
    Team(Uuid),
}

impl Catalog {
    fn owner(&self) -> (Option<&str>, Option<Uuid>) {
        match self {
            Self::Personal(user_id) => (Some(user_id), None),
            Self::Team(team_id) => (None, Some(*team_id)),
        }
    }
}

/// Moves tasks from system options to their catalog's copies, or back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Switch,
    Undo,
}

/// Reads the system catalog's option ids and refuses a database without all seven.
pub(crate) async fn system_options(pool: &PgPool) -> anyhow::Result<Vec<Uuid>> {
    let ids = sqlx::query_scalar!(
        r#"
        SELECT id FROM property_options
        WHERE property_definition_id = $1
            AND owner_user_id IS NULL
            AND owner_team_id IS NULL
        ORDER BY display_order, id
        "#,
        SystemPropertyKey::STATUS_UUID,
    )
    .fetch_all(pool)
    .await?;
    ensure!(
        ids.len() == SYSTEM_OPTION_COUNT,
        "expected {SYSTEM_OPTION_COUNT} system Status options, found {}; apply the foundations migration first",
        ids.len(),
    );
    Ok(ids)
}

/// The database clock, as the `updated_after` for the search reindex.
pub(crate) async fn database_now(pool: &PgPool) -> anyhow::Result<String> {
    let now = sqlx::query_scalar!(
        r#"SELECT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS "now!""#
    )
    .fetch_one(pool)
    .await?;
    Ok(now)
}

/// The next page of catalogs after `after`, personal catalogs first, then teams,
/// read from the binding indexes.
pub(crate) async fn catalogs_after(
    pool: &PgPool,
    after: Option<&Catalog>,
    limit: i64,
) -> anyhow::Result<Vec<Catalog>> {
    if let Some(Catalog::Team(team_id)) = after {
        return team_catalogs_after(pool, Some(*team_id), limit).await;
    }

    let after_user = match after {
        Some(Catalog::Personal(user_id)) => user_id.as_str(),
        _ => "",
    };
    let users = personal_catalogs_after(pool, after_user, limit).await?;
    if !users.is_empty() {
        return Ok(users);
    }
    team_catalogs_after(pool, None, limit).await
}

async fn team_catalogs_after(
    pool: &PgPool,
    after: Option<Uuid>,
    limit: i64,
) -> anyhow::Result<Vec<Catalog>> {
    // Skip-scan one probe per team; a plain DISTINCT reads every team binding.
    let teams = sqlx::query_scalar!(
        r#"
        WITH RECURSIVE teams (team_id, position) AS (
            (
                SELECT team_id, 1::BIGINT FROM task_catalog_bindings
                WHERE scope_kind = 'team'
                    AND team_id > COALESCE($1, '00000000-0000-0000-0000-000000000000'::UUID)
                ORDER BY team_id
                LIMIT 1
            )
            UNION ALL
            SELECT (
                SELECT next.team_id FROM task_catalog_bindings next
                WHERE next.scope_kind = 'team' AND next.team_id > teams.team_id
                ORDER BY next.team_id
                LIMIT 1
            ), teams.position + 1
            FROM teams
            WHERE teams.team_id IS NOT NULL AND teams.position < $2
        )
        SELECT team_id AS "team_id!" FROM teams WHERE team_id IS NOT NULL
        "#,
        after,
        limit,
    )
    .fetch_all(pool)
    .await?;
    Ok(teams.into_iter().map(Catalog::Team).collect())
}

async fn personal_catalogs_after(
    pool: &PgPool,
    after: &str,
    limit: i64,
) -> anyhow::Result<Vec<Catalog>> {
    let users = sqlx::query_scalar!(
        r#"
        SELECT DISTINCT user_id AS "user_id!" FROM task_catalog_bindings
        WHERE scope_kind = 'personal' AND user_id > $1
        ORDER BY user_id
        LIMIT $2
        "#,
        after,
        limit,
    )
    .fetch_all(pool)
    .await?;
    Ok(users.into_iter().map(Catalog::Personal).collect())
}

/// (from, to) pairs between the catalog's copies and their `source_option_id`:
/// system option to copy on a switch, back on an undo. Custom options have no
/// source. Owner predicates match the per-owner indexes.
async fn mapping<'c>(
    executor: impl sqlx::PgExecutor<'c>,
    system: &[Uuid],
    catalog: &Catalog,
    direction: Direction,
) -> Result<Vec<(Uuid, Uuid)>, sqlx::Error> {
    let (user_id, team_id) = catalog.owner();
    let rows = sqlx::query!(
        r#"
        SELECT
            CASE WHEN $3 THEN copy.id ELSE copy.source_option_id END AS "from_id!",
            CASE WHEN $3 THEN copy.source_option_id ELSE copy.id END AS "to_id!"
        FROM property_options copy
        WHERE copy.property_definition_id = $5
            AND copy.string_value IS NOT NULL
            AND COALESCE(copy.owner_user_id, '') = COALESCE($1, '')
            AND COALESCE(copy.owner_team_id, '00000000-0000-0000-0000-000000000000'::UUID)
                = COALESCE($2, '00000000-0000-0000-0000-000000000000'::UUID)
            AND copy.source_option_id = ANY($4)
        "#,
        user_id,
        team_id,
        direction == Direction::Undo,
        system,
        SystemPropertyKey::STATUS_UUID,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.from_id, row.to_id))
        .collect())
}

/// The Status rows of the catalog's tasks on one of `from`. Each binding probes
/// its one Status row (`LIMIT 1`); a join would hash every Status row instead.
async fn tasks_on(
    pool: &PgPool,
    catalog: &Catalog,
    from: &[Uuid],
) -> Result<Vec<Uuid>, sqlx::Error> {
    let (user_id, team_id) = catalog.owner();
    let from: Vec<String> = from.iter().map(Uuid::to_string).collect();
    sqlx::query_scalar!(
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
        &from,
    )
    .fetch_all(pool)
    .await
}

/// Counts the catalog's tasks a run would move, without writing.
pub(crate) async fn tasks_to_move(
    pool: &PgPool,
    system: &[Uuid],
    catalog: &Catalog,
    direction: Direction,
) -> anyhow::Result<u64> {
    let from: Vec<Uuid> = match direction {
        Direction::Switch => system.to_vec(),
        Direction::Undo => mapping(pool, system, catalog, direction)
            .await?
            .into_iter()
            .map(|(from, _)| from)
            .collect(),
    };
    Ok(u64::try_from(tasks_on(pool, catalog, &from).await?.len())?)
}

/// Copies the catalog's options in one transaction, then repoints its tasks
/// in small transactions with a pause between. Each repointed task holds one
/// of the 1024 shared task dependency lock keys until commit, so a catalog-wide
/// transaction would make unrelated task writes fail. Returns tasks moved.
pub(crate) async fn run_catalog(
    pool: &PgPool,
    system: &[Uuid],
    catalog: &Catalog,
    direction: Direction,
) -> Result<u64, sqlx::Error> {
    let mapping = retry(|| prepare_catalog(pool, system, catalog, direction)).await?;
    let from: Vec<Uuid> = mapping.iter().map(|(from, _)| *from).collect();
    let to: Vec<Uuid> = mapping.iter().map(|(_, to)| *to).collect();
    let tasks = tasks_on(pool, catalog, &from).await?;

    let mut moved = 0;
    for ids in tasks.chunks(TASKS_PER_TRANSACTION) {
        moved += retry(|| move_tasks(pool, &from, &to, ids)).await?;
        tokio::time::sleep(PAUSE).await;
    }
    Ok(moved)
}

/// Retries serialization conflicts (the completion guard's lock), deadlocks
/// and lock timeouts.
async fn retry<T, F>(mut step: impl FnMut() -> F) -> Result<T, sqlx::Error>
where
    F: Future<Output = Result<T, sqlx::Error>>,
{
    let mut attempt = 1;
    loop {
        match step().await {
            Err(error) if attempt < ATTEMPTS && is_retryable(&error) => {
                tracing::warn!(attempt, error = %error, "retrying");
                tokio::time::sleep(Duration::from_millis(200 * u64::from(attempt))).await;
                attempt += 1;
            }
            result => return result,
        }
    }
}

fn is_retryable(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|error| error.code())
        .is_some_and(|code| matches!(code.as_ref(), "40001" | "40P01" | "55P03"))
}

async fn begin(pool: &PgPool) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query!("SET LOCAL lock_timeout = '5s'")
        .execute(&mut *tx)
        .await?;
    sqlx::query!("SET LOCAL statement_timeout = '30s'")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

/// Copies each system option the catalog has no copy of yet (switch only),
/// then reads the catalog's copy-to-source pairs.
async fn prepare_catalog(
    pool: &PgPool,
    system: &[Uuid],
    catalog: &Catalog,
    direction: Direction,
) -> Result<Vec<(Uuid, Uuid)>, sqlx::Error> {
    let (user_id, team_id) = catalog.owner();
    let mut tx = begin(pool).await?;
    if direction == Direction::Switch {
        // One copy per source per catalog (a unique index): an existing copy
        // wins, even renamed.
        let copy_ids: Vec<Uuid> = system.iter().map(|_| Uuid::now_v7()).collect();
        sqlx::query!(
            r#"
            INSERT INTO property_options (
                id, property_definition_id, display_order, string_value, color,
                option_group, owner_user_id, owner_team_id, source_option_id
            )
            SELECT copy.id, system.property_definition_id, system.display_order,
                system.string_value, system.color, system.option_group, $1, $2, system.id
            FROM unnest($3::UUID[], $4::UUID[]) AS copy(id, system_id)
            JOIN property_options system ON system.id = copy.system_id
            ON CONFLICT DO NOTHING
            "#,
            user_id,
            team_id,
            &copy_ids,
            system,
        )
        .execute(&mut *tx)
        .await?;
    }
    let mapping = mapping(&mut *tx, system, catalog, direction).await?;
    tx.commit().await?;
    Ok(mapping)
}

/// Repoints the given Status rows still on a `from` option to its `to`, with the
/// stored group and source of `to`. Setting `updated_at` puts each moved value
/// in the search reindex window.
async fn move_tasks(
    pool: &PgPool,
    from: &[Uuid],
    to: &[Uuid],
    ids: &[Uuid],
) -> Result<u64, sqlx::Error> {
    let mut tx = begin(pool).await?;
    let moved = sqlx::query!(
        r#"
        UPDATE entity_properties status
        SET values = jsonb_set(status.values, '{value}', jsonb_build_array(mapping.to_id)),
            status_option_group = target.option_group,
            status_source_option_id = target.source_option_id,
            updated_at = now()
        FROM unnest($1::UUID[], $2::UUID[]) AS mapping(from_id, to_id)
        JOIN property_options target ON target.id = mapping.to_id
        WHERE status.id = ANY($3)
            AND status.values->'value'->>0 = mapping.from_id::TEXT
        "#,
        from,
        to,
        ids,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(moved)
}
