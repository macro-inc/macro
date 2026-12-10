//! The Postgres [`PolicyStore`] over the `agent_permission_*` tables.
//!
//! Every query filters on the person's `user_id`; a policy's ownership is
//! also a composite foreign key from `agent_permission_agent_policy`, so an
//! agent can't point at someone else's policy. A policy's entries are bounded
//! by the catalog (the service refuses targets it doesn't know), so reading a
//! whole policy is bounded too.

#[cfg(test)]
mod test;

use std::str::FromStr;

use agent_session_id::AgentSessionId;
use bot_id::BotId;
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use sqlx::{PgPool, Postgres, Transaction};

use agent_permissions_core::model::{
    EntryWrite, MethodKey, PermissionState, PolicyEntry, PolicyId, SessionEntry, SetBy, Target,
    TargetType,
};
use agent_permissions_core::ports::{
    PolicyAgent, PolicyStore, ResolutionInputs, StoredAgentPolicy, WriteOutcome,
};

/// The store.
#[derive(Clone)]
pub struct PgPolicyStore {
    pool: PgPool,
}

impl PgPolicyStore {
    /// Build the store over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// Why a store call failed.
#[derive(Debug, thiserror::Error)]
pub enum PgPolicyStoreError {
    /// The database failed.
    #[error("agent permissions database error")]
    Database(#[from] sqlx::Error),
    /// A stored row doesn't parse.
    #[error("stored agent permission row is invalid: {0}")]
    InvalidRow(String),
}

type StoreResult<T> = Result<T, PgPolicyStoreError>;

fn invalid(what: &str, value: &str) -> PgPolicyStoreError {
    PgPolicyStoreError::InvalidRow(format!("{what} {value:?}"))
}

fn parse_state(value: &str) -> StoreResult<PermissionState> {
    PermissionState::from_str(value).map_err(|_| invalid("state", value))
}

fn parse_set_by(value: &str) -> StoreResult<SetBy> {
    SetBy::from_str(value).map_err(|_| invalid("set_by", value))
}

fn parse_target(target_type: &str, key: &str) -> StoreResult<Target> {
    let target_type =
        TargetType::from_str(target_type).map_err(|_| invalid("target_type", target_type))?;
    Target::from_stored(target_type, key).ok_or_else(|| invalid("target", key))
}

fn parse_entry(
    target_type: &str,
    target: &str,
    state: &str,
    set_by: &str,
    updated_at: DateTime<Utc>,
) -> StoreResult<PolicyEntry> {
    Ok(PolicyEntry {
        target: parse_target(target_type, target)?,
        state: parse_state(state)?,
        set_by: parse_set_by(set_by)?,
        updated_at,
    })
}

/// The policy's entries, ordered by target type and key.
async fn entries_of(
    tx: &mut Transaction<'_, Postgres>,
    policy: Uuid,
) -> StoreResult<Vec<PolicyEntry>> {
    let rows = sqlx::query!(
        r#"
        SELECT target_type, target, state, set_by, updated_at
        FROM agent_permission_policy_entry
        WHERE policy_id = $1
        ORDER BY target_type, target
        "#,
        policy,
    )
    .fetch_all(&mut **tx)
    .await?;

    rows.iter()
        .map(|row| {
            parse_entry(
                &row.target_type,
                &row.target,
                &row.state,
                &row.set_by,
                row.updated_at,
            )
        })
        .collect()
}

/// The agent's policy, locking the agent's row.
async fn agent_policy_id(
    tx: &mut Transaction<'_, Postgres>,
    user: &str,
    agent: Uuid,
) -> StoreResult<Option<Uuid>> {
    Ok(sqlx::query_scalar!(
        r#"
        SELECT policy_id
        FROM agent_permission_agent_policy
        WHERE user_id = $1 AND agent_id = $2
        FOR UPDATE
        "#,
        user,
        agent,
    )
    .fetch_optional(&mut **tx)
    .await?)
}

/// Create an empty policy and point the agent at it, unless the agent got a
/// row meanwhile. Returns the new policy, or `None` when the agent already
/// had one (the caller rolls back, leaving no orphan).
async fn create_agent_policy(
    tx: &mut Transaction<'_, Postgres>,
    user: &str,
    agent: Uuid,
) -> StoreResult<Option<Uuid>> {
    let policy = PolicyId::generate().0;
    sqlx::query!(
        "INSERT INTO agent_permission_policy (id, user_id) VALUES ($1, $2)",
        policy,
        user,
    )
    .execute(&mut **tx)
    .await?;

    Ok(sqlx::query_scalar!(
        r#"
        INSERT INTO agent_permission_agent_policy (user_id, agent_id, policy_id)
        VALUES ($1, $2, $3)
        ON CONFLICT (user_id, agent_id) DO NOTHING
        RETURNING policy_id
        "#,
        user,
        agent,
        policy,
    )
    .fetch_optional(&mut **tx)
    .await?)
}

/// Lock the person's policy against other writes; `false` when they have no
/// such policy.
async fn lock_policy(
    tx: &mut Transaction<'_, Postgres>,
    user: &str,
    policy: Uuid,
) -> StoreResult<bool> {
    let found = sqlx::query_scalar!(
        r#"
        SELECT id
        FROM agent_permission_policy
        WHERE id = $1 AND user_id = $2
        FOR UPDATE
        "#,
        policy,
        user,
    )
    .fetch_optional(&mut **tx)
    .await?;
    Ok(found.is_some())
}

/// Whether an agent other than `agent` is on `policy`.
async fn shared_with_others(
    tx: &mut Transaction<'_, Postgres>,
    policy: Uuid,
    agent: Option<Uuid>,
) -> StoreResult<bool> {
    let shared = sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1
            FROM agent_permission_agent_policy
            WHERE policy_id = $1 AND agent_id IS DISTINCT FROM $2
        ) AS "shared!"
        "#,
        policy,
        agent,
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(shared)
}

/// The target types and keys of `targets`, as parallel arrays for `unnest`.
fn target_columns<'a>(targets: impl Iterator<Item = &'a Target>) -> (Vec<String>, Vec<String>) {
    targets
        .map(|target| {
            let target_type: &'static str = target.target_type().into();
            (target_type.to_owned(), target.key())
        })
        .unzip()
}

