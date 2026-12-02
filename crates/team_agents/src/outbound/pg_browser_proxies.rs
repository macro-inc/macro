//! Postgres adapter for the residential proxy pool: `agent_browser_proxies`,
//! the waiting line on `team_agents`, and `agent_browser_network_events`.
//!
//! Every change of a lease writes its event in the same transaction. The
//! pool is a finite list Macro bought, so queries over it (free proxies,
//! checks, lapses, counts) are bounded by its size; the waiting line and
//! events are reached through their indexes.

use chrono::{DateTime, Utc};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::domain::browser_network::{ProxyCountry, ProxyScheme};
use crate::domain::browser_proxies::{
    BAD_AFTER_FAILURES, BrowserNetworkEvent, BrowserNetworkEventKind, BrowserNetworkEventReason,
    BrowserProxyStore, CheckRecorded, EncryptedProxyCredentials, EventCursor, Lease, PoolCounts,
    StoredProxy,
};

#[cfg(test)]
mod test;

/// Errors from the Postgres proxy pool.
#[derive(Debug, thiserror::Error)]
pub enum PgBrowserProxiesError {
    /// A query failed.
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    /// A stored value is not one the domain knows; names the column, never
    /// the value.
    #[error("a stored {0} is malformed")]
    Malformed(&'static str),
}

/// A proxy's standing, as `agent_browser_proxies.status` stores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::Display)]
#[strum(serialize_all = "snake_case")]
enum ProxyStatus {
    Healthy,
    Bad,
    Lapsed,
}

/// The residential proxy pool in MacroDB.
#[derive(Clone)]
pub struct PgBrowserProxyStore {
    pool: PgPool,
}

impl PgBrowserProxyStore {
    /// Build the store on a pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn user_id(raw: String) -> Result<MacroUserIdStr<'static>, PgBrowserProxiesError> {
    MacroUserIdStr::parse_from_str(&raw)
        .map(MacroUserIdStr::into_owned)
        .map_err(|_| PgBrowserProxiesError::Malformed("user id"))
}

fn country(raw: &str) -> Result<ProxyCountry, PgBrowserProxiesError> {
    raw.parse()
        .map_err(|_| PgBrowserProxiesError::Malformed("proxy country"))
}

fn kind(raw: &str) -> Result<BrowserNetworkEventKind, PgBrowserProxiesError> {
    raw.parse()
        .map_err(|_| PgBrowserProxiesError::Malformed("browser network event kind"))
}

fn reason(raw: &str) -> Result<BrowserNetworkEventReason, PgBrowserProxiesError> {
    raw.parse()
        .map_err(|_| PgBrowserProxiesError::Malformed("browser network event reason"))
}

fn count(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

struct ProxyRow {
    id: Uuid,
    scheme: String,
    host: String,
    port: i32,
    country: String,
    credentials_ciphertext: Vec<u8>,
    kms_key_id: String,
    encryption_version: i16,
    expires_at: Option<DateTime<Utc>>,
}

impl TryFrom<ProxyRow> for StoredProxy {
    type Error = PgBrowserProxiesError;

    fn try_from(row: ProxyRow) -> Result<Self, Self::Error> {
        Ok(StoredProxy {
            id: row.id,
            scheme: row
                .scheme
                .parse::<ProxyScheme>()
                .map_err(|_| PgBrowserProxiesError::Malformed("proxy scheme"))?,
            host: row.host,
            port: u16::try_from(row.port)
                .map_err(|_| PgBrowserProxiesError::Malformed("proxy port"))?,
            country: country(&row.country)?,
            credentials: EncryptedProxyCredentials {
                ciphertext: row.credentials_ciphertext,
                kms_key_id: row.kms_key_id,
                encryption_version: row.encryption_version,
            },
            expires_at: row.expires_at,
        })
    }
}

/// After a lease on `proxy_id` ended: remember it as the agent's last proxy,
/// put the agent in line at `waiting_since` if given (keeping an earlier
/// place), and write the `released` event.
async fn record_release(
    transaction: &mut Transaction<'_, Postgres>,
    agent: &str,
    proxy_id: Uuid,
    reason: BrowserNetworkEventReason,
    waiting_since: Option<DateTime<Utc>>,
) -> Result<(), PgBrowserProxiesError> {
    sqlx::query!(
        r#"
        WITH agent AS (
            UPDATE team_agents
            SET browser_last_proxy_id = $2,
                browser_proxy_waiting_since = COALESCE(browser_proxy_waiting_since, $5)
            WHERE user_id = $1
        )
        INSERT INTO agent_browser_network_events (id, agent_id, at, kind, reason)
        VALUES ($3, $1, $4, 'released', $6)
        "#,
        agent,
        proxy_id,
        Uuid::now_v7(),
        Utc::now(),
        waiting_since,
        reason.to_string(),
    )
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

impl BrowserProxyStore for PgBrowserProxyStore {
    type Err = PgBrowserProxiesError;

    #[tracing::instrument(skip_all, err)]
    async fn lease_of(&self, agent: &MacroUserIdStr<'_>) -> Result<Option<StoredProxy>, Self::Err> {
        let row = sqlx::query_as!(
            ProxyRow,
            r#"
            SELECT id, scheme, host, port, country, credentials_ciphertext, kms_key_id,
                   encryption_version, expires_at
            FROM agent_browser_proxies
            WHERE lease_agent_id = $1
              AND status = 'healthy'
              AND (expires_at IS NULL OR expires_at > now())
            "#,
            agent.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(StoredProxy::try_from).transpose()
    }

    #[tracing::instrument(skip_all, fields(%proxy_id), err)]
    async fn renew(
        &self,
        agent: &MacroUserIdStr<'_>,
        proxy_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<bool, Self::Err> {
        let renewed = sqlx::query!(
            r#"
            UPDATE agent_browser_proxies
            SET lease_renewed_at = $3
            WHERE id = $2 AND lease_agent_id = $1
            "#,
            agent.as_ref(),
            proxy_id,
            now,
        )
        .execute(&self.pool)
        .await?;
        Ok(renewed.rows_affected() == 1)
    }

    #[tracing::instrument(skip_all, err)]
    async fn wait(&self, agent: &MacroUserIdStr<'_>, now: DateTime<Utc>) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE team_agents
            SET browser_proxy_waiting_since = $2
            WHERE user_id = $1 AND browser_proxy_waiting_since IS NULL
            "#,
            agent.as_ref(),
            now,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip_all, fields(limit, assigned = tracing::field::Empty, direct = tracing::field::Empty), err)]
    async fn assign_waiting(
        &self,
        now: DateTime<Utc>,
        limit: u16,
    ) -> Result<Vec<(MacroUserIdStr<'static>, Uuid)>, Self::Err> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '10s'")
            .execute(&mut *transaction)
            .await?;

        // The oldest waiters no other assignment holds, each with its newest
        // event, which decides `moved` over `leased` and whether it already
        // browses directly.
        let waiters = sqlx::query!(
            r#"
            WITH waiters AS (
                SELECT user_id, browser_proxy_country, browser_last_proxy_id,
                       browser_proxy_waiting_since
                FROM team_agents
                WHERE browser_proxy_waiting_since IS NOT NULL
                ORDER BY browser_proxy_waiting_since, user_id
                LIMIT $1
                FOR UPDATE SKIP LOCKED
            )
            SELECT w.user_id, w.browser_proxy_country, w.browser_last_proxy_id,
                   newest.kind AS "newest_kind?", newest.reason AS "newest_reason?"
            FROM waiters w
            LEFT JOIN LATERAL (
                SELECT e.kind, e.reason
                FROM agent_browser_network_events e
                WHERE e.agent_id = w.user_id
                ORDER BY e.at DESC, e.id DESC
                LIMIT 1
            ) newest ON true
            ORDER BY w.browser_proxy_waiting_since, w.user_id
            "#,
            i64::from(limit),
        )
        .fetch_all(&mut *transaction)
        .await?;

        let mut assigned = Vec::new();
        let mut unserved_agents = Vec::new();
        let mut unserved = waiters.into_iter();

        // Serve waiters in order until no proxy is free: any free proxy
        // serves any waiter, so the first one left without means the rest
        // are too.
        for waiter in unserved.by_ref() {
            let newest_kind = waiter.newest_kind.as_deref().map(kind).transpose()?;
            let newest_reason = waiter.newest_reason.as_deref().map(reason).transpose()?;

            let leased = sqlx::query!(
                r#"
                UPDATE agent_browser_proxies p
                SET lease_agent_id = $1, leased_at = $2, lease_renewed_at = $2
                FROM (
                    SELECT id
                    FROM agent_browser_proxies
                    WHERE status = 'healthy'
                      AND lease_agent_id IS NULL
                      AND (expires_at IS NULL OR expires_at > $2)
                    ORDER BY (country = $3) DESC, (id = $4) DESC, created_at, id
                    LIMIT 1
                    FOR UPDATE SKIP LOCKED
                ) chosen
                WHERE p.id = chosen.id
                RETURNING p.id, p.country
                "#,
                waiter.user_id,
                now,
                waiter.browser_proxy_country,
                waiter.browser_last_proxy_id,
            )
            .fetch_optional(&mut *transaction)
            .await?;

            let Some(leased) = leased else {
                if newest_kind != Some(BrowserNetworkEventKind::Direct) {
                    unserved_agents.push(waiter.user_id);
                }
                break;
            };

            let moved_for = match (newest_kind, newest_reason) {
                (
                    Some(BrowserNetworkEventKind::Released),
                    Some(
                        reason @ (BrowserNetworkEventReason::Bad
                        | BrowserNetworkEventReason::Lapsed
                        | BrowserNetworkEventReason::Country),
                    ),
                ) => Some(reason),
                _ => None,
            };
            let event_kind = if moved_for.is_some() {
                BrowserNetworkEventKind::Moved
            } else {
                BrowserNetworkEventKind::Leased
            };

            sqlx::query!(
                r#"
                WITH agent AS (
                    UPDATE team_agents
                    SET browser_proxy_waiting_since = NULL, browser_last_proxy_id = $2
                    WHERE user_id = $1
                )
                INSERT INTO agent_browser_network_events (id, agent_id, at, kind, reason, country)
                VALUES ($3, $1, $4, $5, $6, $7)
                "#,
                waiter.user_id,
                leased.id,
                Uuid::now_v7(),
                now,
                event_kind.to_string(),
                moved_for.map(|reason| reason.to_string()),
                leased.country,
            )
            .execute(&mut *transaction)
            .await?;

            assigned.push((user_id(waiter.user_id)?, leased.id));
        }

        // Everyone after the first unserved waiter stays in line too.
        for waiter in unserved {
            let newest_kind = waiter.newest_kind.as_deref().map(kind).transpose()?;
            if newest_kind != Some(BrowserNetworkEventKind::Direct) {
                unserved_agents.push(waiter.user_id);
            }
        }

        if !unserved_agents.is_empty() {
            let event_ids: Vec<Uuid> = unserved_agents.iter().map(|_| Uuid::now_v7()).collect();
            sqlx::query!(
                r#"
                INSERT INTO agent_browser_network_events (id, agent_id, at, kind, reason)
                SELECT event.id, event.agent_id, $3, 'direct', 'pool_empty'
                FROM UNNEST($1::uuid[], $2::text[]) AS event (id, agent_id)
                "#,
                &event_ids,
                &unserved_agents,
                now,
            )
            .execute(&mut *transaction)
            .await?;
        }

        transaction.commit().await?;

        let span = tracing::Span::current();
        span.record("assigned", assigned.len());
        span.record("direct", unserved_agents.len());
        Ok(assigned)
    }

    #[tracing::instrument(skip_all, fields(%reason), err)]
    async fn release(
        &self,
        agent: &MacroUserIdStr<'_>,
        reason: BrowserNetworkEventReason,
    ) -> Result<Option<Uuid>, Self::Err> {
        let mut transaction = self.pool.begin().await?;
        let released = sqlx::query_scalar!(
            r#"
            UPDATE agent_browser_proxies
            SET lease_agent_id = NULL, leased_at = NULL, lease_renewed_at = NULL
            WHERE lease_agent_id = $1
            RETURNING id
            "#,
            agent.as_ref(),
        )
        .fetch_optional(&mut *transaction)
        .await?;

        if let Some(proxy_id) = released {
            record_release(&mut transaction, agent.as_ref(), proxy_id, reason, None).await?;
        }
        transaction.commit().await?;
        Ok(released)
    }

    #[tracing::instrument(skip_all, fields(%country), err)]
    async fn has_free(&self, country: ProxyCountry) -> Result<bool, Self::Err> {
        let free = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM agent_browser_proxies
                WHERE status = 'healthy'
                  AND lease_agent_id IS NULL
                  AND country = $1
                  AND (expires_at IS NULL OR expires_at > now())
            ) AS "free!"
            "#,
            country.to_string(),
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(free)
    }

    #[tracing::instrument(skip_all, fields(leases = tracing::field::Empty), err)]
    async fn stale_leases(&self, renewed_before: DateTime<Utc>) -> Result<Vec<Lease>, Self::Err> {
        let rows = sqlx::query!(
            r#"
            SELECT id, lease_agent_id AS "lease_agent_id!", lease_renewed_at AS "lease_renewed_at!"
            FROM agent_browser_proxies
            WHERE lease_agent_id IS NOT NULL AND lease_renewed_at < $1
            ORDER BY lease_renewed_at
            "#,
            renewed_before,
        )
        .fetch_all(&self.pool)
        .await?;
        tracing::Span::current().record("leases", rows.len());

        rows.into_iter()
            .map(|row| {
                Ok(Lease {
                    agent: user_id(row.lease_agent_id)?,
                    proxy_id: row.id,
                    renewed_at: row.lease_renewed_at,
                })
            })
            .collect()
    }

    #[tracing::instrument(skip_all, fields(proxy_id = %lease.proxy_id, %reason), err)]
    async fn release_stale(
        &self,
        lease: &Lease,
        reason: BrowserNetworkEventReason,
    ) -> Result<bool, Self::Err> {
        let mut transaction = self.pool.begin().await?;
        // A renewal after the sweep read the lease moves lease_renewed_at
        // past it, and the lease stays.
        let ended = sqlx::query!(
            r#"
            UPDATE agent_browser_proxies
            SET lease_agent_id = NULL, leased_at = NULL, lease_renewed_at = NULL
            WHERE id = $1 AND lease_agent_id = $2 AND lease_renewed_at <= $3
            "#,
            lease.proxy_id,
            lease.agent.as_ref(),
            lease.renewed_at,
        )
        .execute(&mut *transaction)
        .await?
        .rows_affected()
            == 1;

        if ended {
            record_release(
                &mut transaction,
                lease.agent.as_ref(),
                lease.proxy_id,
                reason,
                None,
            )
            .await?;
        }
        transaction.commit().await?;
        Ok(ended)
    }

    #[tracing::instrument(skip_all, err)]
    async fn find(&self, host: &str, port: u16) -> Result<Option<StoredProxy>, Self::Err> {
        let row = sqlx::query_as!(
            ProxyRow,
            r#"
            SELECT id, scheme, host, port, country, credentials_ciphertext, kms_key_id,
                   encryption_version, expires_at
            FROM agent_browser_proxies
            WHERE host = $1 AND port = $2
            "#,
            host,
            i32::from(port),
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(StoredProxy::try_from).transpose()
    }

    #[tracing::instrument(skip_all, fields(proxy_id = %proxy.id), err)]
    async fn insert(&self, proxy: &StoredProxy) -> Result<(), Self::Err> {
        // A concurrent import of the same host:port keeps the first row.
        sqlx::query!(
            r#"
            INSERT INTO agent_browser_proxies (
                id, scheme, host, port, country, credentials_ciphertext, kms_key_id,
                encryption_version, expires_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            ON CONFLICT (host, port) DO NOTHING
            "#,
            proxy.id,
            proxy.scheme.to_string(),
            proxy.host,
            i32::from(proxy.port),
            proxy.country.to_string(),
            proxy.credentials.ciphertext,
            proxy.credentials.kms_key_id,
            proxy.credentials.encryption_version,
            proxy.expires_at,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip_all, fields(proxy_id = %proxy.id), err)]
    async fn replace(&self, proxy: &StoredProxy) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE agent_browser_proxies
            SET scheme = $2,
                country = $3,
                credentials_ciphertext = $4,
                kms_key_id = $5,
                encryption_version = $6,
                expires_at = $7,
                status = 'healthy',
                consecutive_failures = 0
            WHERE id = $1
            "#,
            proxy.id,
            proxy.scheme.to_string(),
            proxy.country.to_string(),
            proxy.credentials.ciphertext,
            proxy.credentials.kms_key_id,
            proxy.credentials.encryption_version,
            proxy.expires_at,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip_all, fields(limit), err)]
    async fn due_for_check(
        &self,
        checked_before: DateTime<Utc>,
        limit: u16,
    ) -> Result<Vec<StoredProxy>, Self::Err> {
        let rows = sqlx::query_as!(
            ProxyRow,
            r#"
            SELECT id, scheme, host, port, country, credentials_ciphertext, kms_key_id,
                   encryption_version, expires_at
            FROM agent_browser_proxies
            WHERE status = 'healthy'
              AND (expires_at IS NULL OR expires_at > now())
              AND (last_checked_at IS NULL OR last_checked_at < $1)
            ORDER BY last_checked_at NULLS FIRST, id
            LIMIT $2
            "#,
            checked_before,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(StoredProxy::try_from).collect()
    }

    #[tracing::instrument(skip_all, fields(%proxy_id, passed, conclusive), err)]
    async fn record_check(
        &self,
        proxy_id: Uuid,
        passed: bool,
        conclusive: bool,
        now: DateTime<Utc>,
    ) -> Result<CheckRecorded, Self::Err> {
        let mut transaction = self.pool.begin().await?;
        let Some(proxy) = sqlx::query!(
            r#"
            SELECT status, consecutive_failures, lease_agent_id
            FROM agent_browser_proxies
            WHERE id = $1
            FOR UPDATE
            "#,
            proxy_id,
        )
        .fetch_optional(&mut *transaction)
        .await?
        else {
            return Ok(CheckRecorded::Counted);
        };

        let status = proxy
            .status
            .parse::<ProxyStatus>()
            .map_err(|_| PgBrowserProxiesError::Malformed("proxy status"))?;
        let failures = if passed {
            0
        } else {
            proxy.consecutive_failures.saturating_add(1)
        };
        let goes_bad = status == ProxyStatus::Healthy
            && !passed
            && (conclusive || failures >= BAD_AFTER_FAILURES);

        if !goes_bad {
            sqlx::query!(
                r#"
                UPDATE agent_browser_proxies
                SET consecutive_failures = $2, last_checked_at = $3
                WHERE id = $1
                "#,
                proxy_id,
                failures,
                now,
            )
            .execute(&mut *transaction)
            .await?;
            transaction.commit().await?;
            return Ok(CheckRecorded::Counted);
        }

        sqlx::query!(
            r#"
            UPDATE agent_browser_proxies
            SET status = 'bad',
                consecutive_failures = $2,
                last_checked_at = $3,
                lease_agent_id = NULL,
                leased_at = NULL,
                lease_renewed_at = NULL
            WHERE id = $1
            "#,
            proxy_id,
            failures,
            now,
        )
        .execute(&mut *transaction)
        .await?;

        let released = match proxy.lease_agent_id {
            Some(agent) => {
                record_release(
                    &mut transaction,
                    &agent,
                    proxy_id,
                    BrowserNetworkEventReason::Bad,
                    Some(now),
                )
                .await?;
                Some(user_id(agent)?)
            }
            None => None,
        };
        transaction.commit().await?;
        Ok(CheckRecorded::MarkedBad { released })
    }

    #[tracing::instrument(skip_all, fields(lapsed = tracing::field::Empty), err)]
    async fn lapse(
        &self,
        now: DateTime<Utc>,
    ) -> Result<(u32, Vec<MacroUserIdStr<'static>>), Self::Err> {
        let mut transaction = self.pool.begin().await?;
        let lapsed = sqlx::query!(
            r#"
            WITH due AS (
                SELECT id, lease_agent_id
                FROM agent_browser_proxies
                WHERE status = 'healthy' AND expires_at <= $1
                FOR UPDATE
            ), lapsed AS (
                UPDATE agent_browser_proxies p
                SET status = 'lapsed', lease_agent_id = NULL, leased_at = NULL,
                    lease_renewed_at = NULL
                FROM due
                WHERE p.id = due.id
            )
            SELECT id AS "id!", lease_agent_id FROM due
            "#,
            now,
        )
        .fetch_all(&mut *transaction)
        .await?;
        tracing::Span::current().record("lapsed", lapsed.len());

        let (agents, proxies): (Vec<String>, Vec<Uuid>) = lapsed
            .iter()
            .filter_map(|row| row.lease_agent_id.clone().map(|agent| (agent, row.id)))
            .unzip();
        if !agents.is_empty() {
            let event_ids: Vec<Uuid> = agents.iter().map(|_| Uuid::now_v7()).collect();
            sqlx::query!(
                r#"
                WITH released AS (
                    SELECT *
                    FROM UNNEST($1::text[], $2::uuid[], $3::uuid[]) AS r (agent_id, proxy_id, event_id)
                ), agents AS (
                    UPDATE team_agents t
                    SET browser_last_proxy_id = released.proxy_id,
                        browser_proxy_waiting_since = COALESCE(t.browser_proxy_waiting_since, $4)
                    FROM released
                    WHERE t.user_id = released.agent_id
                )
                INSERT INTO agent_browser_network_events (id, agent_id, at, kind, reason)
                SELECT event_id, agent_id, $4, 'released', 'lapsed'
                FROM released
                "#,
                &agents,
                &proxies,
                &event_ids,
                now,
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;

        let released = agents
            .into_iter()
            .map(user_id)
            .collect::<Result<Vec<_>, _>>()?;
        Ok((u32::try_from(lapsed.len()).unwrap_or(u32::MAX), released))
    }

    #[tracing::instrument(skip_all, err)]
    async fn counts(&self) -> Result<PoolCounts, Self::Err> {
        let row = sqlx::query!(
            r#"
            SELECT
                count(*) FILTER (
                    WHERE status = 'healthy' AND (expires_at IS NULL OR expires_at > now())
                ) AS "usable!",
                count(*) FILTER (
                    WHERE status = 'healthy' AND (expires_at IS NULL OR expires_at > now())
                      AND lease_agent_id IS NOT NULL
                ) AS "leased!",
                count(*) FILTER (WHERE status = 'bad') AS "bad!",
                count(*) FILTER (WHERE status = 'lapsed') AS "lapsed!",
                (
                    SELECT count(*)
                    FROM team_agents
                    WHERE browser_proxy_waiting_since IS NOT NULL
                ) AS "waiting!"
            FROM agent_browser_proxies
            "#,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(PoolCounts {
            usable: count(row.usable),
            leased: count(row.leased),
            bad: count(row.bad),
            lapsed: count(row.lapsed),
            waiting: count(row.waiting),
        })
    }

    #[tracing::instrument(skip_all, fields(limit), err)]
    async fn events(
        &self,
        agent: &MacroUserIdStr<'_>,
        before: Option<EventCursor>,
        limit: u16,
    ) -> Result<Vec<BrowserNetworkEvent>, Self::Err> {
        let rows = sqlx::query!(
            r#"
            SELECT id, at, kind, reason, country
            FROM agent_browser_network_events
            WHERE agent_id = $1
              AND (at, id) < (
                  COALESCE($2::timestamptz, 'infinity'),
                  COALESCE($3::uuid, 'ffffffff-ffff-ffff-ffff-ffffffffffff')
              )
            ORDER BY at DESC, id DESC
            LIMIT $4
            "#,
            agent.as_ref(),
            before.map(|cursor| cursor.at),
            before.map(|cursor| cursor.id),
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter()
            .map(|row| {
                Ok(BrowserNetworkEvent {
                    id: row.id,
                    at: row.at,
                    kind: kind(&row.kind)?,
                    reason: row.reason.as_deref().map(reason).transpose()?,
                    country: row.country.as_deref().map(country).transpose()?,
                })
            })
            .collect()
    }
}
