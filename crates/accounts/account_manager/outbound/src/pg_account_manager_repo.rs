//! PostgreSQL repository for `account_manager_grants`.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

use account_manager_core::models::{
    ACCESS_WINDOW, AccountManagerDecision, AccountManagerGrant, AccountManagerGrantStatus,
    AccountManagerProfile, AccountManagerRole, RequestLoad,
};
use account_manager_core::ports::{AccountManagerRepo, OpenedRequest};

/// Errors from the Postgres repository.
#[derive(Debug, thiserror::Error)]
pub enum PgAccountManagerRepoError {
    /// A database operation failed.
    #[error("account manager database operation failed")]
    Database(#[from] sqlx::Error),
    /// A stored row can't be represented in the domain.
    #[error("invalid stored account manager grant")]
    InvalidRow,
}

/// Postgres-backed grant storage.
#[derive(Debug, Clone)]
pub struct PgAccountManagerRepo {
    pool: PgPool,
}

impl PgAccountManagerRepo {
    /// Create a repository over the MacroDB pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

struct GrantRow {
    id: Uuid,
    managed_user_id: String,
    manager_user_id: String,
    requested_by: String,
    status: String,
    expires_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    claimed_at: Option<DateTime<Utc>>,
    last_used_at: Option<DateTime<Utc>>,
    approved_at: Option<DateTime<Utc>>,
    access_expires_at: Option<DateTime<Utc>>,
    renewed_at: Option<DateTime<Utc>>,
}

impl TryFrom<GrantRow> for AccountManagerGrant {
    type Error = PgAccountManagerRepoError;

    fn try_from(row: GrantRow) -> Result<Self, Self::Error> {
        let invalid = |_| PgAccountManagerRepoError::InvalidRow;
        let status = row
            .status
            .parse::<AccountManagerGrantStatus>()
            .map_err(invalid)?;
        // `expires_at` holds a request's or approval's window; active access
        // keeps its own deadline in `access_expires_at`, defaulting to
        // `ACCESS_WINDOW` from the claim like `find_key_owner` does, for a
        // claim written by code from before expiry.
        let expires_at = match status {
            AccountManagerGrantStatus::Active => row
                .access_expires_at
                .or_else(|| row.claimed_at.map(|claimed| claimed + ACCESS_WINDOW)),
            _ => row.expires_at,
        };

        let mut grant = Self {
            id: row.id,
            managed_user_id: MacroUserIdStr::try_from(row.managed_user_id)
                .map_err(|_| PgAccountManagerRepoError::InvalidRow)?,
            manager_user_id: MacroUserIdStr::try_from(row.manager_user_id)
                .map_err(|_| PgAccountManagerRepoError::InvalidRow)?,
            requested_by: row
                .requested_by
                .parse::<AccountManagerRole>()
                .map_err(invalid)?,
            status,
            expires_at,
            idle_expires_at: None,
            created_at: row.created_at,
            approved_at: row.approved_at,
            renewed_at: row.renewed_at,
            claimed_at: row.claimed_at,
            last_used_at: row.last_used_at,
            manager_profile: None,
        };
        grant.idle_expires_at = grant.idle_deadline();
        Ok(grant)
    }
}

fn grant(row: Option<GrantRow>) -> Result<Option<AccountManagerGrant>, PgAccountManagerRepoError> {
    row.map(AccountManagerGrant::try_from).transpose()
}

impl AccountManagerRepo for PgAccountManagerRepo {
    type Err = PgAccountManagerRepoError;

