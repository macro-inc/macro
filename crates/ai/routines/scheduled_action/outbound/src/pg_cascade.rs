//! Routine cascades in Postgres: the lineage of runs another run started
//! (`scheduled_action_cascade_run`), the counted limits under the chain's
//! advisory lock, and the history records of refused triggers.
//!
//! Lock order is always the action row (the caller's `FOR UPDATE`), then the
//! chain's advisory lock. Recording a refusal takes no advisory lock: it only
//! waits on the action row (its foreign key and `notify_once`), and refused
//! rows never share an index entry with admitted ones.

use agent_attribution::{Cascade, CascadePath};
use chrono::{DateTime, Timelike, Utc};
use macro_uuid::{Uuid, generate_uuid_v7};
use rootcause::Report;
use sqlx::{PgConnection, PgPool};
use tracing::Instrument;

use scheduled_action_core::cascade::{
    BlockReason, CascadeAdmission, CascadeLimits, CascadeVia, CausedBy, ChainRoutine, ChainRun,
    RefusalNotice, RunChain, counted,
};
use scheduled_action_core::event_runs::BlockedTrigger;
use scheduled_action_core::models::{ActionExecutionRecord, BlockedRun};

use crate::stored_json::without_nul;

/// The outcome column's value for an admitted run.
const ADMITTED: &str = "admitted";

/// Bound on one chain's page: above the 100 admitted runs a chain may
/// have, with room for folded refusals.
pub const MAX_CHAIN_ROWS: i64 = 500;

/// Count the parent run's admitted children and the chain's admitted runs
/// under the chain's advisory lock, and, when both are under their limits,
/// write the admitted run's lineage row. In the caller's transaction, after
/// its lock on the started routine's row, so the count and the insert commit
/// together: two triggers from one parent can't both take the last slot.
#[expect(clippy::too_many_arguments, reason = "the lineage row's columns")]
pub(crate) async fn admit_counted(
    tx: &mut PgConnection,
    admission: &CascadeAdmission,
    limits: &CascadeLimits,
    action_id: Uuid,
    via: CascadeVia,
    event_id: Option<Uuid>,
    run_id: Option<Uuid>,
) -> Result<Result<(), BlockReason>, Report> {
    let span = tracing::info_span!(
        "routine.cascade_lock",
        cascade.id = %admission.cascade_id,
        children = tracing::field::Empty,
        runs = tracing::field::Empty,
    );
    async {
        // A redelivered event already admitted keeps its row, whatever the
        // chain's counts are now.
        if let Some(event_id) = event_id {
            let admitted = sqlx::query_scalar!(
                r#"
                SELECT EXISTS (
                    SELECT 1 FROM scheduled_action_cascade_run
                    WHERE action_id = $1 AND event_id = $2 AND outcome = 'admitted'
                ) AS "admitted!"
                "#,
                action_id,
                event_id,
            )
            .fetch_one(&mut *tx)
            .await?;
            if admitted {
                return Ok(Ok(()));
            }
        }
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended('routine-cascade:' || ($1::uuid)::text, 0))",
            admission.cascade_id,
        )
        .execute(&mut *tx)
        .await?;
        let children = sqlx::query_scalar!(
            r#"
            SELECT count(*) AS "children!" FROM (
                SELECT 1 FROM scheduled_action_cascade_run
                WHERE parent_run_id = $1 AND outcome = 'admitted'
                LIMIT $2
            ) c
            "#,
            admission.parent_run_id,
            i64::from(limits.max_fan_out),
        )
        .fetch_one(&mut *tx)
        .await?;
        let runs = sqlx::query_scalar!(
            r#"
            SELECT count(*) AS "runs!" FROM (
                SELECT 1 FROM scheduled_action_cascade_run
                WHERE cascade_id = $1 AND outcome = 'admitted'
                LIMIT $2
            ) c
            "#,
            admission.cascade_id,
            i64::from(limits.max_runs),
        )
        .fetch_one(&mut *tx)
        .await?;
        let span = tracing::Span::current();
        span.record("children", children);
        span.record("runs", runs);
        let children = u16::try_from(children).unwrap_or(u16::MAX);
        let runs = u16::try_from(runs).unwrap_or(u16::MAX);
        if let Err(reason) = counted(children, runs, limits) {
            return Ok(Err(reason));
        }
        sqlx::query!(
            r#"
            INSERT INTO scheduled_action_cascade_run
                (id, cascade_id, parent_run_id, parent_action_id, action_id, depth, path, via,
                 event_id, outcome, run_id)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'admitted', $10)
            ON CONFLICT (action_id, event_id) WHERE outcome = 'admitted' DO NOTHING
            "#,
            generate_uuid_v7(),
            admission.cascade_id,
            admission.parent_run_id,
            admission.parent_action_id,
            action_id,
            i16::from(admission.depth()),
            admission.path.as_slice(),
            via.as_ref(),
            event_id,
            run_id,
        )
        .execute(&mut *tx)
        .await?;
        Ok(Ok(()))
    }
    .instrument(span)
    .await
}

