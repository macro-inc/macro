//! PostgreSQL repository for `account_manager_grants`.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use account_manager_core::models::{
    ACCESS_WINDOW, AccountManagerActor, AccountManagerDecision, AccountManagerEventKind,
    AccountManagerGrant, AccountManagerGrantEvent, AccountManagerGrantStatus, AccountManagerNotice,
    AccountManagerNoticeKind, AccountManagerProfile, AccountManagerRequestRecord,
    AccountManagerRole, ActorCredential, AgentAccountManagement, HistoryCursor, RequestLoad,
    ScopeSet, SetAccountManagement, SettingAccess, SingleAccountRule, TeamAccountManagers,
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

/// How a grant becomes active: a pending request approved with its scopes
/// (recorded `approved`), or a legacy approval accepted with the scopes it
/// already has (recorded `claimed`).
enum Activation {
    Approval(ScopeSet),
    LegacyAccept,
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
    scopes: Vec<String>,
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
            // Drops names this build doesn't know, so a rollback never widens
            // a grant; the column's check keeps it from being empty.
            scopes: ScopeSet::from_names_lossy(&row.scopes),
            manager_profile: None,
        };
        grant.idle_expires_at = grant.idle_deadline();
        Ok(grant)
    }
}

/// Appends one event per grant in `grant_ids`, on the caller's transaction so
/// the history can't disagree with the grant. Accounts are recorded by their
/// opaque `"User".macro_user_id`, so the row outlives both accounts and holds
/// no email.
async fn record_events(
    conn: &mut PgConnection,
    grant_ids: &[Uuid],
    kind: AccountManagerEventKind,
    actor: Option<&AccountManagerActor<'_>>,
    related_grant_id: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    if grant_ids.is_empty() {
        return Ok(());
    }
    let credential = actor.map_or(ActorCredential::System, |actor| actor.credential);
    sqlx::query!(
        r#"
        INSERT INTO account_manager_grant_events
            (grant_id, kind, managed_account_id, manager_account_id, actor_account_id,
             actor_credential, related_grant_id)
        SELECT g.id, $2, managed.macro_user_id, manager.macro_user_id,
            (SELECT actor.macro_user_id FROM "User" actor WHERE actor.id = $3),
            $4, $5
        FROM account_manager_grants g
        JOIN "User" managed ON managed.id = g.managed_user_id
        JOIN "User" manager ON manager.id = g.manager_user_id
        WHERE g.id = ANY($1)
        "#,
        grant_ids,
        kind.to_string(),
        actor.map(|actor| actor.user_id.as_ref()),
        credential.to_string(),
        related_grant_id,
    )
    .execute(conn)
    .await?;

    Ok(())
}

/// Where a page starts when the caller passed no cursor: after everything.
fn page_start(before: Option<HistoryCursor>) -> HistoryCursor {
    before.unwrap_or(HistoryCursor {
        // 9999-12-31: later than any row, and well inside Postgres's range.
        occurred_at: DateTime::from_timestamp(253_402_300_799, 0)
            .unwrap_or(DateTime::<Utc>::MAX_UTC),
        id: i64::MAX,
    })
}

struct EventRow {
    id: i64,
    grant_id: Uuid,
    kind: String,
    manager_user_id: Option<String>,
    actor_role: Option<String>,
    actor_credential: String,
    related_grant_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
}

impl TryFrom<EventRow> for (HistoryCursor, AccountManagerGrantEvent) {
    type Error = PgAccountManagerRepoError;

    fn try_from(row: EventRow) -> Result<Self, Self::Error> {
        let invalid = |_| PgAccountManagerRepoError::InvalidRow;
        Ok((
            HistoryCursor {
                occurred_at: row.occurred_at,
                id: row.id,
            },
            AccountManagerGrantEvent {
                grant_id: row.grant_id,
                kind: row.kind.parse().map_err(invalid)?,
                manager_user_id: row
                    .manager_user_id
                    .map(MacroUserIdStr::try_from)
                    .transpose()
                    .map_err(|_| PgAccountManagerRepoError::InvalidRow)?,
                actor_role: row
                    .actor_role
                    .map(|role| role.parse::<AccountManagerRole>())
                    .transpose()
                    .map_err(invalid)?,
                actor_credential: row.actor_credential.parse().map_err(invalid)?,
                related_grant_id: row.related_grant_id,
                occurred_at: row.occurred_at,
            },
        ))
    }
}