impl PolicyStore for PgPolicyStore {
    type Err = PgPolicyStoreError;

    #[tracing::instrument(err, skip_all, fields(agent = %agent, session = ?session.map(|s| s.as_uuid()), methods = methods.len()))]
    async fn resolution_inputs(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        session: Option<AgentSessionId>,
        methods: &[MethodKey],
    ) -> StoreResult<ResolutionInputs> {
        let methods: Vec<String> = methods.iter().map(|m| m.as_str().to_owned()).collect();

        // One statement, so the policy and session entries are one snapshot.
        let rows = sqlx::query!(
            r#"
            SELECT
                false AS "from_session!",
                e.target_type AS "target_type!",
                e.target AS "target!",
                e.state AS "state!",
                e.set_by AS "set_by!",
                e.updated_at AS "updated_at!"
            FROM agent_permission_agent_policy a
            JOIN agent_permission_policy_entry e ON e.policy_id = a.policy_id
            WHERE a.user_id = $1 AND a.agent_id = $2
            UNION ALL
            SELECT true, 'method', s.method, s.state, s.set_by, s.updated_at
            FROM agent_permission_session_entry s
            WHERE s.session_id = $3 AND s.user_id = $1 AND s.method = ANY($4)
            "#,
            user.as_ref(),
            agent.as_uuid(),
            session.map(|session| session.as_uuid()),
            &methods,
        )
        .fetch_all(&self.pool)
        .await?;

        let mut inputs = ResolutionInputs::default();
        for row in rows {
            if row.from_session {
                inputs.session.push(SessionEntry {
                    method: MethodKey::parse(&row.target)
                        .map_err(|_| invalid("session method", &row.target))?,
                    state: parse_state(&row.state)?,
                });
            } else {
                inputs.policy.push(parse_entry(
                    &row.target_type,
                    &row.target,
                    &row.state,
                    &row.set_by,
                    row.updated_at,
                )?);
            }
        }
        Ok(inputs)
    }

