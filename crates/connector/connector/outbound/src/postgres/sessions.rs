//! `SessionRepo` on the `sessions` table. The flow state is sealed here, with
//! the session ID as associated data, so the table never holds it in plaintext
//! and a sealed state copied to another session doesn't open.
#![expect(
    clippy::disallowed_methods,
    reason = "runtime queries: the connector database isn't macrodb, so the workspace's \
              offline query cache can't check them; the contract suite runs each one"
)]

use std::sync::Arc;

use async_trait::async_trait;
use connector_core::model::{
    ConnectTarget, Error, FlowState, MacroUserId, Result, Scope, SessionId, SessionOutcome,
    StoredSession,
};
use connector_core::ports::outbound::SessionRepo;
use sqlx::PgPool;
use sqlx::types::Json;
use url::Url;

use super::{
    bound_secs, corrupt, db_error, db_limit, from_db_secs, session_tag, to_db_secs, user_from_db,
};
use crate::seal::Sealer;

/// Associated data for a session's sealed flow state.
pub(crate) fn state_aad(id: &SessionId) -> Vec<u8> {
    [b"connector/session-state/v1:".as_slice(), id.0.as_bytes()].concat()
}

/// Connect sessions in Postgres, with the flow state sealed by a [`Sealer`].
#[derive(Clone)]
pub struct PgSessionRepo {
    pool: PgPool,
    sealer: Arc<dyn Sealer>,
}

impl PgSessionRepo {
    /// A repo on the connector database (migrated with [`super::MIGRATOR`]).
    pub fn new(pool: PgPool, sealer: Arc<dyn Sealer>) -> Self {
        Self { pool, sealer }
    }

    async fn seal(&self, id: &SessionId, state: &FlowState) -> Result<Vec<u8>> {
        self.sealer.seal(&state_aad(id), &state.0).await
    }
}

#[derive(sqlx::FromRow)]
struct PendingRow {
    id: String,
    user_id: String,
    target: Json<ConnectTarget>,
    scopes: Vec<String>,
    callback_url: String,
    state: Vec<u8>,
    expires_at: i64,
}

#[async_trait]
impl SessionRepo for PgSessionRepo {
    #[tracing::instrument(name = "connector.sessions.create", skip_all, fields(session = %session_tag(&session.id)), err)]
    async fn create(&self, session: StoredSession) -> Result<()> {
        const OP: &str = "sessions.create";
        let outcome = match &session.outcome {
            SessionOutcome::Pending => None,
            done => Some(Json(done)),
        };
        let state = self.seal(&session.id, &session.state).await?;
        // A clash on `id` is a unique violation: refused, original kept.
        sqlx::query(
            "INSERT INTO sessions \
               (id, user_id, target, scopes, callback_url, state, expires_at, outcome) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(&session.id.0)
        .bind(session.user.as_ref())
        .bind(Json(&session.target))
        .bind(
            session
                .scopes
                .iter()
                .map(|s| s.0.as_str())
                .collect::<Vec<_>>(),
        )
        .bind(session.callback_url.as_str())
        .bind(state)
        .bind(to_db_secs(session.expires_at)?)
        .bind(outcome)
        .execute(&self.pool)
        .await
        .map_err(|e| db_error(OP, e))?;
        Ok(())
    }

    #[tracing::instrument(name = "connector.sessions.pending", skip_all, fields(session = %session_tag(id)))]
    async fn pending(&self, id: &SessionId) -> Result<StoredSession> {
        const OP: &str = "sessions.pending";
        let row: Option<PendingRow> = sqlx::query_as(
            "SELECT id, user_id, target, scopes, callback_url, state, expires_at \
             FROM sessions WHERE id = $1 AND outcome IS NULL",
        )
        .bind(&id.0)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| db_error(OP, e))?;
        let row = row.ok_or(Error::NotFound)?;
        let session_id = SessionId(row.id);
        let state = self
            .sealer
            .open(&state_aad(&session_id), &row.state)
            .await?;
        Ok(StoredSession {
            user: user_from_db(OP, row.user_id)?,
            target: row.target.0,
            scopes: row.scopes.into_iter().map(Scope).collect(),
            callback_url: Url::parse(&row.callback_url).map_err(|_| corrupt(OP, "callback_url"))?,
            state: FlowState(state),
            expires_at: from_db_secs(OP, row.expires_at)?,
            outcome: SessionOutcome::Pending,
            id: session_id,
        })
    }

