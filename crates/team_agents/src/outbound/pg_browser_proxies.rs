//! Postgres adapter for the residential proxy pool: `agent_browser_proxies`,
//! the waiting line on `team_agents`, and `agent_browser_network_events`.
//!
//! Every operation that changes a lease or the line is one transaction that
//! first takes the pool's advisory lock ([`POOL_LOCK`]) and reads the
//! database's clock, then lapses expired proxies, so each decision sees
//! everything committed before it and no replica's clock matters. Events are
//! stamped `clock_timestamp()` as they are written, so they sort in the order
//! they happened. The pool is a finite list Macro bought (tens to hundreds of
//! proxies), so queries over it are bounded by its size; the waiting line and
//! events are reached through their indexes.

use chrono::{DateTime, Utc};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::domain::browser_network::{ProxyCountry, ProxyScheme};
use crate::domain::browser_proxies::{
    BAD_AFTER_FAILURES, BrowserNetworkEvent, BrowserNetworkEventKind, BrowserNetworkEventReason,
    BrowserProxyStore, CHECK_EVERY, CheckRecorded, EncryptedProxyCredentials, EventCursor,
    ExistingProxy, LEASE_STALE_AFTER, PAUSED_GRACE, PoolCounts, ProxyAtGeneration, ProxyStatus,
    StaleLease, StoredProxy,
};

#[cfg(test)]
mod test;

/// The advisory lock every change to the pool's leases and line takes, so
/// they happen one at a time across replicas ("agentpxy" in ASCII).
pub const POOL_LOCK: i64 = 0x6167_656e_7470_7879;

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

    /// Begin a change to the pool: take its lock, read the database's
    /// clock, and lapse proxies past their expiry. Returns the transaction,
    /// the time, and the agents a lapse put in line.
    async fn begin_change(&self) -> Result<Change, PgBrowserProxiesError> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '10s'")
            .execute(&mut *transaction)
            .await?;
        sqlx::query!("SELECT pg_advisory_xact_lock($1)", POOL_LOCK)
            .execute(&mut *transaction)
            .await?;
        let now = sqlx::query_scalar!(r#"SELECT clock_timestamp() AS "now!""#)
            .fetch_one(&mut *transaction)
            .await?;
        let (lapsed, entered_line) = lapse_due(&mut transaction, now).await?;
        Ok(Change {
            transaction,
            now,
            lapsed,
            entered_line,
        })
    }
}

/// A change to the pool in progress, under its lock.
struct Change {
    transaction: Transaction<'static, Postgres>,
    /// The database's clock once the lock was held.
    now: DateTime<Utc>,
    /// Proxies that lapsed at the start.
    lapsed: u32,
    /// Agents put in line during the change, who are told `direct` at its
    /// end unless the line served them.
    entered_line: Vec<String>,
}

