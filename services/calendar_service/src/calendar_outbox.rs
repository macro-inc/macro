//! Durable calendar backfill publication.

#[cfg(test)]
mod test;

use crate::backfill_queue::{CalendarBackfillMessage, CalendarBackfillQueueClient, MAX_BATCH};
use chrono::Utc;
use messages_core::changes::{ChannelChangeLogPruner, ChannelChangeLogRetention};
use sqlx::PgPool;
use uuid::Uuid;
use {
    calendar_events_core::changes::CalendarChangeLogPruner,
    calendar_events_core::changes::CalendarChangeLogRetention,
    calendar_events_core::ports::GoogleCalendarSyncRepository,
    calendar_events_core::service::GoogleCalendarSyncScheduler,
};

/// Rows one round publishes at most, far above what routine re-syncs arm in
/// one interval, so the scheduler and reaper keep their interval. A round that
/// publishes this many starts the next one at once, so a backlog drains
/// without waiting out the interval.
const ROUND_LIMIT: usize = 500;
const ROUND_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);
const CHANGE_LOG_RETENTION_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60 * 60);

struct OutboxRow {
    id: Uuid,
    backfill_job_id: Uuid,
    email_link_id: Uuid,
    kind: String,
}

/// Continuously schedule due syncs, reap wedged jobs, publish calendar outbox
/// rows to calendar's own backfill queue, and hourly prune the calendar
/// and channel change logs and turn off Google calendars whose grant lacks
/// the calendar capability. A channel prune round is bounded; while old rows
/// remain it runs again a round interval later instead of an hour later, even
/// while a calendar backlog skips the wait between rounds.
///
/// Row locks are held through each SQS batch publish. A crash after publish
/// but before commit can duplicate a message, so every consumer remains
/// idempotent by calendar job id.
pub async fn run<R, P, C>(
    db: PgPool,
    queue: CalendarBackfillQueueClient,
    scheduler: GoogleCalendarSyncScheduler<R>,
    retention: CalendarChangeLogRetention<P>,
    channel_retention: ChannelChangeLogRetention<C>,
    calendar_sync_enabled: bool,
    cancellation_token: tokio_util::sync::CancellationToken,
) where
    R: GoogleCalendarSyncRepository,
    P: CalendarChangeLogPruner,
    C: ChannelChangeLogPruner,
{
    let mut next_retention = tokio::time::Instant::now();
    let mut next_channel_retention = next_retention;
    loop {
        if cancellation_token.is_cancelled() {
            return;
        }
        // With calendar sync disabled, outbox rows keep accumulating
        // unpublished and due syncs never re-arm — enabling the flag later
        // resumes everything without a migration.
        let prune = tokio::time::Instant::now() >= next_retention;
        let mut more = false;
        if calendar_sync_enabled {
            more = run_round(&db, &queue, &scheduler, &retention, prune, ROUND_LIMIT).await;
        }
        if prune {
            next_retention = tokio::time::Instant::now() + CHANGE_LOG_RETENTION_INTERVAL;
        }
        // Channels do not depend on the calendar switch.
        if tokio::time::Instant::now() >= next_channel_retention {
            let round = channel_retention
                .run_once(Utc::now())
                .await
                .inspect_err(|error| {
                    tracing::error!(error = ?error, "failed to prune the channel change log");
                })
                .ok();
            next_channel_retention =
                next_channel_prune(tokio::time::Instant::now(), round.is_some_and(|r| r.more));
        }
        // A calendar round that published its limit starts the next at once.
        if more {
            continue;
        }
        tokio::select! {
            _ = tokio::time::sleep(ROUND_INTERVAL) => {}
            _ = cancellation_token.cancelled() => return,
        }
    }
}

