//! Database adapter for private Gemini replay state.
//!
//! The table keeps its original `gemini_4` name; it holds state for every
//! Gemini model.

use agent_client_protocol::schema::v1::RequestId;
use agent_loop::{GeminiReplay, MAX_GEMINI_SESSION_REPLAY_BYTES};
use agent_session::domain::model::AgentSessionId;
use futures::TryStreamExt;
use model_owner::Owner;
use sqlx::PgPool;
use std::collections::HashMap;

use agent_inmem_core::gemini_replay::GeminiReplayStore;

#[cfg(test)]
mod test;

/// How long replay state lives. Gemini's prompt cache lasts minutes to
/// hours, so older state only restores signatures on a cold reload, which
/// Gemini accepts unsigned anyway.
const RETENTION_DAYS: i32 = 7;
/// Expired rows one save deletes. Each save removes more than it adds, so
/// the backlog drains without a separate job.
const PRUNE_BATCH: i64 = 64;

/// Binds the replay store to the runtime database.
pub struct PgGeminiReplayStore(pub PgPool);

#[async_trait::async_trait]
impl GeminiReplayStore for PgGeminiReplayStore {
    #[tracing::instrument(skip_all, err, fields(
        agent_session_id = %session,
        gemini.replay.session_pruned = tracing::field::Empty,
        gemini.replay.expired_pruned = tracing::field::Empty,
    ))]
    async fn save(
        &self,
        session: AgentSessionId,
        owner: &Owner,
        request: &RequestId,
        replay: &GeminiReplay,
    ) -> anyhow::Result<()> {
        let request_id = serde_json::to_string(request)?;
        let replay = serde_json::to_value(replay)?;
        let owner = owner
            .as_user()
            .ok_or_else(|| anyhow::anyhow!("Gemini replay requires a user-owned session"))?;
        let mut transaction = self
            .0
            .begin()
            .await
            .map_err(|_| anyhow::anyhow!("failed to persist private Gemini replay state"))?;
        // A retried prompt replaces its earlier state.
        let inserted = sqlx::query!(
            r#"
            INSERT INTO agent_session_gemini_4_replay (agent_session_id, request_id, replay)
            SELECT id, $2, $3 FROM agent_session WHERE id = $1 AND owner_id = $4
            ON CONFLICT (agent_session_id, request_id)
            DO UPDATE SET replay = EXCLUDED.replay, created_at = now()
            "#,
            session.as_uuid(),
            request_id,
            replay,
            owner.as_ref(),
        )
        .execute(&mut *transaction)
        .await
        .map_err(|_| anyhow::anyhow!("failed to persist private Gemini replay state"))?;
        anyhow::ensure!(
            inserted.rows_affected() == 1,
            "Gemini replay state has no matching session"
        );
        // Keep the newest rows within the session's hydration budget; a cold
        // reload would skip the rest.
        let session_pruned = sqlx::query!(
            r#"
            DELETE FROM agent_session_gemini_4_replay
            WHERE agent_session_id = $1 AND request_id IN (
                SELECT request_id FROM (
                    SELECT request_id, sum(octet_length(replay::text)) OVER (
                        ORDER BY created_at DESC, request_id DESC
                    ) AS newer_bytes
                    FROM agent_session_gemini_4_replay
                    WHERE agent_session_id = $1
                ) AS ranked
                WHERE newer_bytes > $2
            )
            "#,
            session.as_uuid(),
            i64::try_from(MAX_GEMINI_SESSION_REPLAY_BYTES).unwrap_or(i64::MAX),
        )
        .execute(&mut *transaction)
        .await
        .map_err(|_| anyhow::anyhow!("failed to bound private Gemini replay state"))?;
        transaction
            .commit()
            .await
            .map_err(|_| anyhow::anyhow!("failed to persist private Gemini replay state"))?;
        let span = tracing::Span::current();
        span.record(
            "gemini.replay.session_pruned",
            session_pruned.rows_affected(),
        );
        // Retention across all sessions, a batch at a time, outside the
        // turn's transaction so it never holds the session's rows.
        match sqlx::query!(
            r#"
            DELETE FROM agent_session_gemini_4_replay
            WHERE (agent_session_id, request_id) IN (
                SELECT agent_session_id, request_id FROM agent_session_gemini_4_replay
                WHERE created_at < now() - make_interval(days => $1)
                ORDER BY created_at
                LIMIT $2
                FOR UPDATE SKIP LOCKED
            )
            "#,
            RETENTION_DAYS,
            PRUNE_BATCH,
        )
        .execute(&self.0)
        .await
        {
            Ok(pruned) => {
                span.record("gemini.replay.expired_pruned", pruned.rows_affected());
            }
            // The next save tries again.
            Err(_) => tracing::warn!("Could not prune expired Gemini replay state"),
        }
        Ok(())
    }

    #[tracing::instrument(skip_all, err, fields(
        agent_session_id = %session,
        gemini.replay.loaded = tracing::field::Empty,
    ))]
    async fn load(
        &self,
        session: AgentSessionId,
        owner: &Owner,
        requests: &[RequestId],
    ) -> anyhow::Result<HashMap<RequestId, GeminiReplay>> {
        let Some(owner) = owner.as_user() else {
            return Ok(HashMap::new());
        };
        if requests.is_empty() {
            return Ok(HashMap::new());
        }
        let request_ids = requests
            .iter()
            .map(serde_json::to_string)
            .collect::<Result<Vec<_>, _>>()?;
        // Newest first, so the budget keeps the turns nearest the prompt.
        let mut rows = sqlx::query!(
            r#"
            SELECT request_id, replay FROM agent_session_gemini_4_replay
            WHERE agent_session_id = $1 AND request_id = ANY($2)
              AND created_at >= now() - make_interval(days => $4)
              AND EXISTS (SELECT 1 FROM agent_session WHERE id = $1 AND owner_id = $3)
            ORDER BY created_at DESC, request_id DESC
            "#,
            session.as_uuid(),
            &request_ids,
            owner.as_ref(),
            RETENTION_DAYS,
        )
        .fetch(&self.0);
        let mut replays = HashMap::new();
        let mut metadata_bytes = 0;
        while let Some(row) = rows
            .try_next()
            .await
            .map_err(|_| anyhow::anyhow!("failed to load private Gemini replay state"))?
        {
            metadata_bytes += serde_json::to_vec(&row.replay)?.len();
            if metadata_bytes > MAX_GEMINI_SESSION_REPLAY_BYTES {
                break;
            }
            // A row this version cannot read replays unsigned.
            let (Ok(request), Ok(replay)) = (
                serde_json::from_str(&row.request_id),
                serde_json::from_value(row.replay),
            ) else {
                continue;
            };
            replays.insert(request, replay);
        }
        tracing::Span::current().record("gemini.replay.loaded", replays.len());
        Ok(replays)
    }
}