struct RequestRow {
    id: i64,
    method: String,
    route: Option<String>,
    status_code: Option<i16>,
    occurred_at: DateTime<Utc>,
}

impl From<RequestRow> for (HistoryCursor, AccountManagerRequestRecord) {
    fn from(row: RequestRow) -> Self {
        (
            HistoryCursor {
                occurred_at: row.occurred_at,
                id: row.id,
            },
            AccountManagerRequestRecord {
                method: row.method,
                route: row.route,
                status_code: row.status_code.and_then(|code| u16::try_from(code).ok()),
                occurred_at: row.occurred_at,
            },
        )
    }
}

/// The most grants the team view lists.
const TEAM_GRANTS_LIMIT: i64 = 1000;

struct NoticeRow {
    id: i64,
    grant_id: Uuid,
    kind: String,
    managed_user_id: String,
    manager_user_id: String,
    first_name: Option<String>,
    last_name: Option<String>,
}

impl TryFrom<NoticeRow> for AccountManagerNotice {
    type Error = PgAccountManagerRepoError;

    fn try_from(row: NoticeRow) -> Result<Self, Self::Error> {
        let kind = match row
            .kind
            .parse::<AccountManagerEventKind>()
            .map_err(|_| PgAccountManagerRepoError::InvalidRow)?
        {
            AccountManagerEventKind::Approved => AccountManagerNoticeKind::Approved,
            AccountManagerEventKind::Claimed => AccountManagerNoticeKind::Claimed,
            AccountManagerEventKind::FirstUsed => AccountManagerNoticeKind::FirstUsed,
            _ => return Err(PgAccountManagerRepoError::InvalidRow),
        };
        let name = [row.first_name, row.last_name]
            .into_iter()
            .flatten()
            .map(|part| part.trim().to_owned())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        Ok(Self {
            event_id: row.id,
            grant_id: row.grant_id,
            kind,
            managed_user_id: MacroUserIdStr::try_from(row.managed_user_id)
                .map_err(|_| PgAccountManagerRepoError::InvalidRow)?,
            manager_user_id: MacroUserIdStr::try_from(row.manager_user_id)
                .map_err(|_| PgAccountManagerRepoError::InvalidRow)?,
            manager_name: (!name.is_empty()).then_some(name),
        })
    }
}

/// The constraint names the single-account triggers raise with (migration
/// `account_manager_single_account`).
const SINGLE_ACCOUNT: &str = "account_manager_single_account";
const MANAGED_SINGLE_ACCOUNT: &str = "account_manager_managed_single_account";
const MULTIPLE_IN_USE: &str = "account_manager_multiple_in_use";

/// What account management one agent teammate uses: its setting, the
/// accounts it has open grants on, and the open grants on its own account.
/// "Open" matches the triggers: active (lapsed or not) or pending/approved
/// and unexpired.
struct ManagementRow {
    user_id: String,
    multiple_account_management: bool,
    managed_accounts: i64,
    managers: i64,
}

impl TryFrom<ManagementRow> for AgentAccountManagement {
    type Error = PgAccountManagerRepoError;

    fn try_from(row: ManagementRow) -> Result<Self, Self::Error> {
        let count = |n: i64| u32::try_from(n).unwrap_or(u32::MAX);
        Ok(Self {
            agent_user_id: MacroUserIdStr::try_from(row.user_id)
                .map_err(|_| PgAccountManagerRepoError::InvalidRow)?,
            multiple_account_management: row.multiple_account_management,
            managed_accounts: count(row.managed_accounts),
            managers: count(row.managers),
        })
    }
}