/// When the channel change log is pruned next: a round interval later while a
/// bounded round left old rows behind, otherwise after the usual interval. The
/// deadline, not the calendar loop, paces a backlog: a calendar round that
/// fills its limit starts the next at once, and must not take ten more
/// 10,000-row deletes with it each time.
fn next_channel_prune(now: tokio::time::Instant, more: bool) -> tokio::time::Instant {
    if more {
        now + ROUND_INTERVAL
    } else {
        now + CHANGE_LOG_RETENTION_INTERVAL
    }
}

/// One scheduler round, traced on its own so each round's queries and
/// publishes form one finished trace. `outbox_depth` and
/// `oldest_armed_seconds` are the rows still waiting once the round has
/// published and how long the oldest has waited. Returns whether the round
/// published its limit, so the next one should start at once.
#[tracing::instrument(
    name = "calendar.sync_scheduler",
    skip_all,
    fields(
        scheduled = tracing::field::Empty,
        reaped = tracing::field::Empty,
        disabled = tracing::field::Empty,
        published = tracing::field::Empty,
        outbox_depth = tracing::field::Empty,
        oldest_armed_seconds = tracing::field::Empty,
        pruned = tracing::field::Empty,
    )
)]
async fn run_round<R, P>(
    db: &PgPool,
    queue: &CalendarBackfillQueueClient,
    scheduler: &GoogleCalendarSyncScheduler<R>,
    retention: &CalendarChangeLogRetention<P>,
    prune: bool,
    round_limit: usize,
) -> bool
where
    R: GoogleCalendarSyncRepository,
    P: CalendarChangeLogPruner,
{
    let span = tracing::Span::current();
    if let Ok(scheduled) = scheduler.run_once(Utc::now()).await.inspect_err(|error| {
        tracing::error!(error=?error, "failed to schedule due Google Calendar syncs");
    }) {
        span.record("scheduled", scheduled);
    }
    if let Ok(reaped) = scheduler.reap_once(Utc::now()).await.inspect_err(|error| {
        tracing::error!(error=?error, "failed to reap wedged Google Calendar syncs");
    }) {
        span.record("reaped", reaped);
    }
    if prune
        && let Ok(disabled) = scheduler.disable_without_capability_once().await.inspect_err(|error| {
            tracing::error!(error = ?error, "failed to turn off Google calendars without the calendar capability");
        })
    {
        span.record("disabled", disabled);
    }
    let drained = drain_calendar(db, queue, round_limit)
        .await
        .inspect_err(|error| {
            tracing::error!(error = ?error, "failed to publish calendar backfill outbox");
        })
        .ok();
    if let Some(drained) = &drained {
        span.record("published", drained.published);
    }
    if let Ok(backlog) = outbox_backlog(db).await.inspect_err(|error| {
        tracing::error!(error = ?error, "failed to measure the calendar backfill outbox");
    }) {
        span.record("outbox_depth", backlog.depth);
        span.record("oldest_armed_seconds", backlog.oldest_armed_seconds);
    }
    if prune
        && let Ok(pruned) = retention.run_once(Utc::now()).await.inspect_err(|error| {
            tracing::error!(error = ?error, "failed to prune the calendar change log");
        })
    {
        span.record("pruned", pruned);
    }
    drained.is_some_and(|drained| drained.more)
}

/// Return a calendar backfill delivery to the outbox so the drain republishes
/// it once calendar sync is enabled again. Deliveries received while the
/// switch is off would otherwise be acked and lost.
#[tracing::instrument(skip(db), err)]
pub async fn republish_calendar_job(db: &PgPool, backfill_job_id: Uuid) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        UPDATE calendar_sync_outbox
        SET published_at = NULL,
            armed_at = now()
        WHERE backfill_job_id = $1
          AND published_at IS NOT NULL
        "#,
        backfill_job_id,
    )
    .execute(db)
    .await?;
    Ok(())
}

#[derive(Debug, Default)]
struct Drained {
    published: usize,
    /// The round published its limit and SQS took everything, so rows may
    /// still be waiting.
    more: bool,
}

