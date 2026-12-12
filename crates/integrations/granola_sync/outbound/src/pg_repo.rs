use aes_gcm::{
    Aes256Gcm, KeyInit,
    aead::{Aead, AeadCore, OsRng, Payload},
};
use async_trait::async_trait;
use granola_sync_core::{
    models::*,
    ports::{Result, SyncRepository},
};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use sqlx::PgPool;
use std::collections::BTreeMap;
use uuid::Uuid;

/// What new rows store in `account_id`. Sync used to follow one Pipedream
/// account; it now follows whatever Granola connection the connectors
/// services count for the user, which names no account, so the column only
/// keeps older rows' values.
const CONNECTION_ACCOUNT: &str = "connection";

/// Signing secrets are encrypted at rest and bound to their connection ID.
pub struct PgSyncRepository {
    pool: PgPool,
    cipher: Aes256Gcm,
}

impl PgSyncRepository {
    pub fn new(pool: PgPool, key: &[u8; 32]) -> Self {
        Self {
            pool,
            cipher: Aes256Gcm::new(key.into()),
        }
    }
    fn encrypt(&self, id: Uuid, secret: SigningSecret) -> Result<Vec<u8>> {
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let ciphertext = self
            .cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: secret.0.as_bytes(),
                    aad: id.as_bytes(),
                },
            )
            .map_err(|_| rootcause::report!("could not encrypt webhook secret"))?;
        Ok([&nonce[..], &ciphertext].concat())
    }
    fn decrypt(&self, id: Uuid, data: Vec<u8>) -> Result<SigningSecret> {
        if data.len() < 12 {
            return Err(rootcause::report!("invalid encrypted webhook secret"));
        }
        let plaintext = self
            .cipher
            .decrypt(
                data[..12].into(),
                Payload {
                    msg: &data[12..],
                    aad: id.as_bytes(),
                },
            )
            .map_err(|_| rootcause::report!("could not decrypt webhook secret"))?;
        Ok(SigningSecret(String::from_utf8(plaintext)?))
    }
}