/// At an event run's claim: give its lineage row the run's id, and read
/// which run started it. `None` for a chain's first run.
pub(crate) async fn claim_event_lineage(
    tx: &mut PgConnection,
    action_id: Uuid,
    event_id: Uuid,
    run_id: Uuid,
) -> Result<Option<CascadeAdmission>, Report> {
    let row = sqlx::query!(
        r#"
        UPDATE scheduled_action_cascade_run SET run_id = $3
        WHERE action_id = $1 AND event_id = $2 AND outcome = 'admitted'
        RETURNING cascade_id, parent_run_id, parent_action_id, path
        "#,
        action_id,
        event_id,
        run_id,
    )
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(CascadeAdmission {
        cascade_id: row.cascade_id,
        parent_run_id: row.parent_run_id,
        parent_action_id: row.parent_action_id,
        path: CascadePath::new(&row.path)?,
    }))
}

/// Names the history record of refusals with no run: random, fixed, used
/// for nothing else.
const UNPARENTED_NAMESPACE: Uuid = Uuid::from_u128(0x3c0b_9d1e_52f4_4a87_8e1d_7b26_c4a9_0f63);

/// The history record of `action_id`'s refusals with no run in the clock
/// hour of `at`: the same on every instance, a UUIDv7 stamped with the hour.
pub(crate) fn unparented_record_id(action_id: Uuid, at: DateTime<Utc>) -> Uuid {
    let hour = at
        .with_minute(0)
        .and_then(|at| at.with_second(0))
        .and_then(|at| at.with_nanosecond(0))
        .unwrap_or(at);
    let hashed = Uuid::new_v5(
        &UNPARENTED_NAMESPACE,
        format!("{action_id}:{}", hour.timestamp()).as_bytes(),
    );
    let mut random = [0_u8; 10];
    random.copy_from_slice(&hashed.as_bytes()[6..16]);
    let millis = u64::try_from(hour.timestamp_millis()).unwrap_or_default();
    uuid::Builder::from_unix_timestamp_millis(millis, &random).into_uuid()
}

/// The history a refusal shows, folding `count` triggers.
fn blocked_run(blocked: &BlockedTrigger, count: u32) -> BlockedRun {
    BlockedRun {
        reason: blocked.reason,
        caused_by: blocked.parent.map(|parent| parent.caused_by()),
        path: blocked
            .parent
            .map(|parent| parent.path.as_slice().to_vec())
            .unwrap_or_default(),
        via: blocked.via,
        event: blocked
            .event
            .as_ref()
            .map(|event| event.event_name().as_str().to_owned()),
        entity_id: blocked
            .event
            .as_ref()
            .and_then(|event| event.entity_id())
            .map(|id| id.to_string()),
        limit: blocked.limit,
        count,
    }
}