    async fn is_agent(&self, user: &MacroUserIdStr<'_>) -> Result<Option<bool>, Self::Err> {
        let is_agent = sqlx::query_scalar!(
            r#"SELECT "isAgent" FROM "User" WHERE id = $1"#,
            user.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;

        Ok(is_agent)
    }

    async fn request_load(
        &self,
        requester: &MacroUserIdStr<'_>,
        target: &MacroUserIdStr<'_>,
        since: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<RequestLoad, Self::Err> {
        // Each count reads one account's rows through its user id index.
        let load = sqlx::query!(
            r#"
            SELECT
                (
                    SELECT count(*)
                    FROM account_manager_grants
                    WHERE ((managed_user_id = $1 AND requested_by = 'managed')
                        OR (manager_user_id = $1 AND requested_by = 'manager'))
                      AND created_at > $3
                ) AS "recent_by_requester!",
                (
                    SELECT count(*)
                    FROM account_manager_grants
                    WHERE ((managed_user_id = $2 AND requested_by = 'manager')
                        OR (manager_user_id = $2 AND requested_by = 'managed'))
                      AND status = 'pending'
                      AND expires_at > $4
                ) AS "pending_for_target!",
                EXISTS (
                    SELECT 1
                    FROM account_manager_grants
                    WHERE ((managed_user_id = $1 AND manager_user_id = $2)
                        OR (managed_user_id = $2 AND manager_user_id = $1))
                      AND status = 'pending'
                      AND expires_at > $4
                ) AS "pair_pending!"
            "#,
            requester.as_ref(),
            target.as_ref(),
            since,
            now,
        )
        .fetch_one(&self.pool)
        .await?;

        let count = |n: i64| u32::try_from(n).unwrap_or(u32::MAX);
        Ok(RequestLoad {
            recent_by_requester: count(load.recent_by_requester),
            pending_for_target: count(load.pending_for_target),
            pair_pending: load.pair_pending,
        })
    }

    async fn share_team(
        &self,
        manager: &MacroUserIdStr<'_>,
        managed: &MacroUserIdStr<'_>,
    ) -> Result<bool, Self::Err> {
        // Primary-key lookups only: the agent's team_agents row, then both
        // memberships of that team.
        let shared = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM team_agents ta
                JOIN team_user agent_member
                  ON agent_member.user_id = ta.user_id
                 AND agent_member.team_id = ta.team_id
                JOIN team_user person_member
                  ON person_member.user_id = $2
                 AND person_member.team_id = ta.team_id
                WHERE ta.user_id = $1
            ) AS "shared!"
            "#,
            manager.as_ref(),
            managed.as_ref(),
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(shared)
    }

    async fn manager_profile(
        &self,
        manager: &MacroUserIdStr<'_>,
    ) -> Result<Option<AccountManagerProfile>, Self::Err> {
        let row = sqlx::query!(
            r#"
            SELECT ta.team_id, t.name AS team_name, ta.created_by
            FROM team_agents ta
            JOIN team t ON t.id = ta.team_id
            WHERE ta.user_id = $1
            "#,
            manager.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;

        row.map(|row| {
            let created_by_user_id = row
                .created_by
                .map(MacroUserIdStr::try_from)
                .transpose()
                .map_err(|_| PgAccountManagerRepoError::InvalidRow)?;
            Ok(AccountManagerProfile {
                team_id: row.team_id,
                team_name: row.team_name,
                created_by_user_id,
            })
        })
        .transpose()
    }

    async fn open_request(
        &self,
        id: Uuid,
        managed: &MacroUserIdStr<'_>,
        manager: &MacroUserIdStr<'_>,
        requested_by: AccountManagerRole,
        expires_at: DateTime<Utc>,
    ) -> Result<OpenedRequest, Self::Err> {
        let mut tx = self.pool.begin().await?;

        sqlx::query!(
            r#"
            UPDATE account_manager_grants
            SET status = 'expired', expires_at = NULL
            WHERE managed_user_id = $1
              AND manager_user_id = $2
              AND status = 'pending'
              AND expires_at <= now()
            "#,
            managed.as_ref(),
            manager.as_ref(),
        )
        .execute(&mut *tx)
        .await?;

        let inserted = sqlx::query_as!(
            GrantRow,
            r#"
            INSERT INTO account_manager_grants
                (id, managed_user_id, manager_user_id, requested_by, status, expires_at)
            VALUES ($1, $2, $3, $4, 'pending', $5)
            ON CONFLICT (managed_user_id, manager_user_id) WHERE status = 'pending' DO NOTHING
            RETURNING id, managed_user_id, manager_user_id, requested_by, status, expires_at,
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at
            "#,
            id,
            managed.as_ref(),
            manager.as_ref(),
            requested_by.to_string(),
            expires_at,
        )
        .fetch_optional(&mut *tx)
        .await?;

        let (row, created) = match inserted {
            Some(row) => (row, true),
            None => {
                let existing = sqlx::query_as!(
                    GrantRow,
                    r#"
                    SELECT id, managed_user_id, manager_user_id, requested_by, status, expires_at,
                        created_at, claimed_at, last_used_at, approved_at, access_expires_at,
                        renewed_at
                    FROM account_manager_grants
                    WHERE managed_user_id = $1
                      AND manager_user_id = $2
                      AND status = 'pending'
                    "#,
                    managed.as_ref(),
                    manager.as_ref(),
                )
                .fetch_one(&mut *tx)
                .await?;
                (existing, false)
            }
        };

        tx.commit().await?;

        Ok(OpenedRequest {
            grant: row.try_into()?,
            created,
        })
    }

    async fn get(&self, id: Uuid) -> Result<Option<AccountManagerGrant>, Self::Err> {
        let row = sqlx::query_as!(
            GrantRow,
            r#"
            SELECT id, managed_user_id, manager_user_id, requested_by, status, expires_at,
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at
            FROM account_manager_grants
            WHERE id = $1
            "#,
            id,
        )
        .fetch_optional(&self.pool)
        .await?;

        grant(row)
    }

    async fn list_for_managed(
        &self,
        managed: &MacroUserIdStr<'_>,
    ) -> Result<Vec<AccountManagerGrant>, Self::Err> {
        let rows = sqlx::query_as!(
            GrantRow,
            r#"
            SELECT id, managed_user_id, manager_user_id, requested_by, status, expires_at,
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at
            FROM account_manager_grants
            WHERE managed_user_id = $1
              AND status IN ('approved', 'active')
            ORDER BY id DESC
            "#,
            managed.as_ref(),
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter()
            .map(AccountManagerGrant::try_from)
            .collect()
    }

    async fn latest_between(
        &self,
        user: &MacroUserIdStr<'_>,
        counterparty: &MacroUserIdStr<'_>,
    ) -> Result<Option<AccountManagerGrant>, Self::Err> {
        let row = sqlx::query_as!(
            GrantRow,
            r#"
            SELECT id, managed_user_id, manager_user_id, requested_by, status, expires_at,
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at
            FROM account_manager_grants
            WHERE (managed_user_id = $1 AND manager_user_id = $2)
               OR (managed_user_id = $2 AND manager_user_id = $1)
            ORDER BY created_at DESC, id DESC
            LIMIT 1
            "#,
            user.as_ref(),
            counterparty.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;

        grant(row)
    }

    async fn respond(
        &self,
        id: Uuid,
        decision: AccountManagerDecision,
        claim_expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<Option<AccountManagerGrant>, Self::Err> {
        let (status, expires_at) = match decision {
            AccountManagerDecision::Approve => {
                (AccountManagerGrantStatus::Approved, Some(claim_expires_at))
            }
            AccountManagerDecision::Decline => (AccountManagerGrantStatus::Declined, None),
        };
        let row = sqlx::query_as!(
            GrantRow,
            r#"
            UPDATE account_manager_grants
            SET status = $2,
                expires_at = $3,
                approved_at = CASE WHEN $2 = 'approved' THEN $4 END
            WHERE id = $1
              AND status = 'pending'
              AND expires_at > $4
            RETURNING id, managed_user_id, manager_user_id, requested_by, status, expires_at,
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at
            "#,
            id,
            status.to_string(),
            expires_at,
            now,
        )
        .fetch_optional(&self.pool)
        .await?;

        grant(row)
    }

    async fn claim(
        &self,
        id: Uuid,
        key_hash: &[u8; 32],
        access_expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<Option<AccountManagerGrant>, Self::Err> {
        let mut tx = self.pool.begin().await?;

        // Taking the row first means a concurrent claim waits, then finds it
        // no longer approved.
        let claimable = sqlx::query!(
            r#"
            SELECT managed_user_id, manager_user_id
            FROM account_manager_grants
            WHERE id = $1
              AND status = 'approved'
              AND expires_at > $2
            FOR UPDATE
            "#,
            id,
            now,
        )
        .fetch_optional(&mut *tx)
        .await?;

        let Some(pair) = claimable else {
            return Ok(None);
        };

        sqlx::query!(
            r#"
            UPDATE account_manager_grants
            SET status = 'revoked', key_hash = NULL
            WHERE managed_user_id = $1
              AND manager_user_id = $2
              AND status = 'active'
            "#,
            pair.managed_user_id,
            pair.manager_user_id,
        )
        .execute(&mut *tx)
        .await?;

        let row = sqlx::query_as!(
            GrantRow,
            r#"
            UPDATE account_manager_grants
            SET status = 'active',
                key_hash = $2,
                expires_at = NULL,
                claimed_at = $3,
                access_expires_at = $4
            WHERE id = $1
            RETURNING id, managed_user_id, manager_user_id, requested_by, status, expires_at,
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at
            "#,
            id,
            &key_hash[..],
            now,
            access_expires_at,
        )
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;

        grant(Some(row))
    }

    async fn renew(
        &self,
        id: Uuid,
        access_expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<Option<AccountManagerGrant>, Self::Err> {
        let row = sqlx::query_as!(
            GrantRow,
            r#"
            UPDATE account_manager_grants
            SET access_expires_at = $2, renewed_at = $3
            WHERE id = $1
              AND status = 'active'
            RETURNING id, managed_user_id, manager_user_id, requested_by, status, expires_at,
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at
            "#,
            id,
            access_expires_at,
            now,
        )
        .fetch_optional(&self.pool)
        .await?;

        grant(row)
    }

    async fn revoke(&self, id: Uuid) -> Result<Option<AccountManagerGrant>, Self::Err> {
        let row = sqlx::query_as!(
            GrantRow,
            r#"
            UPDATE account_manager_grants
            SET status = 'revoked', key_hash = NULL, expires_at = NULL
            WHERE id = $1
              AND status IN ('pending', 'approved', 'active')
            RETURNING id, managed_user_id, manager_user_id, requested_by, status, expires_at,
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at
            "#,
            id,
        )
        .fetch_optional(&self.pool)
        .await?;

        grant(row)
    }
}
