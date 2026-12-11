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
    models::{AccountManagerCredential, AccountManagerRequest, ResolvedApiKeyUser},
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
    scopes: Option<Vec<String>>,
}

impl TryFrom<ApiKeyUserRow> for ResolvedApiKeyUser {
    type Error = PgUserApiKeyAuthorizationRepoError;

    fn try_from(row: ApiKeyUserRow) -> Result<Self, Self::Error> {
        let macro_user_id = MacroUserIdStr::try_from(row.id)
            .map_err(|_| PgUserApiKeyAuthorizationRepoError::InvalidUserIdentity)?;
        let fusion_user_id = row
            .fusion_user_id
            .ok_or(PgUserApiKeyAuthorizationRepoError::InvalidUserIdentity)?
            .to_string();
        let account_manager = match (row.account_manager_grant_id, row.manager_user_id) {
            (Some(grant_id), Some(manager_user_id)) => Some(AccountManagerCredential {
                grant_id,
                manager_user_id: MacroUserIdStr::try_from(manager_user_id)
                    .map_err(|_| PgUserApiKeyAuthorizationRepoError::InvalidUserIdentity)?,
                // Names this build doesn't know are dropped: a rollback never
                // widens a grant.
                scopes: ScopeSet::from_names_lossy(row.scopes.unwrap_or_default()),
            }),
            _ => None,
        };

        Ok(Self {
            macro_user_id,
            fusion_user_id,
            organization_id: row.organization_id,
            account_manager,
        })
    }
}

impl UserApiKeyAuthorizationRepo for PgUserApiKeyAuthorizationRepo {
    type Err = PgUserApiKeyAuthorizationRepoError;

    async fn find_key_owner(&self, api_key: &str) -> Result<Option<ResolvedApiKeyUser>, Self::Err> {
        // A manager's credential stops at its absolute expiry and after 7 days
        // unused (`account_manager_core::models::IDLE_WINDOW`), counted from
        // the latest of its claim, last use and renewal. A claim written by
        // code from before expiry has no expiry: it gets the default 30 days
        // (`ACCESS_WINDOW`) from the claim, as the migration gave older ones.
        let key_hash = hash_user_api_key(api_key);
        let row = sqlx::query_as!(
            ApiKeyUserRow,
            r#"
            SELECT
                u.id AS "id!",
                u.macro_user_id AS "fusion_user_id?",
                u."organizationId" AS "organization_id?",
                NULL::uuid AS "account_manager_grant_id?",
                NULL::text AS "manager_user_id?",
                NULL::text[] AS "scopes?"
            FROM "UserApiKey" k
            JOIN "User" u ON u.id = k.user_id
            WHERE k.hash = $1
            UNION ALL
            SELECT
                u.id,
                u.macro_user_id,
                u."organizationId",
                g.id,
                g.manager_user_id,
                g.scopes
            FROM account_manager_grants g
            JOIN "User" u ON u.id = g.managed_user_id
            WHERE g.key_hash = $1
              AND g.status = 'active'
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
            "#,
            &key_hash[..],
        )
        .fetch_optional(&self.pool)
        .await?;

        row.map(ResolvedApiKeyUser::try_from).transpose()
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