/// Publish unpublished rows a batch at a time: first imports and retries
/// before routine re-syncs, each in the order it was armed, so a row re-armed
/// every cycle never holds back one armed after it.
#[tracing::instrument(skip(db, queue), err)]
async fn drain_calendar(
    db: &PgPool,
    queue: &CalendarBackfillQueueClient,
    round_limit: usize,
) -> anyhow::Result<Drained> {
    let mut drained = Drained::default();
    let mut claimed = 0;
    while claimed < round_limit {
        let limit = MAX_BATCH.min(round_limit - claimed);
        let mut tx = db.begin().await?;
        let rows = sqlx::query_as!(
            OutboxRow,
            r#"
            SELECT
                outbox.id,
                outbox.backfill_job_id,
                job.email_link_id,
                job.kind
            FROM calendar_sync_outbox outbox
            JOIN calendar_backfill_jobs job ON job.id = outbox.backfill_job_id
            WHERE outbox.published_at IS NULL
            ORDER BY outbox.routine, outbox.armed_at, outbox.id
            FOR UPDATE OF outbox SKIP LOCKED
            LIMIT $1
            "#,
            limit as i64,
        )
        .fetch_all(&mut *tx)
        .await?;
        if rows.is_empty() {
            tx.commit().await?;
            return Ok(drained);
        }
        claimed += rows.len();

        let mut done = Vec::with_capacity(rows.len());
        let mut messages = Vec::with_capacity(rows.len());
        for row in &rows {
            match to_queue_message(row) {
                Ok(message) => messages.push((row.id, message)),
                Err(error) => {
                    // An unmappable row must still be marked published: the
                    // drain always selects the oldest unpublished rows, so
                    // leaving it would take a slot in every batch forever.
                    tracing::error!(error = ?error, outbox_id = %row.id, "skipping unmappable calendar outbox row");
                    done.push(row.id);
                }
            }
        }
        let outcome = queue.enqueue_batch(&messages).await?;
        drained.published += outcome.accepted.len();
        done.extend(outcome.accepted);
        let mut retryable = 0;
        for rejected in outcome.rejected {
            if rejected.retryable {
                retryable += 1;
                tracing::warn!(outbox_id = %rejected.id, code = %rejected.code, "SQS failed a calendar backfill message; it stays in the outbox");
            } else {
                // SQS refused the message itself, so it can never go out and
                // is skipped like an unmappable row.
                tracing::error!(outbox_id = %rejected.id, code = %rejected.code, "SQS refused a calendar backfill message; skipping it");
                done.push(rejected.id);
            }
        }
        sqlx::query!(
            r#"
            UPDATE calendar_sync_outbox
            SET published_at = now()
            WHERE id = ANY($1)
            "#,
            &done,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;

        if retryable > 0 || rows.len() < limit {
            return Ok(drained);
        }
    }
    drained.more = true;
    Ok(drained)
}

struct Backlog {
    depth: i64,
    oldest_armed_seconds: i64,
}

async fn outbox_backlog(db: &PgPool) -> anyhow::Result<Backlog> {
    let backlog = sqlx::query_as!(
        Backlog,
        r#"
        SELECT
            count(*) AS "depth!",
            COALESCE(floor(extract(epoch FROM now() - min(armed_at))), 0)::bigint AS "oldest_armed_seconds!"
        FROM calendar_sync_outbox
        WHERE published_at IS NULL
        "#,
    )
    .fetch_one(db)
    .await?;
    Ok(backlog)
}

fn to_queue_message(row: &OutboxRow) -> anyhow::Result<CalendarBackfillMessage> {
    match row.kind.as_str() {
        "google_calendar" => Ok(CalendarBackfillMessage::GoogleCalendar {
            link_id: row.email_link_id,
            calendar_job_id: row.backfill_job_id,
        }),
        kind => anyhow::bail!("unsupported calendar backfill kind: {kind}"),
    }
}