    #[tracing::instrument(err, skip_all, fields(agent = %agent))]
    async fn ensure_agent_policy(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> StoreResult<PolicyId> {
        let user = user.as_ref();
        let agent = agent.as_uuid();

        let mut tx = self.pool.begin().await?;
        if let Some(policy) = agent_policy_id(&mut tx, user, agent).await? {
            tx.commit().await?;
            return Ok(PolicyId(policy));
        }

        if let Some(policy) = create_agent_policy(&mut tx, user, agent).await? {
            tx.commit().await?;
            return Ok(PolicyId(policy));
        }

        // A concurrent call made the agent's row first: drop the policy made
        // here and use that one.
        tx.rollback().await?;
        let policy = sqlx::query_scalar!(
            r#"
            SELECT policy_id
            FROM agent_permission_agent_policy
            WHERE user_id = $1 AND agent_id = $2
            "#,
            user,
            agent,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(PolicyId(policy))
    }

    #[tracing::instrument(err, skip_all, fields(agent = %agent))]
    async fn agent_policy(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> StoreResult<Option<StoredAgentPolicy>> {
        let user = user.as_ref();

        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;

        let policy = sqlx::query_scalar!(
            r#"
            SELECT policy_id
            FROM agent_permission_agent_policy
            WHERE user_id = $1 AND agent_id = $2
            "#,
            user,
            agent.as_uuid(),
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(policy) = policy else {
            tx.commit().await?;
            return Ok(None);
        };

        let entries = entries_of(&mut tx, policy).await?;
        let agents = sqlx::query!(
            r#"
            SELECT agent_id, updated_at
            FROM agent_permission_agent_policy
            WHERE policy_id = $1 AND user_id = $2
            ORDER BY updated_at, agent_id
            "#,
            policy,
            user,
        )
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|row| PolicyAgent {
            agent: BotId::new_from_uuid(row.agent_id),
            since: row.updated_at,
        })
        .collect();
        tx.commit().await?;

        Ok(Some(StoredAgentPolicy {
            policy_id: PolicyId(policy),
            entries,
            agents,
        }))
    }

    #[tracing::instrument(err, skip_all, fields(policy = %policy, set_by = ?set_by))]
    async fn write_entries<Plan>(
        &self,
        user: &MacroUserIdStr<'static>,
        policy: PolicyId,
        set_by: SetBy,
        plan: Plan,
    ) -> StoreResult<WriteOutcome>
    where
        Plan: FnOnce(
                &[PolicyEntry],
            )
                -> Result<Vec<EntryWrite>, agent_permissions_core::model::PermissionError>
            + Send,
    {
        let user = user.as_ref();
        let policy = policy.0;

        let mut tx = self.pool.begin().await?;
        if !lock_policy(&mut tx, user, policy).await? {
            tx.rollback().await?;
            return Ok(WriteOutcome::NotFound);
        }

        let before = entries_of(&mut tx, policy).await?;
        let writes = match plan(&before) {
            Ok(writes) => writes,
            Err(error) => {
                tx.rollback().await?;
                return Ok(WriteOutcome::Refused(error));
            }
        };

        let mut set_targets = Vec::new();
        let mut set_states = Vec::new();
        let mut clear_targets = Vec::new();
        for write in &writes {
            match write {
                EntryWrite::Set { target, state } => {
                    set_targets.push(target);
                    let state: &'static str = state.into();
                    set_states.push(state.to_owned());
                }
                EntryWrite::Clear(target) => clear_targets.push(target),
            }
        }

        if !set_targets.is_empty() {
            let (types, keys) = target_columns(set_targets.into_iter());
            let set_by: &'static str = set_by.into();
            sqlx::query!(
                r#"
                INSERT INTO agent_permission_policy_entry
                    (policy_id, target_type, target, state, set_by)
                SELECT $1, t.target_type, t.target, t.state, $5
                FROM unnest($2::text[], $3::text[], $4::text[]) AS t(target_type, target, state)
                ON CONFLICT (policy_id, target_type, target) DO UPDATE
                SET state = excluded.state, set_by = excluded.set_by, updated_at = now()
                "#,
                policy,
                &types,
                &keys,
                &set_states,
                set_by,
            )
            .execute(&mut *tx)
            .await?;
        }

        if !clear_targets.is_empty() {
            let (types, keys) = target_columns(clear_targets.into_iter());
            sqlx::query!(
                r#"
                DELETE FROM agent_permission_policy_entry e
                USING unnest($2::text[], $3::text[]) AS t(target_type, target)
                WHERE e.policy_id = $1
                  AND e.target_type = t.target_type
                  AND e.target = t.target
                "#,
                policy,
                &types,
                &keys,
            )
            .execute(&mut *tx)
            .await?;
        }

        let after = entries_of(&mut tx, policy).await?;
        tx.commit().await?;
        Ok(WriteOutcome::Written(after))
    }

    #[tracing::instrument(err, skip_all, fields(session = %session.as_uuid(), methods = methods.len()))]
    async fn set_session_entries(
        &self,
        user: &MacroUserIdStr<'static>,
        session: AgentSessionId,
        methods: &[MethodKey],
        state: PermissionState,
        set_by: SetBy,
    ) -> StoreResult<()> {
        let methods: Vec<String> = methods.iter().map(|m| m.as_str().to_owned()).collect();
        let state: &'static str = state.into();
        let set_by: &'static str = set_by.into();

        sqlx::query!(
            r#"
            INSERT INTO agent_permission_session_entry
                (session_id, user_id, method, state, set_by)
            SELECT $1, $2, m.method, $4, $5
            FROM unnest($3::text[]) AS m(method)
            ON CONFLICT (session_id, user_id, method) DO UPDATE
            SET state = excluded.state, set_by = excluded.set_by, updated_at = now()
            "#,
            session.as_uuid(),
            user.as_ref(),
            &methods,
            state,
            set_by,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(err, skip_all, fields(agent = %agent, policy = %policy))]
    async fn point_agent(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        policy: PolicyId,
    ) -> StoreResult<()> {
        let user = user.as_ref();
        let agent = agent.as_uuid();
        let policy = policy.0;

        let mut tx = self.pool.begin().await?;
        let previous = agent_policy_id(&mut tx, user, agent).await?;

        // Repointing at the same policy keeps the row's age, which decides
        // who follows whom.
        sqlx::query!(
            r#"
            INSERT INTO agent_permission_agent_policy (user_id, agent_id, policy_id)
            VALUES ($1, $2, $3)
            ON CONFLICT (user_id, agent_id) DO UPDATE
            SET policy_id = excluded.policy_id, updated_at = now()
            WHERE agent_permission_agent_policy.policy_id <> excluded.policy_id
            "#,
            user,
            agent,
            policy,
        )
        .execute(&mut *tx)
        .await?;

        // Delete the policy the agent left if nobody uses it any more. The
        // lock makes a concurrent repoint onto it wait (its foreign key check
        // locks the policy row), so the check below sees it.
        if let Some(previous) = previous.filter(|previous| *previous != policy)
            && lock_policy(&mut tx, user, previous).await?
            && !shared_with_others(&mut tx, previous, None).await?
        {
            sqlx::query!(
                "DELETE FROM agent_permission_policy WHERE id = $1 AND user_id = $2",
                previous,
                user,
            )
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;
        Ok(())
    }

    #[tracing::instrument(err, skip_all, fields(agent = %bot))]
    async fn detach_agent(
        &self,
        user_id: &MacroUserIdStr<'static>,
        bot: BotId,
    ) -> StoreResult<PolicyId> {
        let user = user_id.as_ref();
        let agent = bot.as_uuid();

        let mut tx = self.pool.begin().await?;
        let Some(current) = agent_policy_id(&mut tx, user, agent).await? else {
            // No policy yet: a new empty one is its own.
            tx.rollback().await?;
            return self.ensure_agent_policy(user_id, bot).await;
        };

        // Lock the policy so an edit lands wholly before or after the copy.
        if !lock_policy(&mut tx, user, current).await?
            || !shared_with_others(&mut tx, current, Some(agent)).await?
        {
            tx.commit().await?;
            return Ok(PolicyId(current));
        }

        let copy = PolicyId::generate().0;
        sqlx::query!(
            "INSERT INTO agent_permission_policy (id, user_id) VALUES ($1, $2)",
            copy,
            user,
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            r#"
            INSERT INTO agent_permission_policy_entry
                (policy_id, target_type, target, state, set_by, updated_at)
            SELECT $2, target_type, target, state, set_by, updated_at
            FROM agent_permission_policy_entry
            WHERE policy_id = $1
            "#,
            current,
            copy,
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            r#"
            UPDATE agent_permission_agent_policy
            SET policy_id = $3, updated_at = now()
            WHERE user_id = $1 AND agent_id = $2
            "#,
            user,
            agent,
            copy,
        )
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(PolicyId(copy))
    }
}