#[async_trait]
impl SyncRepository for PgSyncRepository {
    async fn by_user(&self, user: &MacroUserIdStr<'static>) -> Result<Option<Connection>> {
        let row = sqlx::query!(
            "SELECT id FROM granola_sync_connections WHERE user_id = $1",
            user.as_ref()
        )
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some(row) => self.by_id(row.id).await,
            None => Ok(None),
        }
    }
    async fn by_id(&self, id: Uuid) -> Result<Option<Connection>> {
        let row = sqlx::query!(
            "SELECT id, namespace, user_id, scope, enabled, endpoint_id, signing_secret,
                started_at, last_synced_at, last_error FROM granola_sync_connections WHERE id = $1",
            id
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            Ok(Connection {
                id: row.id,
                namespace: row.namespace,
                user_id: MacroUserIdStr::parse_from_str(&row.user_id)?.into_owned(),
                scope: row.scope.parse()?,
                enabled: row.enabled,
                endpoint_id: row.endpoint_id,
                secret: row
                    .signing_secret
                    .map(|s| self.decrypt(id, s))
                    .transpose()?,
                started_at: row.started_at,
                last_synced_at: row.last_synced_at,
                last_error: row.last_error.as_deref().map(str::parse).transpose()?,
            })
        })
        .transpose()
    }
    async fn states(&self) -> Result<Vec<SyncState>> {
        let rows = sqlx::query!(
            r#"SELECT id, user_id, account_id, scope, enabled, endpoint_id IS NOT NULL AS "has_endpoint!",
                started_at, last_error
            FROM granola_sync_connections"#
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(SyncState {
                    id: row.id,
                    user_id: MacroUserIdStr::parse_from_str(&row.user_id)?.into_owned(),
                    scope: row.scope.parse()?,
                    enabled: row.enabled,
                    has_endpoint: row.has_endpoint,
                    started_at: row.started_at,
                    last_error: row.last_error.as_deref().map(str::parse).transpose()?,
                })
            })
            .collect()
    }
    async fn reserve(&self, connection: &Connection) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query!(
            r#"INSERT INTO granola_sync_connections (id, user_id, account_id, scope, started_at, namespace)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (user_id) DO UPDATE SET id = EXCLUDED.id, account_id = EXCLUDED.account_id,
                scope = EXCLUDED.scope, started_at = EXCLUDED.started_at, enabled = false,
                endpoint_id = NULL, signing_secret = NULL, last_error = NULL, last_synced_at = NULL,
                backfill_cursor = NULL, backfill_completed_at = NULL, backfill_available_at = now(),
                backfill_lease_id = NULL, backfill_attempts = 0, backfill_handled = '{}',
                backfill_deferrals = 0, backfill_skipped = '[]', backfill_gave_up = NULL,
                backfill_note_failures = '{}', backfill_seen_cursors = '{}',
                backfill_listing_failures = 0, backfill_restarted = false
            WHERE granola_sync_connections.endpoint_id IS NOT NULL
                OR granola_sync_connections.last_error IS NOT NULL
                OR granola_sync_connections.started_at < now() - interval '2 minutes'
            RETURNING id"#,
            connection.id, connection.user_id.as_ref(), CONNECTION_ACCOUNT,
            connection.scope.as_ref(), connection.started_at, connection.namespace
        ).fetch_optional(tx.as_mut()).await?;
        if row.is_some() {
            sqlx::query!(
                "DELETE FROM granola_sync_events WHERE connection_id = $1",
                connection.id
            )
            .execute(tx.as_mut())
            .await?;
        }
        tx.commit().await?;
        Ok(row.is_some())
    }
    async fn activate(&self, id: Uuid, webhook: Webhook, scope: Scope) -> Result<bool> {
        let encrypted = self.encrypt(id, webhook.secret)?;
        let changed = sqlx::query!(
            "UPDATE granola_sync_connections SET enabled = true, endpoint_id = $2, signing_secret = $3, scope = $4
             WHERE id = $1 AND last_error IS NULL AND endpoint_id IS NULL",
            id, webhook.id, encrypted, scope.as_ref()
        ).execute(&self.pool).await?.rows_affected();
        Ok(changed == 1)
    }
    async fn stop(&self, id: Uuid) -> Result<()> {
        sqlx::query!(
            "UPDATE granola_sync_connections SET enabled = false, last_error = $2 WHERE id = $1",
            id,
            SyncIssue::Stopped.as_ref()
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
    async fn failed_setup(&self, id: Uuid) -> Result<()> {
        sqlx::query!(
            "UPDATE granola_sync_connections SET enabled = false, last_error = $2 WHERE id = $1",
            id,
            SyncIssue::SetupFailed.as_ref()
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
    async fn enqueue(&self, id: Uuid, event: Event) -> Result<()> {
        sqlx::query!(
            r#"INSERT INTO granola_sync_events (connection_id, event_id, note_id, event_type, occurred_at)
            SELECT id, $2, $3, $4, $5 FROM granola_sync_connections WHERE id = $1 AND enabled
            ON CONFLICT (connection_id, event_id) DO NOTHING"#,
            id, event.event_id, event.note_id.as_ref(), event.event_type.as_ref(), event.occurred_at
        ).execute(&self.pool).await?;
        Ok(())
    }
    async fn claim(&self) -> Result<Option<Job>> {
        let lease = macro_uuid::generate_uuid_v7();
        let row = sqlx::query!(
            r#"WITH candidate AS (
                SELECT e.connection_id, e.event_id FROM granola_sync_events e
                JOIN granola_sync_connections c ON c.id = e.connection_id
                WHERE e.completed_at IS NULL AND e.available_at <= now() AND c.enabled
                ORDER BY e.available_at LIMIT 1 FOR UPDATE OF e SKIP LOCKED
            )
            UPDATE granola_sync_events e SET lease_id = $1, attempts = e.attempts + 1,
                available_at = now() + interval '10 minutes'
            FROM candidate c WHERE e.connection_id = c.connection_id AND e.event_id = c.event_id
            RETURNING e.connection_id, e.event_id, e.note_id, e.event_type, e.occurred_at, e.attempts"#,
            lease
        ).fetch_optional(&self.pool).await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let Some(connection) = self.by_id(row.connection_id).await? else {
            return Ok(None);
        };
        Ok(Some(Job {
            connection,
            lease_id: lease,
            attempts: row.attempts,
            event: Event {
                event_id: row.event_id,
                note_id: NoteId(row.note_id),
                event_type: row.event_type.parse()?,
                occurred_at: row.occurred_at,
            },
        }))
    }
    async fn finish(&self, job: &Job, outcome: EventOutcome) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        let retry_seconds = 5_i32
            .saturating_mul(2_i32.saturating_pow(job.attempts.min(10) as u32))
            .min(3600);
        let (done, wait_seconds, keep_attempt) = match outcome {
            // A given-up event is completed too: it is never claimed again
            // and is deleted with the other deduplication records.
            EventOutcome::Synced | EventOutcome::GaveUp => (true, 0.0, false),
            EventOutcome::Retry => (false, f64::from(retry_seconds), false),
            EventOutcome::Throttled(wait) => (false, wait.as_secs_f64(), true),
        };
        let changed = sqlx::query!(
            r#"UPDATE granola_sync_events SET completed_at = CASE WHEN $4 THEN now() ELSE NULL END,
                available_at = now() + make_interval(secs => $5::double precision), lease_id = NULL,
                attempts = CASE WHEN $6 THEN attempts - 1 ELSE attempts END
            WHERE connection_id = $1 AND event_id = $2 AND lease_id = $3"#,
            job.connection.id,
            job.event.event_id,
            job.lease_id,
            done,
            wait_seconds,
            keep_attempt,
        )
        .execute(tx.as_mut())
        .await?
        .rows_affected();
        if changed == 1 {
            sqlx::query!(
                r#"UPDATE granola_sync_connections
                SET last_synced_at = CASE WHEN $2 THEN now() ELSE last_synced_at END,
                    last_error = CASE WHEN $2 THEN NULL ELSE $3 END
                WHERE id = $1 AND enabled"#,
                job.connection.id,
                outcome == EventOutcome::Synced,
                SyncIssue::MeetingSyncFailed.as_ref()
            )
            .execute(tx.as_mut())
            .await?;
        }
        // Keep deduplication records longer than Granola's four-day retry window.
        sqlx::query!("DELETE FROM granola_sync_events WHERE connection_id = $1 AND completed_at < now() - interval '7 days'", job.connection.id)
            .execute(tx.as_mut()).await?;
        tx.commit().await?;
        Ok(())
    }
    async fn claim_backfill(&self) -> Result<Option<BackfillJob>> {
        let lease = macro_uuid::generate_uuid_v7();
        let row = sqlx::query!(
            r#"WITH candidate AS (
                SELECT id FROM granola_sync_connections
                WHERE enabled AND backfill_completed_at IS NULL AND backfill_available_at <= now()
                ORDER BY backfill_available_at LIMIT 1 FOR UPDATE SKIP LOCKED
            )
            UPDATE granola_sync_connections c SET backfill_lease_id = $1,
                backfill_attempts = c.backfill_attempts + 1,
                backfill_available_at = now() + interval '10 minutes'
            FROM candidate WHERE c.id = candidate.id
            RETURNING c.id, c.backfill_cursor, c.backfill_attempts, c.backfill_handled,
                c.backfill_deferrals, c.backfill_note_failures, c.backfill_seen_cursors,
                c.backfill_listing_failures, c.backfill_restarted"#,
            lease
        )
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let Some(connection) = self.by_id(row.id).await? else {
            return Ok(None);
        };
        Ok(Some(BackfillJob {
            connection,
            cursor: row.backfill_cursor,
            lease_id: lease,
            attempts: row.backfill_attempts,
            handled: row.backfill_handled.into_iter().map(NoteId).collect(),
            deferrals: row.backfill_deferrals,
            note_failures: serde_json::from_value(row.backfill_note_failures)?,
            seen_cursors: row.backfill_seen_cursors,
            listing_failures: row.backfill_listing_failures,
            restarted: row.backfill_restarted,
        }))
    }
    async fn admits_backfill(&self, job: &BackfillJob) -> Result<bool> {
        let matched = sqlx::query_scalar!(
            r#"SELECT true AS "current!" FROM granola_sync_connections
             WHERE id = $1 AND enabled AND backfill_lease_id = $2"#,
            job.connection.id,
            job.lease_id
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(matched.is_some())
    }
    async fn save_backfill_failures(
        &self,
        job: &BackfillJob,
        failures: &BTreeMap<String, NoteFailure>,
    ) -> Result<()> {
        let changed = sqlx::query!(
            "UPDATE granola_sync_connections SET
                backfill_note_failures = $3
             WHERE id = $1 AND enabled AND backfill_lease_id = $2",
            job.connection.id,
            job.lease_id,
            serde_json::to_value(failures)?
        )
        .execute(&self.pool)
        .await?
        .rows_affected();
        require_backfill_lease(changed)
    }
    async fn mark_backfilled(&self, job: &BackfillJob, note: &NoteId) -> Result<()> {
        let changed = sqlx::query!(
            "UPDATE granola_sync_connections SET backfill_handled = array_append(backfill_handled, $3)
             WHERE id = $1 AND enabled AND backfill_lease_id = $2",
            job.connection.id,
            job.lease_id,
            note.as_ref()
        )
        .execute(&self.pool)
        .await?
        .rows_affected();
        require_backfill_lease(changed)
    }
    async fn finish_backfill(&self, job: &BackfillJob, step: BackfillStep) -> Result<()> {
        // A failed page waits 30 s, doubling per attempt, up to an hour. A
        // throttled page waits as long as Granola asked. A deferred one (the
        // user is not opted in) waits ten minutes, doubling per deferral in a
        // row, up to an hour, so an opt-in takes effect within the hour.
        // Neither of the last two spends the attempt.
        let mut finished = Finished::default();
        match step {
            BackfillStep::Next { cursor, skipped } => {
                finished.cursor_hash = Some(cursor_hash(&cursor));
                finished.next_cursor = Some(cursor);
                finished.page_over = true;
                finished.skipped = skipped;
            }
            BackfillStep::RestartListing => {
                finished.page_over = true;
                finished.restart = true;
            }
            BackfillStep::Done { skipped } => {
                finished.done = true;
                finished.page_over = true;
                finished.skipped = skipped;
            }
            BackfillStep::GaveUp(reason) => {
                finished.done = true;
                finished.page_over = true;
                finished.gave_up = Some(reason);
            }
            BackfillStep::Retry | BackfillStep::RetryListing => {
                finished.listing_failed = step == BackfillStep::RetryListing;
                let seconds = 30_i32
                    .saturating_mul(2_i32.saturating_pow(job.attempts.clamp(1, 8) as u32 - 1))
                    .min(3600);
                finished.wait_seconds = Some(f64::from(seconds));
            }
            BackfillStep::Throttled(wait) => {
                finished.wait_seconds = Some(wait.as_secs_f64());
                finished.keep_attempt = true;
            }
            BackfillStep::Deferred => {
                let seconds = 600_i64
                    .saturating_mul(2_i64.saturating_pow(job.deferrals.clamp(0, 10) as u32))
                    .min(3600);
                finished.wait_seconds = Some(seconds as f64);
                finished.keep_attempt = true;
                finished.deferred = true;
            }
        }
        let changed = sqlx::query!(
            r#"UPDATE granola_sync_connections SET
                backfill_cursor = CASE WHEN $7 AND NOT $4 THEN $3 ELSE backfill_cursor END,
                backfill_completed_at = CASE WHEN $4 THEN now() ELSE NULL END,
                backfill_attempts = CASE WHEN $6 THEN backfill_attempts - 1
                    WHEN $5::double precision IS NULL THEN 0 ELSE backfill_attempts END,
                backfill_available_at = now() + make_interval(secs => COALESCE($5::double precision, 0)),
                backfill_handled = CASE WHEN $7 THEN '{}' ELSE backfill_handled END,
                backfill_skipped = CASE WHEN jsonb_array_length($8::jsonb) = 0 THEN backfill_skipped
                    ELSE (
                        WITH combined AS MATERIALIZED (
                            SELECT backfill_skipped || $8::jsonb AS entries,
                                jsonb_array_length(backfill_skipped) + jsonb_array_length($8::jsonb) - $11 AS discard
                        )
                        SELECT COALESCE(jsonb_agg(entry ORDER BY position), '[]'::jsonb)
                        FROM combined
                        CROSS JOIN LATERAL jsonb_array_elements(entries)
                            WITH ORDINALITY AS kept(entry, position)
                        WHERE position > discard
                    )
                    END,
                backfill_gave_up = COALESCE($9, backfill_gave_up),
                backfill_deferrals = CASE WHEN $10 THEN backfill_deferrals + 1 ELSE 0 END,
                backfill_note_failures = CASE WHEN $7 THEN '{}' ELSE backfill_note_failures END,
                backfill_seen_cursors = CASE WHEN $4 OR $12 THEN '{}'
                    WHEN $13::bytea IS NOT NULL THEN array_append(backfill_seen_cursors, $13)
                    ELSE backfill_seen_cursors END,
                backfill_restarted = backfill_restarted OR $12,
                backfill_listing_failures = CASE WHEN $14 THEN backfill_listing_failures + 1
                    WHEN $6 THEN backfill_listing_failures ELSE 0 END,
                backfill_lease_id = NULL
            WHERE id = $1 AND enabled AND backfill_lease_id = $2"#,
            job.connection.id,
            job.lease_id,
            finished.next_cursor,
            finished.done,
            finished.wait_seconds,
            finished.keep_attempt,
            finished.page_over,
            serde_json::to_value(&finished.skipped)?,
            finished.gave_up.as_ref().map(|reason| reason.as_ref()),
            finished.deferred,
            BACKFILL_SKIPPED_KEPT,
            finished.restart,
            finished.cursor_hash,
            finished.listing_failed
        )
        .execute(&self.pool)
        .await?
        .rows_affected();
        require_backfill_lease(changed)
    }
}

fn require_backfill_lease(changed: u64) -> Result<()> {
    if changed != 1 {
        return Err(rootcause::report!(LostBackfillLease).into());
    }
    Ok(())
}

/// Skipped notes kept per connection; older entries drop off first.
pub(crate) const BACKFILL_SKIPPED_KEPT: i32 = 1000;

/// The columns one backfill outcome writes.
#[derive(Default)]
struct Finished {
    next_cursor: Option<String>,
    cursor_hash: Option<Vec<u8>>,
    restart: bool,
    listing_failed: bool,
    /// The backfill is over: completed or given up.
    done: bool,
    /// Wait before the next claim; `None` resets the attempts.
    wait_seconds: Option<f64>,
    keep_attempt: bool,
    /// The page moved on, so its handled notes are forgotten.
    page_over: bool,
    skipped: Vec<SkippedNote>,
    gave_up: Option<GiveUpReason>,
    deferred: bool,
}

#[cfg(test)]
mod test;