impl Change {
    /// Tell agents who got in line and are still waiting that they browse
    /// directly, then commit.
    async fn finish(mut self) -> Result<(), PgBrowserProxiesError> {
        if !self.entered_line.is_empty() {
            let event_ids: Vec<Uuid> = self.entered_line.iter().map(|_| Uuid::now_v7()).collect();
            sqlx::query!(
                r#"
                INSERT INTO agent_browser_network_events (id, agent_id, at, kind, reason)
                SELECT event.id, event.agent_id, clock_timestamp(), 'direct', 'pool_empty'
                FROM UNNEST($1::uuid[], $2::text[]) WITH ORDINALITY AS event (id, agent_id, position)
                JOIN team_agents t
                  ON t.user_id = event.agent_id AND t.browser_proxy_waiting_since IS NOT NULL
                ORDER BY event.position
                "#,
                &event_ids,
                &self.entered_line,
            )
            .execute(&mut *self.transaction)
            .await?;
        }
        self.transaction.commit().await?;
        Ok(())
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

fn count_rows(rows: usize) -> u32 {
    u32::try_from(rows).unwrap_or(u32::MAX)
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
    generation: i64,
}

impl TryFrom<ProxyRow> for ProxyAtGeneration {
    type Error = PgBrowserProxiesError;

    fn try_from(row: ProxyRow) -> Result<Self, Self::Error> {
        Ok(ProxyAtGeneration {
            proxy: StoredProxy {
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
            },
            generation: row.generation,
        })
    }
}

/// Mark healthy proxies past their expiry lapsed, end their leases and put
/// those agents in line. Returns how many lapsed and who got in line.
async fn lapse_due(
    transaction: &mut Transaction<'static, Postgres>,
    now: DateTime<Utc>,
) -> Result<(u32, Vec<String>), PgBrowserProxiesError> {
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
        SELECT id AS "id!", lease_agent_id FROM due ORDER BY id
        "#,
        now,
    )
    .fetch_all(&mut **transaction)
    .await?;

    let mut entered_line = Vec::new();
    for row in &lapsed {
        let Some(agent) = &row.lease_agent_id else {
            continue;
        };
        record_release(
            transaction,
            agent,
            row.id,
            BrowserNetworkEventReason::Lapsed,
        )
        .await?;
        if get_in_line(transaction, agent, now).await? {
            entered_line.push(agent.clone());
        }
    }
    Ok((count_rows(lapsed.len()), entered_line))
}

/// After `agent`'s lease on `proxy_id` ended: remember it as the agent's
/// last proxy and write the `released` event.
async fn record_release(
    connection: &mut PgConnection,
    agent: &str,
    proxy_id: Uuid,
    reason: BrowserNetworkEventReason,
) -> Result<(), PgBrowserProxiesError> {
    sqlx::query!(
        r#"
        WITH agent AS (
            UPDATE team_agents
            SET browser_last_proxy_id = $2
            WHERE user_id = $1
        )
        INSERT INTO agent_browser_network_events (id, agent_id, at, kind, reason)
        VALUES ($3, $1, clock_timestamp(), 'released', $4)
        "#,
        agent,
        proxy_id,
        Uuid::now_v7(),
        reason.to_string(),
    )
    .execute(connection)
    .await?;
    Ok(())
}

/// Put `agent` in line at `now` unless it is already in line or leases a
/// proxy. True if it got in line just now.
async fn get_in_line(
    connection: &mut PgConnection,
    agent: &str,
    now: DateTime<Utc>,
) -> Result<bool, PgBrowserProxiesError> {
    let entered = sqlx::query!(
        r#"
        UPDATE team_agents
        SET browser_proxy_waiting_since = $2
        WHERE user_id = $1
          AND browser_proxy_waiting_since IS NULL
          AND NOT EXISTS (SELECT 1 FROM agent_browser_proxies WHERE lease_agent_id = $1)
        "#,
        agent,
        now,
    )
    .execute(connection)
    .await?;
    Ok(entered.rows_affected() == 1)
}

/// A free healthy proxy unexpired at `now`: in `country` if one is free
/// (only there, with `only_country`), the one with id `last` among equals,
/// else the oldest.
async fn choose_free(
    connection: &mut PgConnection,
    country: &str,
    last: Option<Uuid>,
    only_country: bool,
    now: DateTime<Utc>,
) -> Result<Option<Uuid>, PgBrowserProxiesError> {
    let chosen = sqlx::query_scalar!(
        r#"
        SELECT id
        FROM agent_browser_proxies
        WHERE status = 'healthy'
          AND lease_agent_id IS NULL
          AND (expires_at IS NULL OR expires_at > $1)
          AND (country = $2 OR NOT $4)
        ORDER BY (country = $2) DESC, (id = $3) DESC, created_at, id
        LIMIT 1
        "#,
        now,
        country,
        last,
        only_country,
    )
    .fetch_optional(connection)
    .await?;
    Ok(chosen)
}

/// Lease `proxy_id` to `agent` at the proxy's next generation, take it out
/// of line, and write the event (`moved` with `moved_for`, else `leased`).
async fn take_lease(
    connection: &mut PgConnection,
    agent: &str,
    proxy_id: Uuid,
    moved_for: Option<BrowserNetworkEventReason>,
    now: DateTime<Utc>,
) -> Result<(), PgBrowserProxiesError> {
    let event_kind = if moved_for.is_some() {
        BrowserNetworkEventKind::Moved
    } else {
        BrowserNetworkEventKind::Leased
    };
    sqlx::query!(
        r#"
        WITH leased AS (
            UPDATE agent_browser_proxies
            SET lease_agent_id = $1, leased_at = $3, lease_renewed_at = $3,
                generation = generation + 1
            WHERE id = $2
            RETURNING country
        ), agent AS (
            UPDATE team_agents
            SET browser_proxy_waiting_since = NULL, browser_last_proxy_id = $2
            WHERE user_id = $1
        )
        INSERT INTO agent_browser_network_events (id, agent_id, at, kind, reason, country)
        SELECT $4, $1, clock_timestamp(), $5, $6, leased.country
        FROM leased
        "#,
        agent,
        proxy_id,
        now,
        Uuid::now_v7(),
        event_kind.to_string(),
        moved_for.map(|reason| reason.to_string()),
    )
    .execute(connection)
    .await?;
    Ok(())
}

/// Serve the line, first come first served, until no proxy is free or no
/// waiter whose computer is asking is left: any free proxy serves any
/// waiter, so the first left without means the rest are too.
async fn serve_line(
    connection: &mut PgConnection,
    now: DateTime<Utc>,
) -> Result<Vec<(MacroUserIdStr<'static>, Uuid)>, PgBrowserProxiesError> {
    // Only as many waiters as free proxies can be served, so the line is
    // read no further: an exhausted pool reads none under the lock. Each
    // waiter's newest event decides `moved` over `leased`: a lease ended
    // for its proxy's sake with nothing since.
    let waiters = sqlx::query!(
        r#"
        SELECT w.user_id, w.browser_proxy_country, w.browser_last_proxy_id,
               newest.kind AS "newest_kind?", newest.reason AS "newest_reason?"
        FROM (
            SELECT user_id, browser_proxy_country, browser_last_proxy_id, browser_proxy_waiting_since
            FROM team_agents t
            WHERE t.browser_proxy_waiting_since IS NOT NULL
              AND t.browser_network_asked_at > $1
              AND NOT EXISTS (
                  SELECT 1 FROM agent_browser_proxies p WHERE p.lease_agent_id = t.user_id
              )
            ORDER BY t.browser_proxy_waiting_since, t.user_id
            LIMIT (
                SELECT count(*)
                FROM agent_browser_proxies
                WHERE status = 'healthy'
                  AND lease_agent_id IS NULL
                  AND (expires_at IS NULL OR expires_at > $2)
            )
        ) w
        LEFT JOIN LATERAL (
            SELECT e.kind, e.reason
            FROM agent_browser_network_events e
            WHERE e.agent_id = w.user_id
            ORDER BY e.at DESC, e.id DESC
            LIMIT 1
        ) newest ON true
        ORDER BY w.browser_proxy_waiting_since, w.user_id
        "#,
        now - LEASE_STALE_AFTER,
        now,
    )
    .fetch_all(&mut *connection)
    .await?;

    let mut assigned = Vec::new();
    for waiter in waiters {
        let Some(proxy_id) = choose_free(
            connection,
            &waiter.browser_proxy_country,
            waiter.browser_last_proxy_id,
            false,
            now,
        )
        .await?
        else {
            break;
        };

        let newest_kind = waiter.newest_kind.as_deref().map(kind).transpose()?;
        let newest_reason = waiter.newest_reason.as_deref().map(reason).transpose()?;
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
        take_lease(connection, &waiter.user_id, proxy_id, moved_for, now).await?;
        assigned.push((user_id(waiter.user_id)?, proxy_id));
    }
    Ok(assigned)
}

impl BrowserProxyStore for PgBrowserProxyStore {
    type Err = PgBrowserProxiesError;