/// Read one agent's account management on `conn`.
async fn read_management(
    conn: &mut PgConnection,
    agent: &str,
    now: DateTime<Utc>,
) -> Result<Option<ManagementRow>, sqlx::Error> {
    sqlx::query_as!(
        ManagementRow,
        r#"
        SELECT ta.user_id, ta.multiple_account_management,
            (
                SELECT count(DISTINCT g.managed_user_id)
                FROM account_manager_grants g
                WHERE g.manager_user_id = ta.user_id
                  AND (g.status = 'active'
                       OR (g.status IN ('pending', 'approved') AND g.expires_at > $2))
            ) AS "managed_accounts!",
            (
                SELECT count(*)
                FROM account_manager_grants g
                WHERE g.managed_user_id = ta.user_id
                  AND (g.status = 'active'
                       OR (g.status IN ('pending', 'approved') AND g.expires_at > $2))
            ) AS "managers!"
        FROM team_agents ta
        WHERE ta.user_id = $1
        "#,
        agent,
        now,
    )
    .fetch_optional(conn)
    .await
}

fn grant(row: Option<GrantRow>) -> Result<Option<AccountManagerGrant>, PgAccountManagerRepoError> {
    row.map(AccountManagerGrant::try_from).transpose()
}

impl PgAccountManagerRepo {
    /// Activate an unexpired grant in status `from` (`pending` on approval,
    /// `approved` for a legacy row the manager accepts), revoking the pair's
    /// earlier active grant in the same transaction. No key is stored: the
    /// manager acts with its own key and the grant id.
    /// Activate grant `id` from status `from` until `access_expires_at`,
    /// revoking the pair's earlier active grant in the same transaction. Its
    /// history says a newer grant replaced the earlier one, not that anyone
    /// revoked it; the activation itself records `kind`.
    async fn activate(
        &self,
        id: Uuid,
        activation: Activation,
        access_expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
        actor: &AccountManagerActor<'_>,
    ) -> Result<Option<AccountManagerGrant>, PgAccountManagerRepoError> {
        let (from, scope_names, kind) = match activation {
            Activation::Approval(scopes) => (
                "pending",
                Some(scopes.names()),
                AccountManagerEventKind::Approved,
            ),
            Activation::LegacyAccept => ("approved", None, AccountManagerEventKind::Claimed),
        };
        let mut tx = self.pool.begin().await?;

        // Taking the row first means a concurrent response or accept waits,
        // then finds it no longer in `from`.
        let activatable = sqlx::query!(
            r#"
            SELECT managed_user_id, manager_user_id
            FROM account_manager_grants
            WHERE id = $1
              AND status = $2
              AND expires_at > $3
            FOR UPDATE
            "#,
            id,
            from,
            now,
        )
        .fetch_optional(&mut *tx)
        .await?;

        let Some(pair) = activatable else {
            return Ok(None);
        };

        let replaced = sqlx::query_scalar!(
            r#"
            UPDATE account_manager_grants
            SET status = 'revoked', key_hash = NULL
            WHERE managed_user_id = $1
              AND manager_user_id = $2
              AND status = 'active'
            RETURNING id
            "#,
            pair.managed_user_id,
            pair.manager_user_id,
        )
        .fetch_all(&mut *tx)
        .await?;
        record_events(
            &mut tx,
            &replaced,
            AccountManagerEventKind::Replaced,
            Some(actor),
            Some(id),
        )
        .await?;

        let row = sqlx::query_as!(
            GrantRow,
            r#"
            UPDATE account_manager_grants
            SET status = 'active',
                expires_at = NULL,
                approved_at = COALESCE(approved_at, $2),
                claimed_at = $2,
                access_expires_at = $3,
                scopes = COALESCE($4, scopes)
            WHERE id = $1
            RETURNING id, managed_user_id, manager_user_id, requested_by, status, expires_at,
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at,
                scopes
            "#,
            id,
            now,
            access_expires_at,
            scope_names.as_deref() as Option<&[&str]>,
        )
        .fetch_one(&mut *tx)
        .await?;
        record_events(&mut tx, &[id], kind, Some(actor), None).await?;

        tx.commit().await?;

        grant(Some(row))
    }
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
        scopes: ScopeSet,
        rescope: bool,
        expires_at: DateTime<Utc>,
        actor: &AccountManagerActor<'_>,
    ) -> Result<OpenedRequest, Self::Err> {
        let scope_names = scopes.names();
        let mut tx = self.pool.begin().await?;

        let expired = sqlx::query_scalar!(
            r#"
            UPDATE account_manager_grants
            SET status = 'expired', expires_at = NULL
            WHERE managed_user_id = $1
              AND manager_user_id = $2
              AND status = 'pending'
              AND expires_at <= now()
            RETURNING id
            "#,
            managed.as_ref(),
            manager.as_ref(),
        )
        .fetch_all(&mut *tx)
        .await?;
        record_events(
            &mut tx,
            &expired,
            AccountManagerEventKind::Expired,
            None,
            None,
        )
        .await?;

        let inserted = sqlx::query_as!(
            GrantRow,
            r#"
            INSERT INTO account_manager_grants
                (id, managed_user_id, manager_user_id, requested_by, status, expires_at, scopes)
            VALUES ($1, $2, $3, $4, 'pending', $5, $6)
            ON CONFLICT (managed_user_id, manager_user_id) WHERE status = 'pending' DO NOTHING
            RETURNING id, managed_user_id, manager_user_id, requested_by, status, expires_at,
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at,
                scopes
            "#,
            id,
            managed.as_ref(),
            manager.as_ref(),
            requested_by.to_string(),
            expires_at,
            &scope_names as &[&str],
        )
        .fetch_optional(&mut *tx)
        .await?;

        let (row, created) = match inserted {
            Some(row) => {
                record_events(
                    &mut tx,
                    &[row.id],
                    AccountManagerEventKind::Requested,
                    Some(actor),
                    None,
                )
                .await?;
                (row, true)
            }
            None => {
                // The same side asking again with other scopes changes its
                // request; the other side's ask stays as it was made. Only a
                // rescope writes, so a plain repeat stays a read.
                let rescoped = if rescope {
                    sqlx::query_as!(
                        GrantRow,
                        r#"
                        UPDATE account_manager_grants
                        SET scopes = $4::text[]
                        WHERE managed_user_id = $1
                          AND manager_user_id = $2
                          AND status = 'pending'
                          AND requested_by = $3
                        RETURNING id, managed_user_id, manager_user_id, requested_by, status,
                            expires_at, created_at, claimed_at, last_used_at, approved_at,
                            access_expires_at, renewed_at, scopes
                        "#,
                        managed.as_ref(),
                        manager.as_ref(),
                        requested_by.to_string(),
                        &scope_names as &[&str],
                    )
                    .fetch_optional(&mut *tx)
                    .await?
                } else {
                    None
                };
                let existing = match rescoped {
                    Some(row) => row,
                    None => {
                        sqlx::query_as!(
                            GrantRow,
                            r#"
                            SELECT id, managed_user_id, manager_user_id, requested_by, status,
                                expires_at, created_at, claimed_at, last_used_at, approved_at,
                            access_expires_at, renewed_at, scopes
                            FROM account_manager_grants
                            WHERE managed_user_id = $1
                              AND manager_user_id = $2
                              AND status = 'pending'
                            "#,
                            managed.as_ref(),
                            manager.as_ref(),
                        )
                        .fetch_one(&mut *tx)
                        .await?
                    }
                };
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
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at,
                scopes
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
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at,
                scopes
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
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at,
                scopes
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
        scopes: ScopeSet,
        access_expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
        actor: &AccountManagerActor<'_>,
    ) -> Result<Option<AccountManagerGrant>, Self::Err> {
        match decision {
            AccountManagerDecision::Approve => {
                self.activate(
                    id,
                    Activation::Approval(scopes),
                    access_expires_at,
                    now,
                    actor,
                )
                .await
            }
            AccountManagerDecision::Decline => {
                let mut tx = self.pool.begin().await?;
                let row = sqlx::query_as!(
                    GrantRow,
                    r#"
                    UPDATE account_manager_grants
                    SET status = 'declined', expires_at = NULL
                    WHERE id = $1
                      AND status = 'pending'
                      AND expires_at > $2
                    RETURNING id, managed_user_id, manager_user_id, requested_by, status,
                        expires_at, created_at, claimed_at, last_used_at, approved_at,
                        access_expires_at, renewed_at, scopes
                    "#,
                    id,
                    now,
                )
                .fetch_optional(&mut *tx)
                .await?;
                if row.is_some() {
                    record_events(
                        &mut tx,
                        &[id],
                        AccountManagerEventKind::Declined,
                        Some(actor),
                        None,
                    )
                    .await?;
                }
                tx.commit().await?;

                grant(row)
            }
        }
    }

    async fn accept(
        &self,
        id: Uuid,
        access_expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
        actor: &AccountManagerActor<'_>,
    ) -> Result<Option<AccountManagerGrant>, Self::Err> {
        self.activate(id, Activation::LegacyAccept, access_expires_at, now, actor)
            .await
    }

    async fn set_scopes(
        &self,
        id: Uuid,
        scopes: ScopeSet,
        now: DateTime<Utc>,
    ) -> Result<Option<AccountManagerGrant>, Self::Err> {
        let row = sqlx::query_as!(
            GrantRow,
            r#"
            UPDATE account_manager_grants
            SET scopes = $2
            WHERE id = $1
              AND (status = 'active' OR (status = 'approved' AND expires_at > $3))
            RETURNING id, managed_user_id, manager_user_id, requested_by, status, expires_at,
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at,
                scopes
            "#,
            id,
            &scopes.names() as &[&str],
            now,
        )
        .fetch_optional(&self.pool)
        .await?;

        grant(row)
    }

    async fn renew(
        &self,
        id: Uuid,
        access_expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
        actor: &AccountManagerActor<'_>,
    ) -> Result<Option<AccountManagerGrant>, Self::Err> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query_as!(
            GrantRow,
            r#"
            UPDATE account_manager_grants
            SET access_expires_at = $2, renewed_at = $3
            WHERE id = $1
              AND status = 'active'
            RETURNING id, managed_user_id, manager_user_id, requested_by, status, expires_at,
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at,
                scopes
            "#,
            id,
            access_expires_at,
            now,
        )
        .fetch_optional(&mut *tx)
        .await?;
        if row.is_some() {
            record_events(
                &mut tx,
                &[id],
                AccountManagerEventKind::Renewed,
                Some(actor),
                None,
            )
            .await?;
        }
        tx.commit().await?;

        grant(row)
    }

    async fn revoke(
        &self,
        id: Uuid,
        actor: Option<&AccountManagerActor<'_>>,
    ) -> Result<Option<AccountManagerGrant>, Self::Err> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query_as!(
            GrantRow,
            r#"
            UPDATE account_manager_grants
            SET status = 'revoked', key_hash = NULL, expires_at = NULL
            WHERE id = $1
              AND status IN ('pending', 'approved', 'active')
            RETURNING id, managed_user_id, manager_user_id, requested_by, status, expires_at,
                created_at, claimed_at, last_used_at, approved_at, access_expires_at, renewed_at,
                scopes
            "#,
            id,
        )
        .fetch_optional(&mut *tx)
        .await?;
        if row.is_some() {
            record_events(
                &mut tx,
                &[id],
                AccountManagerEventKind::Revoked,
                actor,
                None,
            )
            .await?;
        }
        tx.commit().await?;

        grant(row)
    }

    async fn list_events_for_managed(
        &self,
        managed: &MacroUserIdStr<'_>,
        before: Option<HistoryCursor>,
        limit: u32,
    ) -> Result<Vec<(HistoryCursor, AccountManagerGrantEvent)>, Self::Err> {
        let start = page_start(before);
        let rows = sqlx::query_as!(
            EventRow,
            r#"
            SELECT e.id, e.grant_id, e.kind, e.actor_credential, e.related_grant_id,
                e.occurred_at,
                manager.id AS "manager_user_id?",
                CASE
                    WHEN e.actor_account_id = e.managed_account_id THEN 'managed'
                    WHEN e.actor_account_id = e.manager_account_id THEN 'manager'
                END AS actor_role
            FROM account_manager_grant_events e
            LEFT JOIN "User" manager ON manager.macro_user_id = e.manager_account_id
            WHERE e.managed_account_id = (SELECT u.macro_user_id FROM "User" u WHERE u.id = $1)
              AND e.occurred_at <= $2
              AND (e.occurred_at, e.id) < ($2, $3)
            ORDER BY e.occurred_at DESC, e.id DESC
            LIMIT $4
            "#,
            managed.as_ref(),
            start.occurred_at,
            start.id,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(TryInto::try_into).collect()
    }

    async fn is_managed_grant(
        &self,
        managed: &MacroUserIdStr<'_>,
        grant_id: Uuid,
    ) -> Result<bool, Self::Err> {
        let managed = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM account_manager_grant_events e
                WHERE e.grant_id = $1
                  AND e.managed_account_id = (
                      SELECT u.macro_user_id FROM "User" u WHERE u.id = $2
                  )
            ) AS "managed!"
            "#,
            grant_id,
            managed.as_ref(),
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(managed)
    }

    async fn list_requests(
        &self,
        grant_id: Uuid,
        before: Option<HistoryCursor>,
        limit: u32,
    ) -> Result<Vec<(HistoryCursor, AccountManagerRequestRecord)>, Self::Err> {
        let start = page_start(before);
        let rows = sqlx::query_as!(
            RequestRow,
            r#"
            SELECT id, method, route, status_code, occurred_at
            FROM account_manager_requests
            WHERE grant_id = $1
              AND occurred_at <= $2
              AND (occurred_at, id) < ($2, $3)
            ORDER BY occurred_at DESC, id DESC
            LIMIT $4
            "#,
            grant_id,
            start.occurred_at,
            start.id,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn team_allows(&self, managed: &MacroUserIdStr<'_>) -> Result<bool, Self::Err> {
        let allows = sqlx::query_scalar!(
            r#"
            SELECT COALESCE((
                SELECT t.account_managers_enabled
                FROM team_user tu
                JOIN team t ON t.id = tu.team_id
                WHERE tu.user_id = $1
            ), true) AS "allows!"
            "#,
            managed.as_ref(),
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(allows)
    }

    async fn team_account_managers(
        &self,
        team_id: Uuid,
    ) -> Result<Option<TeamAccountManagers>, Self::Err> {
        let Some(enabled) = sqlx::query_scalar!(
            "SELECT account_managers_enabled FROM team WHERE id = $1",
            team_id,
        )
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };

        let rows = sqlx::query_as!(
            GrantRow,
            r#"
            SELECT g.id, g.managed_user_id, g.manager_user_id, g.requested_by, g.status,
                g.expires_at, g.created_at, g.claimed_at, g.last_used_at, g.approved_at,
                g.access_expires_at, g.renewed_at, g.scopes
            FROM team_user tu
            JOIN account_manager_grants g ON g.managed_user_id = tu.user_id
            WHERE tu.team_id = $1
              AND g.status IN ('approved', 'active')
            ORDER BY g.id DESC
            LIMIT $2
            "#,
            team_id,
            TEAM_GRANTS_LIMIT,
        )
        .fetch_all(&self.pool)
        .await?;

        let agents = sqlx::query_as!(
            ManagementRow,
            r#"
            SELECT ta.user_id, ta.multiple_account_management,
                (
                    SELECT count(DISTINCT g.managed_user_id)
                    FROM account_manager_grants g
                    WHERE g.manager_user_id = ta.user_id
                      AND (g.status = 'active'
                           OR (g.status IN ('pending', 'approved') AND g.expires_at > now()))
                ) AS "managed_accounts!",
                (
                    SELECT count(*)
                    FROM account_manager_grants g
                    WHERE g.managed_user_id = ta.user_id
                      AND (g.status = 'active'
                           OR (g.status IN ('pending', 'approved') AND g.expires_at > now()))
                ) AS "managers!"
            FROM team_agents ta
            WHERE ta.team_id = $1
            ORDER BY ta.created_at, ta.user_id
            LIMIT $2
            "#,
            team_id,
            TEAM_GRANTS_LIMIT,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(Some(TeamAccountManagers {
            team_id,
            enabled,
            grants: rows
                .into_iter()
                .map(AccountManagerGrant::try_from)
                .collect::<Result<_, _>>()?,
            agents: agents
                .into_iter()
                .map(AgentAccountManagement::try_from)
                .collect::<Result<_, _>>()?,
        }))
    }

    async fn set_team_enabled(
        &self,
        team_id: Uuid,
        enabled: bool,
        actor: &AccountManagerActor<'_>,
    ) -> Result<Option<Vec<Uuid>>, Self::Err> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let updated = sqlx::query_scalar!(
            r#"
            UPDATE team SET account_managers_enabled = $2
            WHERE id = $1
            RETURNING id
            "#,
            team_id,
            enabled,
        )
        .fetch_optional(&mut *tx)
        .await?;
        if updated.is_none() {
            return Ok(None);
        }

        let revoked = if enabled {
            Vec::new()
        } else {
            let revoked = sqlx::query_scalar!(
                r#"
                UPDATE account_manager_grants g
                SET status = 'revoked', key_hash = NULL, expires_at = NULL
                FROM team_user tu
                WHERE tu.team_id = $1
                  AND g.managed_user_id = tu.user_id
                  AND g.status IN ('pending', 'approved', 'active')
                RETURNING g.id
                "#,
                team_id,
            )
            .fetch_all(&mut *tx)
            .await?;
            record_events(
                &mut tx,
                &revoked,
                AccountManagerEventKind::Revoked,
                Some(actor),
                None,
            )
            .await?;
            revoked
        };
        tx.commit().await?;

        Ok(Some(revoked))
    }

    async fn unnotified(&self, limit: u32) -> Result<Vec<AccountManagerNotice>, Self::Err> {
        // Nobody is left to tell once either account is deleted (the events
        // outlive both); mark those told so they leave the queue. Both
        // queries repeat the partial index's predicate so the scan stays on
        // it.
        sqlx::query!(
            r#"
            UPDATE account_manager_grant_events e
            SET notified_at = now()
            WHERE e.notified_at IS NULL
              AND e.kind IN ('approved', 'claimed', 'firstUsed')
              AND (
                  NOT EXISTS (SELECT 1 FROM "User" u WHERE u.macro_user_id = e.managed_account_id)
                  OR NOT EXISTS (SELECT 1 FROM "User" u WHERE u.macro_user_id = e.manager_account_id)
              )
            "#,
        )
        .execute(&self.pool)
        .await?;

        let rows = sqlx::query_as!(
            NoticeRow,
            r#"
            SELECT e.id, e.grant_id, e.kind,
                managed.id AS managed_user_id,
                manager.id AS manager_user_id,
                NULLIF(mui.first_name, 'N/A') AS first_name,
                NULLIF(mui.last_name, 'N/A') AS last_name
            FROM account_manager_grant_events e
            JOIN "User" managed ON managed.macro_user_id = e.managed_account_id
            JOIN "User" manager ON manager.macro_user_id = e.manager_account_id
            LEFT JOIN macro_user_info mui ON mui.macro_user_id = manager.macro_user_id
            WHERE e.notified_at IS NULL
              AND e.kind IN ('approved', 'claimed', 'firstUsed')
            ORDER BY e.id
            LIMIT $1
            "#,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(TryInto::try_into).collect()
    }

    async fn mark_notified(&self, event_id: i64) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE account_manager_grant_events
            SET notified_at = now()
            WHERE id = $1 AND notified_at IS NULL
            "#,
            event_id,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn multiple_account_management(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<bool>, Self::Err> {
        Ok(sqlx::query_scalar!(
            "SELECT multiple_account_management FROM team_agents WHERE user_id = $1",
            agent.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn manages_another(
        &self,
        manager: &MacroUserIdStr<'_>,
        managed: &MacroUserIdStr<'_>,
        now: DateTime<Utc>,
    ) -> Result<bool, Self::Err> {
        // Reads the manager's rows through its user id index.
        Ok(sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM account_manager_grants g
                WHERE g.manager_user_id = $1
                  AND g.managed_user_id <> $2
                  AND (g.status = 'active'
                       OR (g.status IN ('pending', 'approved') AND g.expires_at > $3))
            ) AS "exists!"
            "#,
            manager.as_ref(),
            managed.as_ref(),
            now,
        )
        .fetch_one(&self.pool)
        .await?)
    }

    async fn account_management(
        &self,
        agent: &MacroUserIdStr<'_>,
        now: DateTime<Utc>,
    ) -> Result<Option<AgentAccountManagement>, Self::Err> {
        let mut conn = self.pool.acquire().await?;
        read_management(&mut conn, agent.as_ref(), now)
            .await?
            .map(AgentAccountManagement::try_from)
            .transpose()
    }

    async fn setting_access(
        &self,
        caller: &MacroUserIdStr<'_>,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<SettingAccess, Self::Err> {
        if caller.as_ref() == agent.as_ref() {
            let is_teammate = sqlx::query_scalar!(
                r#"SELECT EXISTS (SELECT 1 FROM team_agents WHERE user_id = $1) AS "exists!""#,
                agent.as_ref(),
            )
            .fetch_one(&self.pool)
            .await?;
            return Ok(if is_teammate {
                SettingAccess::ReadOwn
            } else {
                SettingAccess::None
            });
        }
        // The agent's creator while still on its team, or an admin or owner
        // of its team: primary-key lookups.
        let configures = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM team_agents ta
                JOIN team_user member
                  ON member.team_id = ta.team_id
                 AND member.user_id = $2
                WHERE ta.user_id = $1
                  AND (ta.created_by = $2 OR member.team_role IN ('admin', 'owner'))
            ) AS "configures!"
            "#,
            agent.as_ref(),
            caller.as_ref(),
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(if configures {
            SettingAccess::Configure
        } else {
            SettingAccess::None
        })
    }

    async fn set_multiple_account_management(
        &self,
        agent: &MacroUserIdStr<'_>,
        enabled: bool,
        now: DateTime<Utc>,
        actor: &AccountManagerActor<'_>,
    ) -> Result<SetAccountManagement, Self::Err> {
        let mut tx = self.pool.begin().await?;
        // Holding the agent's row: a grant for it can't open until this
        // commits (the grant trigger takes the same lock), so the counts below
        // stay true.
        let locked = sqlx::query_scalar!(
            "SELECT multiple_account_management FROM team_agents WHERE user_id = $1 FOR UPDATE",
            agent.as_ref(),
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(current) = locked else {
            return Ok(SetAccountManagement::NotFound);
        };
        let Some(before) = read_management(&mut tx, agent.as_ref(), now).await? else {
            return Ok(SetAccountManagement::NotFound);
        };
        let before = AgentAccountManagement::try_from(before)?;

        if !enabled && before.turn_off_refusal().is_some() {
            return Ok(SetAccountManagement::InUse(before));
        }
        if current == enabled {
            return Ok(SetAccountManagement::Set(before));
        }

        sqlx::query!(
            "UPDATE team_agents SET multiple_account_management = $2 WHERE user_id = $1",
            agent.as_ref(),
            enabled,
        )
        .execute(&mut *tx)
        .await?;
        let kind = if enabled {
            "multipleAccountManagementOn"
        } else {
            "multipleAccountManagementOff"
        };
        sqlx::query!(
            r#"
            INSERT INTO account_manager_setting_events
                (agent_account_id, kind, actor_account_id, actor_credential)
            SELECT agent.macro_user_id, $2,
                (SELECT actor.macro_user_id FROM "User" actor WHERE actor.id = $3),
                $4
            FROM "User" agent
            WHERE agent.id = $1
            "#,
            agent.as_ref(),
            kind,
            actor.user_id.as_ref(),
            actor.credential.to_string(),
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;

        Ok(SetAccountManagement::Set(AgentAccountManagement {
            multiple_account_management: enabled,
            ..before
        }))
    }

    fn broken_rule(error: &Self::Err) -> Option<SingleAccountRule> {
        let PgAccountManagerRepoError::Database(sqlx::Error::Database(error)) = error else {
            return None;
        };
        match error.constraint()? {
            SINGLE_ACCOUNT => Some(SingleAccountRule::ManagerHasAnotherAccount),
            MANAGED_SINGLE_ACCOUNT => Some(SingleAccountRule::ManagedAgentIsSingle),
            MULTIPLE_IN_USE => Some(SingleAccountRule::MultipleInUse),
            _ => None,
        }
    }
}