    #[tracing::instrument(name = "connector.sessions.set_state", skip_all, fields(session = %session_tag(id)), err)]
    async fn set_state(&self, id: &SessionId, state: FlowState) -> Result<()> {
        const OP: &str = "sessions.set_state";
        let sealed = self.seal(id, &state).await?;
        let done = sqlx::query("UPDATE sessions SET state = $2 WHERE id = $1 AND outcome IS NULL")
            .bind(&id.0)
            .bind(sealed)
            .execute(&self.pool)
            .await
            .map_err(|e| db_error(OP, e))?;
        if done.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    /// One transaction holding the row lock from the read to the write, so a
    /// racing swap waits and then sees the winner's state. The stored state
    /// is sealed (a fresh nonce each time), so the comparison is on the
    /// opened state.
    #[tracing::instrument(name = "connector.sessions.swap_state", skip_all, fields(session = %session_tag(id), swapped = tracing::field::Empty), err)]
    async fn swap_state(
        &self,
        id: &SessionId,
        expected: &FlowState,
        new: FlowState,
    ) -> Result<bool> {
        const OP: &str = "sessions.swap_state";
        let sealed = self.seal(id, &new).await?;
        let mut tx = self.pool.begin().await.map_err(|e| db_error(OP, e))?;
        let current: Option<Vec<u8>> = sqlx::query_scalar(
            "SELECT state FROM sessions WHERE id = $1 AND outcome IS NULL FOR UPDATE",
        )
        .bind(&id.0)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| db_error(OP, e))?;
        let current = current.ok_or(Error::NotFound)?;
        let current = self.sealer.open(&state_aad(id), &current).await?;
        let swapped = current == expected.0;
        if swapped {
            sqlx::query("UPDATE sessions SET state = $2 WHERE id = $1")
                .bind(&id.0)
                .bind(sealed)
                .execute(&mut *tx)
                .await
                .map_err(|e| db_error(OP, e))?;
        }
        tx.commit().await.map_err(|e| db_error(OP, e))?;
        tracing::Span::current().record("swapped", swapped);
        Ok(swapped)
    }

    #[tracing::instrument(name = "connector.sessions.finish", skip_all, fields(session = %session_tag(id)))]
    async fn finish(&self, id: &SessionId, outcome: SessionOutcome) -> Result<()> {
        const OP: &str = "sessions.finish";
        if matches!(outcome, SessionOutcome::Pending) {
            return Err(Error::Invalid("a session can't finish as Pending".into()));
        }
        // One statement: concurrent finishes serialise on the row lock, and a
        // loser re-checks `outcome IS NULL` against the winner's row. The
        // flow state goes with it: nothing reads it once finished, and a
        // parked grant (a sealed credential) must not outlive the flow.
        let done = sqlx::query(
            "UPDATE sessions SET outcome = $2, finished_at = now(), state = ''::bytea \
             WHERE id = $1 AND outcome IS NULL",
        )
        .bind(&id.0)
        .bind(Json(&outcome))
        .execute(&self.pool)
        .await
        .map_err(|e| db_error(OP, e))?;
        if done.rows_affected() == 1 {
            return Ok(());
        }
        let exists: Option<i32> = sqlx::query_scalar("SELECT 1 FROM sessions WHERE id = $1")
            .bind(&id.0)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| db_error(OP, e))?;
        match exists {
            Some(_) => Err(Error::Invalid("the session has already finished".into())),
            None => Err(Error::NotFound),
        }
    }

    #[tracing::instrument(name = "connector.sessions.outcome", skip_all, fields(session = %session_tag(id)), err)]
    async fn outcome(&self, user: &MacroUserId, id: &SessionId) -> Result<SessionOutcome> {
        const OP: &str = "sessions.outcome";
        let row: Option<(Option<Json<SessionOutcome>>,)> =
            sqlx::query_as("SELECT outcome FROM sessions WHERE id = $1 AND user_id = $2")
                .bind(&id.0)
                .bind(user.as_ref())
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| db_error(OP, e))?;
        let (outcome,) = row.ok_or(Error::NotFound)?;
        Ok(outcome.map_or(SessionOutcome::Pending, |o| o.0))
    }

    #[tracing::instrument(name = "connector.sessions.overdue", skip_all, fields(now, limit, count = tracing::field::Empty), err)]
    async fn overdue(&self, now: u64, limit: usize) -> Result<Vec<SessionId>> {
        const OP: &str = "sessions.overdue";
        let ids: Vec<String> = sqlx::query_scalar(
            "SELECT id FROM sessions WHERE outcome IS NULL AND expires_at < $1 \
             ORDER BY expires_at, id LIMIT $2",
        )
        .bind(bound_secs(now))
        .bind(db_limit(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| db_error(OP, e))?;
        tracing::Span::current().record("count", ids.len());
        Ok(ids.into_iter().map(SessionId).collect())
    }
}