    #[tracing::instrument(skip_all, fields(assigned = tracing::field::Empty, moved = tracing::field::Empty), err)]
    async fn settle(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ProxyAtGeneration>, Self::Err> {
        let mut change = self.begin_change().await?;
        let now = change.now;
        let transaction = &mut change.transaction;

        let Some(preferred) = sqlx::query_scalar!(
            r#"
            UPDATE team_agents
            SET browser_network_asked_at = $2
            WHERE user_id = $1
            RETURNING browser_proxy_country
            "#,
            agent.as_ref(),
            now,
        )
        .fetch_optional(&mut **transaction)
        .await?
        else {
            change.finish().await?;
            return Ok(None);
        };

        // A bad or lapsed proxy's lease has already ended, so this is a
        // usable one.
        let current = sqlx::query!(
            "SELECT id, country FROM agent_browser_proxies WHERE lease_agent_id = $1",
            agent.as_ref(),
        )
        .fetch_optional(&mut **transaction)
        .await?;

        if current.is_none() && get_in_line(transaction, agent.as_ref(), now).await? {
            change.entered_line.push(agent.as_ref().to_owned());
        }
        let transaction = &mut change.transaction;
        let assigned = serve_line(transaction, now).await?;
        tracing::Span::current().record("assigned", assigned.len());

        // The line was served first, so a proxy still free in the agent's
        // country is owed to nobody ahead of it.
        if let Some(current) = current
            && current.country != preferred
            && let Some(replacement) = choose_free(transaction, &preferred, None, true, now).await?
        {
            sqlx::query!(
                r#"
                UPDATE agent_browser_proxies
                SET lease_agent_id = NULL, leased_at = NULL, lease_renewed_at = NULL
                WHERE id = $1
                "#,
                current.id,
            )
            .execute(&mut **transaction)
            .await?;
            record_release(
                transaction,
                agent.as_ref(),
                current.id,
                BrowserNetworkEventReason::Country,
            )
            .await?;
            take_lease(
                transaction,
                agent.as_ref(),
                replacement,
                Some(BrowserNetworkEventReason::Country),
                now,
            )
            .await?;
            tracing::Span::current().record("moved", true);
        }

        // The computer asked, so it is alive: whatever it leases now is
        // renewed.
        let lease = sqlx::query_as!(
            ProxyRow,
            r#"
            UPDATE agent_browser_proxies
            SET lease_renewed_at = $2
            WHERE lease_agent_id = $1
            RETURNING id, scheme, host, port, country, credentials_ciphertext, kms_key_id,
                      encryption_version, expires_at, generation
            "#,
            agent.as_ref(),
            now,
        )
        .fetch_optional(&mut **transaction)
        .await?;

        change.finish().await?;
        lease.map(ProxyAtGeneration::try_from).transpose()
    }

    #[tracing::instrument(skip_all, err)]
    async fn lease_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ProxyAtGeneration>, Self::Err> {
        let row = sqlx::query_as!(
            ProxyRow,
            r#"
            SELECT id, scheme, host, port, country, credentials_ciphertext, kms_key_id,
                   encryption_version, expires_at, generation
            FROM agent_browser_proxies
            WHERE lease_agent_id = $1
              AND status = 'healthy'
              AND (expires_at IS NULL OR expires_at > now())
            "#,
            agent.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(ProxyAtGeneration::try_from).transpose()
    }

    #[tracing::instrument(skip_all, fields(assigned = tracing::field::Empty), err)]
    async fn assign_waiting(&self) -> Result<Vec<(MacroUserIdStr<'static>, Uuid)>, Self::Err> {
        let mut change = self.begin_change().await?;
        let assigned = serve_line(&mut change.transaction, change.now).await?;
        change.finish().await?;
        tracing::Span::current().record("assigned", assigned.len());
        Ok(assigned)
    }

    #[tracing::instrument(skip_all, fields(leases = tracing::field::Empty), err)]
    async fn stale_leases(&self) -> Result<Vec<StaleLease>, Self::Err> {
        let rows = sqlx::query!(
            r#"
            SELECT id, lease_agent_id AS "lease_agent_id!", generation,
                   lease_renewed_at AS "lease_renewed_at!",
                   lease_renewed_at < now() - $2::bigint * interval '1 second' AS "past_grace!"
            FROM agent_browser_proxies
            WHERE lease_agent_id IS NOT NULL
              AND lease_renewed_at < now() - $1::bigint * interval '1 second'
            ORDER BY lease_renewed_at
            "#,
            LEASE_STALE_AFTER.num_seconds(),
            PAUSED_GRACE.num_seconds(),
        )
        .fetch_all(&self.pool)
        .await?;
        tracing::Span::current().record("leases", rows.len());

        rows.into_iter()
            .map(|row| {
                Ok(StaleLease {
                    agent: user_id(row.lease_agent_id)?,
                    proxy_id: row.id,
                    generation: row.generation,
                    renewed_at: row.lease_renewed_at,
                    past_grace: row.past_grace,
                })
            })
            .collect()
    }

    #[tracing::instrument(skip_all, fields(proxy_id = %lease.proxy_id, %reason), err)]
    async fn release_stale(
        &self,
        lease: &StaleLease,
        reason: BrowserNetworkEventReason,
    ) -> Result<bool, Self::Err> {
        let mut change = self.begin_change().await?;
        let transaction = &mut change.transaction;
        // A renewal after the sweep read the lease moves lease_renewed_at,
        // and a new lease moves the generation: either way it stays.
        let ended = sqlx::query!(
            r#"
            UPDATE agent_browser_proxies
            SET lease_agent_id = NULL, leased_at = NULL, lease_renewed_at = NULL
            WHERE id = $1 AND lease_agent_id = $2 AND generation = $3 AND lease_renewed_at = $4
            "#,
            lease.proxy_id,
            lease.agent.as_ref(),
            lease.generation,
            lease.renewed_at,
        )
        .execute(&mut **transaction)
        .await?
        .rows_affected()
            == 1;

        if ended {
            record_release(transaction, lease.agent.as_ref(), lease.proxy_id, reason).await?;
        }
        change.finish().await?;
        Ok(ended)
    }

    #[tracing::instrument(skip_all, err)]
    async fn find(&self, host: &str, port: u16) -> Result<Option<ExistingProxy>, Self::Err> {
        let row = sqlx::query!(
            r#"
            SELECT id, scheme, host, port, country, credentials_ciphertext, kms_key_id,
                   encryption_version, expires_at, generation, status
            FROM agent_browser_proxies
            WHERE host = $1 AND port = $2
            "#,
            host,
            i32::from(port),
        )
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };
        let status = row
            .status
            .parse::<ProxyStatus>()
            .map_err(|_| PgBrowserProxiesError::Malformed("proxy status"))?;
        let current = ProxyAtGeneration::try_from(ProxyRow {
            id: row.id,
            scheme: row.scheme,
            host: row.host,
            port: row.port,
            country: row.country,
            credentials_ciphertext: row.credentials_ciphertext,
            kms_key_id: row.kms_key_id,
            encryption_version: row.encryption_version,
            expires_at: row.expires_at,
            generation: row.generation,
        })?;
        Ok(Some(ExistingProxy { current, status }))
    }

    #[tracing::instrument(skip_all, fields(proxy_id = %proxy.id), err)]
    async fn add(&self, proxy: &StoredProxy) -> Result<bool, Self::Err> {
        let mut change = self.begin_change().await?;
        let added = sqlx::query!(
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
        .execute(&mut *change.transaction)
        .await?
        .rows_affected()
            == 1;
        change.finish().await?;
        Ok(added)
    }

    #[tracing::instrument(skip_all, fields(proxy_id = %proxy.id, generation), err)]
    async fn replace(&self, proxy: &StoredProxy, generation: i64) -> Result<bool, Self::Err> {
        let mut change = self.begin_change().await?;
        let replaced = sqlx::query!(
            r#"
            UPDATE agent_browser_proxies
            SET scheme = $2,
                country = $3,
                credentials_ciphertext = $4,
                kms_key_id = $5,
                encryption_version = $6,
                expires_at = $7,
                status = 'healthy',
                consecutive_failures = 0,
                last_checked_at = NULL,
                generation = generation + 1
            WHERE id = $1 AND generation = $8
            "#,
            proxy.id,
            proxy.scheme.to_string(),
            proxy.country.to_string(),
            proxy.credentials.ciphertext,
            proxy.credentials.kms_key_id,
            proxy.credentials.encryption_version,
            proxy.expires_at,
            generation,
        )
        .execute(&mut *change.transaction)
        .await?
        .rows_affected()
            == 1;
        change.finish().await?;
        Ok(replaced)
    }

    #[tracing::instrument(skip_all, fields(%proxy_id, generation), err)]
    async fn revive(&self, proxy_id: Uuid, generation: i64) -> Result<bool, Self::Err> {
        let mut change = self.begin_change().await?;
        let revived = sqlx::query!(
            r#"
            UPDATE agent_browser_proxies
            SET status = 'healthy',
                consecutive_failures = 0,
                last_checked_at = NULL,
                generation = generation + 1
            WHERE id = $1 AND generation = $2 AND status = 'bad'
            "#,
            proxy_id,
            generation,
        )
        .execute(&mut *change.transaction)
        .await?
        .rows_affected()
            == 1;
        change.finish().await?;
        Ok(revived)
    }

    /// Claims touch only `last_checked_at`, so they take row locks
    /// (`SKIP LOCKED`), not the pool's lock.
    #[tracing::instrument(skip_all, fields(limit, claimed = tracing::field::Empty), err)]
    async fn claim_due_checks(&self, limit: u16) -> Result<Vec<ProxyAtGeneration>, Self::Err> {
        let rows = sqlx::query_as!(
            ProxyRow,
            r#"
            UPDATE agent_browser_proxies p
            SET last_checked_at = now()
            FROM (
                SELECT id
                FROM agent_browser_proxies
                WHERE status = 'healthy'
                  AND (expires_at IS NULL OR expires_at > now())
                  AND (
                      last_checked_at IS NULL
                      OR last_checked_at < now() - $1::bigint * interval '1 second'
                  )
                ORDER BY last_checked_at NULLS FIRST, id
                LIMIT $2
                FOR UPDATE SKIP LOCKED
            ) due
            WHERE p.id = due.id
            RETURNING p.id, p.scheme, p.host, p.port, p.country, p.credentials_ciphertext,
                      p.kms_key_id, p.encryption_version, p.expires_at, p.generation
            "#,
            CHECK_EVERY.num_seconds(),
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?;
        tracing::Span::current().record("claimed", rows.len());
        rows.into_iter().map(ProxyAtGeneration::try_from).collect()
    }

    #[tracing::instrument(skip_all, fields(%proxy_id, generation, passed, conclusive), err)]
    async fn record_check(
        &self,
        proxy_id: Uuid,
        generation: i64,
        passed: bool,
        conclusive: bool,
    ) -> Result<CheckRecorded, Self::Err> {
        let mut change = self.begin_change().await?;
        let now = change.now;
        let transaction = &mut change.transaction;

        let Some(proxy) = sqlx::query!(
            r#"
            SELECT consecutive_failures, lease_agent_id
            FROM agent_browser_proxies
            WHERE id = $1 AND generation = $2 AND status = 'healthy'
            "#,
            proxy_id,
            generation,
        )
        .fetch_optional(&mut **transaction)
        .await?
        else {
            change.finish().await?;
            return Ok(CheckRecorded::Superseded);
        };

        let failures = if passed {
            0
        } else {
            proxy.consecutive_failures.saturating_add(1)
        };
        let goes_bad = !passed && (conclusive || failures >= BAD_AFTER_FAILURES);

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
            .execute(&mut **transaction)
            .await?;
            change.finish().await?;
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
        .execute(&mut **transaction)
        .await?;

        let released = match proxy.lease_agent_id {
            Some(agent) => {
                record_release(
                    transaction,
                    &agent,
                    proxy_id,
                    BrowserNetworkEventReason::Bad,
                )
                .await?;
                if get_in_line(transaction, &agent, now).await? {
                    change.entered_line.push(agent.clone());
                }
                Some(user_id(agent)?)
            }
            None => None,
        };
        serve_line(&mut change.transaction, now).await?;
        change.finish().await?;
        Ok(CheckRecorded::MarkedBad { released })
    }

    #[tracing::instrument(skip_all, fields(lapsed = tracing::field::Empty), err)]
    async fn lapse(&self) -> Result<u32, Self::Err> {
        let mut change = self.begin_change().await?;
        let lapsed = change.lapsed;
        if !change.entered_line.is_empty() {
            serve_line(&mut change.transaction, change.now).await?;
        }
        change.finish().await?;
        tracing::Span::current().record("lapsed", lapsed);
        Ok(lapsed)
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
                ) AS "waiting!",
                (
                    SELECT count(*)
                    FROM team_agents
                    WHERE browser_proxy_waiting_since IS NOT NULL
                      AND browser_network_asked_at > now() - $1::bigint * interval '1 second'
                ) AS "waiting_asking!"
            FROM agent_browser_proxies
            "#,
            LEASE_STALE_AFTER.num_seconds(),
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(PoolCounts {
            usable: count(row.usable),
            leased: count(row.leased),
            bad: count(row.bad),
            lapsed: count(row.lapsed),
            waiting: count(row.waiting),
            waiting_asking: count(row.waiting_asking),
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
