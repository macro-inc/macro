//! PostgreSQL user API key authorization facts.

mod request_writer;
#[cfg(test)]
mod test;

use account_manager_scope::ScopeSet;
use macro_user_id::user_id::MacroUserIdStr;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use thiserror::Error;

use macro_authorization_core::{
    models::{
        AccountManagerCredential, AccountManagerRequest, AccountManagerVia, ResolvedApiKeyUser,
    },
    ports::UserApiKeyAuthorizationRepo,
};

/// SHA-256 of a raw user API key's UTF-8 bytes.
///
/// Must stay identical to `user_api_key::hash_key` and `bearer_token::hash_token`.
fn hash_user_api_key(api_key: &str) -> [u8; 32] {
    Sha256::digest(api_key.as_bytes()).into()
}

/// PostgreSQL facts required by user API key authorization policy.
#[derive(Clone, Debug)]
pub struct PgUserApiKeyAuthorizationRepo {
    pool: PgPool,
    requests: request_writer::RequestWriter,
}

impl PgUserApiKeyAuthorizationRepo {
    /// Create a PostgreSQL user API key authorization repository.
    pub fn new(pool: PgPool) -> Self {
        Self {
            requests: request_writer::RequestWriter::new(pool.clone()),
            pool,
        }
    }
}

/// User API key authorizer backed by PostgreSQL.
pub type PgUserApiKeyAuthorizer =
    macro_authorization_core::user_api_key_authorizer::UserApiKeyAuthorizerService<
        PgUserApiKeyAuthorizationRepo,
    >;

/// PostgreSQL user API key authorization repository error.
#[derive(Debug, Error)]
pub enum PgUserApiKeyAuthorizationRepoError {
    /// A database operation failed.
    #[error("user api key authorization database operation failed")]
    Database(#[from] sqlx::Error),
    /// Persisted user data could not be represented as a Macro user identifier.
    #[error("invalid persisted user identity")]
    InvalidUserIdentity,
}

#[derive(Debug)]
struct ApiKeyUserRow {
    id: String,
    fusion_user_id: Option<uuid::Uuid>,
    organization_id: Option<i32>,
    account_manager_grant_id: Option<uuid::Uuid>,
    manager_user_id: Option<String>,
    delegated: bool,
    scopes: Option<Vec<String>>,
}

impl ApiKeyUserRow {
    /// The resolved user, with its grant (if any) presented as the branch of
    /// [`PgUserApiKeyAuthorizationRepo::find_owner`] that matched it.
    fn resolve(self) -> Result<ResolvedApiKeyUser, PgUserApiKeyAuthorizationRepoError> {
        let row = self;
        let macro_user_id = MacroUserIdStr::try_from(row.id)
            .map_err(|_| PgUserApiKeyAuthorizationRepoError::InvalidUserIdentity)?;
        let fusion_user_id = row
            .fusion_user_id
            .ok_or(PgUserApiKeyAuthorizationRepoError::InvalidUserIdentity)?
            .to_string();
        let via = if row.delegated {
            AccountManagerVia::Delegated
        } else {
            AccountManagerVia::LegacyKey
        };
        let account_manager = match (row.account_manager_grant_id, row.manager_user_id) {
            (Some(grant_id), Some(manager_user_id)) => Some(AccountManagerCredential {
                grant_id,
                manager_user_id: MacroUserIdStr::try_from(manager_user_id)
                    .map_err(|_| PgUserApiKeyAuthorizationRepoError::InvalidUserIdentity)?,
                via,
                // Names this build doesn't know are dropped: a rollback never
                // widens a grant.
                scopes: ScopeSet::from_names_lossy(row.scopes.unwrap_or_default()),
            }),
            _ => None,
        };

        Ok(ResolvedApiKeyUser {
            macro_user_id,
            fusion_user_id,
            organization_id: row.organization_id,
            account_manager,
        })
    }
}

impl PgUserApiKeyAuthorizationRepo {
    /// The one lookup behind both ways a user API key authenticates.
    ///
    /// Without `grant_id`: the key's own account, or the managed account of
    /// the grant whose legacy manager key it is. With `grant_id`: the managed
    /// account of that grant, when the key belongs to the grant's manager
    /// (any key of the agent account; a key of anyone else, the managed person
    /// included, finds nothing).
    ///
    /// Both grant branches only pick candidate grant ids; every condition a
    /// grant must meet to act sits once in the outer `WHERE`, so it holds for
    /// a legacy key and a delegated request alike: it is active, unexpired
    /// and used within 7 days (`account_manager_core::models::IDLE_WINDOW`,
    /// counted from the latest of claim, last use and renewal; a claim from
    /// before expiry gets `ACCESS_WINDOW` from the claim), the agent is a
    /// teammate on a team the person is on, no team of the person turned
    /// account managers off, and the single-account rules hold. Add new grant
    /// predicates there, never to one branch.
    async fn find_owner(
        &self,
        api_key: &str,
        grant_id: Option<uuid::Uuid>,
    ) -> Result<Option<ResolvedApiKeyUser>, PgUserApiKeyAuthorizationRepoError> {
        let key_hash = hash_user_api_key(api_key);
        let row = sqlx::query_as!(
            ApiKeyUserRow,
            r#"
            WITH candidate AS (
                SELECT g.id, false AS delegated
                FROM account_manager_grants g
                WHERE $2::uuid IS NULL
                  AND g.key_hash = $1
                UNION ALL
                SELECT g.id, true AS delegated
                FROM account_manager_grants g
                JOIN "UserApiKey" k ON k.user_id = g.manager_user_id
                WHERE g.id = $2
                  AND k.hash = $1
                  AND (k.expires_at IS NULL OR k.expires_at > now())
            )
            SELECT
                u.id AS "id!",
                u.macro_user_id AS "fusion_user_id?",
                u."organizationId" AS "organization_id?",
                NULL::uuid AS "account_manager_grant_id?",
                NULL::text AS "manager_user_id?",
                false AS "delegated!",
                NULL::text[] AS "scopes?"
            FROM "UserApiKey" k
            JOIN "User" u ON u.id = k.user_id
            WHERE $2::uuid IS NULL
              AND k.hash = $1
              AND (k.expires_at IS NULL OR k.expires_at > now())
            UNION ALL
            SELECT
                u.id,
                u.macro_user_id,
                u."organizationId",
                g.id,
                g.manager_user_id,
                c.delegated,
                g.scopes
            FROM candidate c
            JOIN account_manager_grants g ON g.id = c.id
            JOIN "User" u ON u.id = g.managed_user_id
            WHERE g.status = 'active'
              AND COALESCE(g.access_expires_at, g.claimed_at + interval '30 days') > now()
              AND GREATEST(g.claimed_at, g.last_used_at, g.renewed_at)
                  > now() - interval '7 days'
              -- A manager works only while it is an agent teammate on a team
              -- the person is on: leaving the team stops the credential.
              AND EXISTS (
                  SELECT 1
                  FROM team_agents ta
                  JOIN team_user agent_member
                    ON agent_member.user_id = ta.user_id
                   AND agent_member.team_id = ta.team_id
                  JOIN team_user person_member
                    ON person_member.user_id = g.managed_user_id
                   AND person_member.team_id = ta.team_id
                  WHERE ta.user_id = g.manager_user_id
              )
              -- A team that turned account managers off stops its members'
              -- grants at once, even one claimed before they joined.
              AND NOT EXISTS (
                  SELECT 1
                  FROM team_user tu
                  JOIN team t ON t.id = tu.team_id
                  WHERE tu.user_id = g.managed_user_id
                    AND NOT t.account_managers_enabled
              )
              -- Single-account managers (account_manager's migration
              -- `account_manager_single_account`; the database refuses grants
              -- that break these, so this only fails closed): such a
              -- manager acts for one account only, and an agent's own
              -- account is managed only with multiple account management on.
              AND NOT EXISTS (
                  SELECT 1
                  FROM team_agents managed_agent
                  WHERE managed_agent.user_id = g.managed_user_id
                    AND NOT managed_agent.multiple_account_management
              )
              AND (
                  EXISTS (
                      SELECT 1
                      FROM team_agents manager_agent
                      WHERE manager_agent.user_id = g.manager_user_id
                        AND manager_agent.multiple_account_management
                  )
                  OR NOT EXISTS (
                      SELECT 1
                      FROM account_manager_grants other
                      WHERE other.manager_user_id = g.manager_user_id
                        AND other.managed_user_id <> g.managed_user_id
                        AND other.status = 'active'
                  )
              )
            "#,
            &key_hash[..],
            grant_id,
        )
        .fetch_optional(&self.pool)
        .await?;

        row.map(ApiKeyUserRow::resolve).transpose()
    }
}

impl UserApiKeyAuthorizationRepo for PgUserApiKeyAuthorizationRepo {
    type Err = PgUserApiKeyAuthorizationRepoError;