/// Record a refused trigger: with a parent run, one lineage row per parent
/// run, routine and reason, folding later refusals (an event no newer than
/// the last one folded, a redelivery, is counted once) and one history record with that row's id; with none, one
/// history record per routine per hour that counts them.
pub(crate) async fn record_blocked(
    pool: &PgPool,
    blocked: BlockedTrigger,
) -> Result<Option<RefusalNotice>, Report> {
    let mut tx = pool.begin().await?;
    let event_id = blocked
        .event
        .as_ref()
        .map(|event| event.event_id().as_uuid());
    let Some(parent) = blocked.parent else {
        let id = unparented_record_id(blocked.action_id, blocked.at);
        let record = ActionExecutionRecord::blocked(
            id,
            blocked.action_id,
            blocked.at,
            blocked_run(&blocked, 1),
        );
        // Event ids are UUIDv7: an event no newer than the last one folded
        // in is a redelivery (or arrived out of order), and isn't counted
        // again.
        let inserted = sqlx::query_scalar!(
            r#"
            INSERT INTO action_execution_record
                (id, action_id, resource_id, start_time, end_time, is_success, result, created_at)
            VALUES ($1, $2, NULL, $3, $3, false,
                    CASE WHEN $5::uuid IS NULL THEN $4
                         ELSE jsonb_set($4, '{blocked,last_event_id}', to_jsonb($5::uuid)) END,
                    $3)
            ON CONFLICT (id) DO UPDATE SET
                end_time = EXCLUDED.end_time,
                result = jsonb_set(
                    jsonb_set(
                        action_execution_record.result, '{blocked,count}',
                        to_jsonb(COALESCE((action_execution_record.result #>> '{blocked,count}')::int, 1) + 1)),
                    '{blocked,last_event_id}',
                    COALESCE(to_jsonb($5::uuid), action_execution_record.result #> '{blocked,last_event_id}', 'null'::jsonb))
            WHERE action_execution_record.action_id = EXCLUDED.action_id
              AND ($5::uuid IS NULL
                   OR (action_execution_record.result #>> '{blocked,last_event_id}') IS NULL
                   OR $5::uuid > (action_execution_record.result #>> '{blocked,last_event_id}')::uuid)
            RETURNING (xmax = 0) AS "inserted!"
            "#,
            id,
            blocked.action_id,
            blocked.at,
            without_nul(record.result),
            event_id,
        )
        .fetch_optional(&mut *tx)
        .await?;
        let notice = match inserted {
            Some(true) => notify_once(&mut tx, &blocked, id).await?,
            _ => None,
        };
        tx.commit().await?;
        return Ok(notice);
    };
    let folded = sqlx::query!(
        r#"
        INSERT INTO scheduled_action_cascade_run
            (id, cascade_id, parent_run_id, parent_action_id, action_id, depth, path, via,
             event_id, outcome, last_event_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $9)
        ON CONFLICT (parent_run_id, action_id, outcome) WHERE outcome <> 'admitted'
        DO UPDATE SET blocked_count = scheduled_action_cascade_run.blocked_count + 1,
                      last_event_id = EXCLUDED.last_event_id
        WHERE EXCLUDED.last_event_id IS NULL
           OR scheduled_action_cascade_run.last_event_id IS NULL
           OR EXCLUDED.last_event_id > scheduled_action_cascade_run.last_event_id
        RETURNING id, blocked_count, (xmax = 0) AS "inserted!"
        "#,
        generate_uuid_v7(),
        parent.cascade_id,
        parent.parent_run_id,
        parent.parent_action_id,
        blocked.action_id,
        i16::from(parent.depth()),
        parent.path.as_slice(),
        blocked.via.as_ref(),
        event_id.filter(|_| blocked.via == CascadeVia::Event),
        blocked.reason.as_ref(),
    )
    .fetch_optional(&mut *tx)
    .await?;
    let Some(folded) = folded else {
        // A redelivery of the event folded last: counted already.
        tx.rollback().await?;
        return Ok(None);
    };
    let count = u32::try_from(folded.blocked_count)
        .unwrap_or_default()
        .saturating_add(1);
    if folded.inserted {
        let record = ActionExecutionRecord::blocked(
            folded.id,
            blocked.action_id,
            blocked.at,
            blocked_run(&blocked, count),
        );
        sqlx::query!(
            r#"
            INSERT INTO action_execution_record
                (id, action_id, resource_id, start_time, end_time, is_success, result, created_at)
            VALUES ($1, $2, NULL, $3, $3, false, $4, $3)
            ON CONFLICT (id) DO NOTHING
            "#,
            folded.id,
            blocked.action_id,
            blocked.at,
            without_nul(record.result),
        )
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query!(
            r#"
            UPDATE action_execution_record
            SET result = jsonb_set(result, '{blocked,count}', to_jsonb($2::int)), end_time = $3
            WHERE id = $1
            "#,
            folded.id,
            i32::try_from(count).unwrap_or(i32::MAX),
            blocked.at,
        )
        .execute(&mut *tx)
        .await?;
    }
    let notice = if folded.inserted {
        notify_once(&mut tx, &blocked, folded.id).await?
    } else {
        None
    };
    tx.commit().await?;
    Ok(notice)
}

/// A new refusal record's notice for its owner, unless they were told of
/// one for this routine in the last day: the routine row keeps when.
async fn notify_once(
    tx: &mut PgConnection,
    blocked: &BlockedTrigger,
    record_id: Uuid,
) -> Result<Option<RefusalNotice>, Report> {
    let routine = sqlx::query!(
        r#"
        UPDATE scheduled_action SET refusal_notified_at = now()
        WHERE id = $1
          AND (refusal_notified_at IS NULL OR refusal_notified_at < now() - interval '24 hours')
        RETURNING name, owner
        "#,
        blocked.action_id,
    )
    .fetch_optional(&mut *tx)
    .await?;
    Ok(routine.map(|routine| RefusalNotice {
        routine_id: blocked.action_id,
        routine_name: routine.name,
        owner: routine.owner,
        reason: blocked.reason,
        record_id,
    }))
}

/// A chain's rows in creation order: one bounded read of the chain's index.
async fn chain(pool: &PgPool, cascade_id: Uuid) -> Result<Vec<ChainRun>, Report> {
    let rows = sqlx::query!(
        r#"
        SELECT id, parent_run_id, parent_action_id, action_id, depth, via, event_id,
               outcome, blocked_count, run_id, created_at
        FROM scheduled_action_cascade_run
        WHERE cascade_id = $1
        ORDER BY id
        LIMIT $2
        "#,
        cascade_id,
        MAX_CHAIN_ROWS,
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(ChainRun {
                id: row.id,
                caused_by: CausedBy {
                    routine_id: row.parent_action_id,
                    run_id: row.parent_run_id,
                },
                action_id: row.action_id,
                depth: u8::try_from(row.depth)?,
                via: row.via.parse()?,
                event_id: row.event_id,
                blocked: match row.outcome.as_str() {
                    ADMITTED => None,
                    outcome => Some(outcome.parse()?),
                },
                blocked_count: u32::try_from(row.blocked_count)?,
                run_id: row.run_id,
                created_at: row.created_at,
            })
        })
        .collect()
}

/// The chain a run is part of, from its lineage row (a refused trigger's
/// history record has its row's id); `None` for a chain's first run (or one
/// recorded before chains were), whose id is the chain's.
async fn chain_of_run(
    pool: &PgPool,
    action_id: Uuid,
    run_id: Uuid,
) -> Result<Option<Cascade>, Report> {
    let row = sqlx::query!(
        r#"
        SELECT cascade_id, path FROM scheduled_action_cascade_run
        WHERE run_id = $1 AND action_id = $2
        UNION ALL
        SELECT cascade_id, path FROM scheduled_action_cascade_run
        WHERE id = $1 AND action_id = $2 AND outcome <> 'admitted'
        LIMIT 1
        "#,
        run_id,
        action_id,
    )
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let (Some(cascade_id), Some(mut path)) = (row.cascade_id, row.path) else {
        return Ok(None);
    };
    path.push(action_id);
    Ok(Some(Cascade {
        id: cascade_id,
        run_id,
        path: CascadePath::new(&path)?,
    }))
}

/// The chain run `run_id` of `action_id` is part of. A run with no lineage
/// row is its chain's first; it must be the routine's (a history record, a
/// claim it holds, or a run it started), so a run id alone reads no one
/// else's chain.
pub(crate) async fn run_chain(
    pool: &PgPool,
    action_id: Uuid,
    run_id: Uuid,
) -> Result<Option<RunChain>, Report> {
    let (cascade_id, root_routine_id) = match chain_of_run(pool, action_id, run_id).await? {
        Some(cascade) => (cascade.id, cascade.path.as_slice()[0]),
        None => {
            let owned = sqlx::query_scalar!(
                r#"
                SELECT (
                    EXISTS (SELECT 1 FROM action_execution_record WHERE id = $1 AND action_id = $2)
                    OR EXISTS (SELECT 1 FROM scheduled_action WHERE id = $2 AND claim_token = $1)
                    OR EXISTS (
                        SELECT 1 FROM scheduled_action_cascade_run
                        WHERE parent_run_id = $1 AND parent_action_id = $2
                          AND outcome = 'admitted'
                    )
                    OR EXISTS (
                        SELECT 1 FROM scheduled_action_cascade_run
                        WHERE parent_run_id = $1 AND parent_action_id = $2
                          AND outcome <> 'admitted'
                    )
                ) AS "owned!"
                "#,
                run_id,
                action_id,
            )
            .fetch_one(pool)
            .await?;
            if !owned {
                return Ok(None);
            }
            (run_id, action_id)
        }
    };
    Ok(Some(RunChain {
        cascade_id,
        root_routine_id,
        runs: chain(pool, cascade_id).await?,
    }))
}

/// The routines `ids` names that still exist: their owners and names.
pub(crate) async fn chain_routines(
    pool: &PgPool,
    ids: &[Uuid],
) -> Result<std::collections::HashMap<Uuid, ChainRoutine>, Report> {
    let rows = sqlx::query!(
        "SELECT id, owner, name FROM scheduled_action WHERE id = ANY($1)",
        ids,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            (
                row.id,
                ChainRoutine {
                    owner: row.owner,
                    name: row.name,
                },
            )
        })
        .collect())
}