    async fn find_key_owner(&self, api_key: &str) -> Result<Option<ResolvedApiKeyUser>, Self::Err> {
        self.find_owner(api_key, None).await
    }

    async fn find_delegated_owner(
        &self,
        api_key: &str,
        grant_id: uuid::Uuid,
    ) -> Result<Option<ResolvedApiKeyUser>, Self::Err> {
        self.find_owner(api_key, Some(grant_id)).await
    }

    async fn mark_account_manager_grant_used(&self, grant_id: uuid::Uuid) -> Result<(), Self::Err> {
        // Throttled, and skips a row another request is updating, so a busy
        // credential never queues its requests on the row lock. The row lock
        // also means exactly one request sees `last_used_at` still unset: that
        // one records the grant's `firstUsed` event, which tells the managed
        // person once (`account_manager`'s notices).
        sqlx::query!(
            r#"
            WITH target AS (
                SELECT id, last_used_at
                FROM account_manager_grants
                WHERE id = $1
                  AND (last_used_at IS NULL OR last_used_at < now() - interval '1 minute')
                FOR UPDATE SKIP LOCKED
            ),
            touched AS (
                UPDATE account_manager_grants g
                SET last_used_at = now()
                FROM target
                WHERE g.id = target.id
                RETURNING g.id, g.managed_user_id, g.manager_user_id,
                    target.last_used_at IS NULL AS first_use
            )
            INSERT INTO account_manager_grant_events
                (grant_id, kind, managed_account_id, manager_account_id, actor_account_id,
                 actor_credential)
            SELECT t.id, 'firstUsed', managed.macro_user_id, manager.macro_user_id,
                manager.macro_user_id, 'account_manager'
            FROM touched t
            JOIN "User" managed ON managed.id = t.managed_user_id
            JOIN "User" manager ON manager.id = t.manager_user_id
            WHERE t.first_use
            "#,
            grant_id,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    fn record_account_manager_request(&self, request: AccountManagerRequest) {
        self.requests.record(request);
    }
}
