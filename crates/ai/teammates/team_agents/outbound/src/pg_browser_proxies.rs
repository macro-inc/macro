//! Postgres adapter for the residential proxy pool: `agent_browser_proxies`,
//! the waiting line on `team_agents`, and `agent_browser_network_events`.
//!
//! Every operation that changes a lease or the line is one transaction that
//! first takes the pool's advisory lock ([`POOL_LOCK`]), reads the
//! database's clock and the pool, and then writes what the pool's decisions
//! ([`team_agents_core::browser_proxies::lease`]) say: the SQL here only reads
//! and writes. Lapsing expired proxies comes first, so each decision sees
//! everything committed before it and no replica's clock matters. Events
//! are stamped `clock_timestamp()` as they are written, so they sort in the
//! order they happened. The pool is a finite list Macro bought (tens to
//! hundreds of proxies), so it is read whole under the lock; the waiting
//! line and events are reached through their indexes.

use chrono::{DateTime, Utc};
use macro_kms::{KmsCiphertext, KmsKeyArn, SchemeVersion, SealedDirect};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use std::num::NonZeroU16;

use team_agents_core::browser_network::{Host, ProxyCountry, ProxyScheme};
use team_agents_core::browser_proxies::lease::{
    self, Assignment, CheckOutcome, CheckWeight, ComputerPause, FreeProxy, LeaseDecision,
    NewestEvent, Observation, PoolLease, PoolProxy, RenewalVerdict, RoundAction, StaleLease,
    Waiter,
};
use team_agents_core::browser_proxies::{
    BrowserNetworkEvent, BrowserNetworkEventKind, BrowserNetworkEventReason, BrowserProxyStore,
    CHECK_EVERY, CheckRecorded, EventCursor, ExistingProxy, HeldLease, ImportWrite,
    LEASE_STALE_AFTER, PoolCounts, ProxyAtGeneration, ProxyStatus, StoredProxy, runs_direct,
};

#[cfg(test)]
mod test;

/// The advisory lock every change to the pool's leases and line takes, so
/// they happen one at a time across replicas ("agentpxy" in ASCII).
pub const POOL_LOCK: i64 = 0x6167_656e_7470_7879;

/// A stored column whose value the domain doesn't know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
#[strum(serialize_all = "snake_case")]
pub enum StoredColumn {
    /// An agent's user id.
    UserId,
    /// A proxy's or an event's country.
    ProxyCountry,
    /// A proxy's scheme.
    ProxyScheme,
    /// A proxy's host.
    ProxyHost,
    /// A proxy's port.
    ProxyPort,
    /// A proxy's status.
    ProxyStatus,
    /// An event's kind.
    EventKind,
    /// An event's reason.
    EventReason,
}

/// Errors from the Postgres proxy pool.
#[derive(Debug, thiserror::Error)]
pub enum PgBrowserProxiesError {
    /// A query failed.
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    /// A stored value is not one the domain knows; names the column, never
    /// the value.
    #[error("a stored {0} is malformed")]
    Malformed(StoredColumn),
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

    /// Begin a change to the pool: take its lock, read the database's clock
    /// and the pool, and lapse proxies past their expiry.
    async fn begin_change(&self) -> Result<Change, PgBrowserProxiesError> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '10s'")
            .execute(&mut *transaction)
            .await?;
        // Waiters give their connection back soon in a burst.
        sqlx::query!("SET LOCAL lock_timeout = '2s'")
            .execute(&mut *transaction)
            .await?;
        sqlx::query!("SELECT pg_advisory_xact_lock($1)", POOL_LOCK)
            .execute(&mut *transaction)
            .await?;
        let now = sqlx::query_scalar!(r#"SELECT clock_timestamp() AS "now!""#)
            .fetch_one(&mut *transaction)
            .await?;
        let pool = read_pool(&mut transaction).await?;
        let mut change = Change {
            transaction,
            now,
            pool,
            lapsed: 0,
            entered_line: Vec::new(),
        };
        change.lapse_due().await?;
        Ok(change)
    }
}

impl PgBrowserProxyStore {
    /// The common renewal without the pool's lock: an agent leasing a
    /// usable proxy in its preferred country, renewed within
    /// [`LEASE_STALE_AFTER`] ([`LeaseAge::Fresh`]), keeps it
    /// ([`LeaseDecision::Keep`]), so only the stamps change. None when
    /// anything else may change, for the locked path. Each statement locks
    /// one row and commits on its own, so it never holds a teammate's row
    /// and a proxy's at once (the locked writers take proxy, then
    /// teammate). A sweep racing it is fenced by `lease_renewed_at`.
    async fn renew_fresh(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<HeldLease>, PgBrowserProxiesError> {
        let row = sqlx::query!(
            r#"
            UPDATE agent_browser_proxies p
            SET lease_renewed_at = clock_timestamp()
            WHERE p.lease_agent_id = $1
              AND p.status = 'healthy'
              AND p.country = (SELECT browser_proxy_country FROM team_agents WHERE user_id = $1)
              AND (p.expires_at IS NULL OR p.expires_at > clock_timestamp())
              AND p.lease_renewed_at > clock_timestamp() - $2::bigint * interval '1 second'
            RETURNING p.id, p.scheme, p.host, p.port, p.country,
                      p.credentials_ciphertext AS "credentials_ciphertext: KmsCiphertext",
                      p.kms_key_id AS "kms_key_id: KmsKeyArn",
                      p.encryption_version AS "encryption_version: SchemeVersion",
                      p.expires_at, p.generation,
                      clock_timestamp() AS "now!"
            "#,
            agent.as_ref(),
            LEASE_STALE_AFTER.num_seconds(),
        )
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            // Nothing kept: the locked path stamps the ask itself.
            return Ok(None);
        };
        let now = row.now;
        let lease = ProxyAtGeneration::try_from(ProxyRow {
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
        sqlx::query!(
            "UPDATE team_agents SET browser_network_asked_at = clock_timestamp() WHERE user_id = $1",
            agent.as_ref(),
        )
        .execute(&self.pool)
        .await?;
        Ok(Some(HeldLease {
            valid_for: lease::valid_for(lease.proxy.expires_at, now),
            lease,
        }))
    }
}

/// A change to the pool in progress, under its lock.
struct Change {
    transaction: Transaction<'static, Postgres>,
    /// The database's clock once the lock was held.
    now: DateTime<Utc>,
    /// The pool as read under the lock, kept in step with this change's
    /// writes.
    pool: Vec<PoolProxy>,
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
        if self.entered_line.is_empty() {
            self.transaction.commit().await?;
            return Ok(());
        }
        // Whoever got in line is served first if a proxy is free, so the
        // line never says none_free with one free and a lost lease's reason
        // carries to the next one.
        self.serve_line().await?;
        let event_ids: Vec<Uuid> = self.entered_line.iter().map(|_| Uuid::now_v7()).collect();
        let announced = sqlx::query_scalar!(
            r#"
            INSERT INTO agent_browser_network_events (id, agent_id, at, kind, reason)
            SELECT event.id, event.agent_id, clock_timestamp(), 'direct', 'none_free'
            FROM UNNEST($1::uuid[], $2::text[]) WITH ORDINALITY AS event (id, agent_id, position)
            JOIN team_agents t
              ON t.user_id = event.agent_id AND t.browser_proxy_waiting_since IS NOT NULL
            ORDER BY event.position
            RETURNING agent_id
            "#,
            &event_ids,
            &self.entered_line,
        )
        .fetch_all(&mut *self.transaction)
        .await?;
        self.transaction.commit().await?;
        // Said once each, after the event is committed.
        for agent in announced {
            runs_direct(&user_id(agent)?, BrowserNetworkEventReason::NoneFree);
        }
        Ok(())
    }

    /// Lapse the proxies past their expiry, end their leases and put those
    /// agents in line.
    async fn lapse_due(&mut self) -> Result<(), PgBrowserProxiesError> {
        let due: Vec<Uuid> = lease::round(&self.pool, self.now)
            .into_iter()
            .filter_map(|action| match action {
                RoundAction::Lapse(proxy_id) => Some(proxy_id),
                RoundAction::Stale(_) => None,
            })
            .collect();
        if due.is_empty() {
            return Ok(());
        }
        sqlx::query!(
            r#"
            UPDATE agent_browser_proxies
            SET status = 'lapsed', lease_agent_id = NULL, leased_at = NULL,
                lease_renewed_at = NULL
            WHERE id = ANY($1)
            "#,
            &due,
        )
        .execute(&mut *self.transaction)
        .await?;

        self.lapsed = count_rows(due.len());
        for proxy_id in due {
            let Some(proxy) = self.pool.iter_mut().find(|proxy| proxy.id == proxy_id) else {
                continue;
            };
            proxy.status = ProxyStatus::Lapsed;
            let Some(ended) = proxy.lease.take() else {
                continue;
            };
            self.end_lease(&ended.agent, proxy_id, BrowserNetworkEventReason::Lapsed)
                .await?;
        }
        Ok(())
    }

    /// After `agent`'s lease on `proxy_id` ended (already written): record
    /// it and put the agent in line.
    async fn end_lease(
        &mut self,
        agent: &MacroUserIdStr<'_>,
        proxy_id: Uuid,
        reason: BrowserNetworkEventReason,
    ) -> Result<(), PgBrowserProxiesError> {
        record_release(&mut self.transaction, agent.as_ref(), proxy_id, reason).await?;
        self.get_in_line(agent).await
    }

    /// Put `agent` in line at `now` unless it is already in line or leases a
    /// proxy.
    async fn get_in_line(
        &mut self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), PgBrowserProxiesError> {
        let entered = sqlx::query!(
            r#"
            UPDATE team_agents
            SET browser_proxy_waiting_since = $2
            WHERE user_id = $1
              AND browser_proxy_waiting_since IS NULL
              AND NOT EXISTS (SELECT 1 FROM agent_browser_proxies WHERE lease_agent_id = $1)
            "#,
            agent.as_ref(),
            self.now,
        )
        .execute(&mut *self.transaction)
        .await?;
        if entered.rows_affected() == 1 {
            self.entered_line.push(agent.as_ref().to_owned());
        }
        Ok(())
    }

    /// The free proxies now.
    fn free(&self) -> Vec<FreeProxy> {
        lease::free_proxies(&self.pool, self.now)
    }

    /// Serve the line: read as many asking waiters, in order, as proxies are
    /// free (an exhausted pool reads none), and lease what
    /// [`lease::serve_line`] assigns.
    async fn serve_line(&mut self) -> Result<Vec<Assignment>, PgBrowserProxiesError> {
        let free = self.free();
        if free.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query!(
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
                LIMIT $2
                -- Served as they are now: a country change or removal
                -- waits for this change, or is seen by it.
                FOR UPDATE OF t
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
            self.now - LEASE_STALE_AFTER,
            i64::try_from(free.len()).unwrap_or(i64::MAX),
        )
        .fetch_all(&mut *self.transaction)
        .await?;

        let waiters = rows
            .into_iter()
            .map(|row| {
                let newest = match row.newest_kind.as_deref().map(kind).transpose()? {
                    Some(kind) => Some(NewestEvent {
                        kind,
                        reason: row.newest_reason.as_deref().map(reason_of).transpose()?,
                    }),
                    None => None,
                };
                Ok(Waiter {
                    agent: user_id(row.user_id)?,
                    country: country(&row.browser_proxy_country)?,
                    last_proxy: row.browser_last_proxy_id,
                    newest,
                })
            })
            .collect::<Result<Vec<_>, PgBrowserProxiesError>>()?;

        let (assigned, _) = lease::serve_line(waiters, free);
        for assignment in &assigned {
            self.take_lease(&assignment.agent, assignment.proxy.id, assignment.moved_for)
                .await?;
        }
        Ok(assigned)
    }

    /// Lease `proxy_id` to `agent` at the proxy's next generation, take it
    /// out of line, and write the event (`moved` with `moved_for`, else
    /// `leased`).
    async fn take_lease(
        &mut self,
        agent: &MacroUserIdStr<'static>,
        proxy_id: Uuid,
        moved_for: Option<BrowserNetworkEventReason>,
    ) -> Result<(), PgBrowserProxiesError> {
        let event_kind = match moved_for {
            Some(_) => BrowserNetworkEventKind::Moved,
            None => BrowserNetworkEventKind::Leased,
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
            agent.as_ref(),
            proxy_id,
            self.now,
            Uuid::now_v7(),
            event_kind.to_string(),
            moved_for.map(|reason| reason.to_string()),
        )
        .execute(&mut *self.transaction)
        .await?;
        if let Some(proxy) = self.pool.iter_mut().find(|proxy| proxy.id == proxy_id) {
            proxy.lease = Some(PoolLease {
                agent: agent.clone(),
                renewed_at: self.now,
            });
            proxy.generation += 1;
        }
        Ok(())
    }

    /// End `agent`'s lease on `proxy_id` without putting it in line.
    async fn drop_lease(&mut self, proxy_id: Uuid) -> Result<(), PgBrowserProxiesError> {
        sqlx::query!(
            r#"
            UPDATE agent_browser_proxies
            SET lease_agent_id = NULL, leased_at = NULL, lease_renewed_at = NULL
            WHERE id = $1
            "#,
            proxy_id,
        )
        .execute(&mut *self.transaction)
        .await?;
        if let Some(proxy) = self.pool.iter_mut().find(|proxy| proxy.id == proxy_id) {
            proxy.lease = None;
        }
        Ok(())
    }
}

/// The whole pool, oldest first.
async fn read_pool(connection: &mut PgConnection) -> Result<Vec<PoolProxy>, PgBrowserProxiesError> {
    let rows = sqlx::query!(
        r#"
        SELECT id, country, status, expires_at, generation, lease_agent_id, lease_renewed_at
        FROM agent_browser_proxies
        ORDER BY created_at, id
        "#,
    )
    .fetch_all(connection)
    .await?;
    rows.into_iter()
        .map(|row| {
            let lease = match (row.lease_agent_id, row.lease_renewed_at) {
                (Some(agent), Some(renewed_at)) => Some(PoolLease {
                    agent: user_id(agent)?,
                    renewed_at,
                }),
                _ => None,
            };
            Ok(PoolProxy {
                id: row.id,
                country: country(&row.country)?,
                status: status(&row.status)?,
                expires_at: row.expires_at,
                generation: row.generation,
                lease,
            })
        })
        .collect()
}

fn user_id(raw: String) -> Result<MacroUserIdStr<'static>, PgBrowserProxiesError> {
    MacroUserIdStr::parse_from_str(&raw)
        .map(MacroUserIdStr::into_owned)
        .map_err(|_| PgBrowserProxiesError::Malformed(StoredColumn::UserId))
}

fn country(raw: &str) -> Result<ProxyCountry, PgBrowserProxiesError> {
    raw.parse()
        .map_err(|_| PgBrowserProxiesError::Malformed(StoredColumn::ProxyCountry))
}

fn status(raw: &str) -> Result<ProxyStatus, PgBrowserProxiesError> {
    raw.parse()
        .map_err(|_| PgBrowserProxiesError::Malformed(StoredColumn::ProxyStatus))
}

fn kind(raw: &str) -> Result<BrowserNetworkEventKind, PgBrowserProxiesError> {
    raw.parse()
        .map_err(|_| PgBrowserProxiesError::Malformed(StoredColumn::EventKind))
}

fn reason_of(raw: &str) -> Result<BrowserNetworkEventReason, PgBrowserProxiesError> {
    raw.parse()
        .map_err(|_| PgBrowserProxiesError::Malformed(StoredColumn::EventReason))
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
    credentials_ciphertext: KmsCiphertext,
    kms_key_id: KmsKeyArn,
    encryption_version: SchemeVersion,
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
                    .map_err(|_| PgBrowserProxiesError::Malformed(StoredColumn::ProxyScheme))?,
                host: row
                    .host
                    .parse::<Host>()
                    .map_err(|_| PgBrowserProxiesError::Malformed(StoredColumn::ProxyHost))?,
                port: u16::try_from(row.port)
                    .ok()
                    .and_then(NonZeroU16::new)
                    .ok_or(PgBrowserProxiesError::Malformed(StoredColumn::ProxyPort))?,
                country: country(&row.country)?,
                credentials: SealedDirect {
                    ciphertext: row.credentials_ciphertext,
                    kms_key_id: row.kms_key_id,
                    version: row.encryption_version,
                },
                expires_at: row.expires_at,
            },
            generation: row.generation,
        })
    }
}

/// Add `proxy`; false if one is already at its `host:port`.
async fn insert_add(
    connection: &mut PgConnection,
    proxy: &StoredProxy,
) -> Result<bool, PgBrowserProxiesError> {
    Ok(sqlx::query!(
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
        proxy.host.as_str(),
        i32::from(proxy.port.get()),
        proxy.country.to_string(),
        &proxy.credentials.ciphertext as &KmsCiphertext,
        &proxy.credentials.kms_key_id as &KmsKeyArn,
        proxy.credentials.version as SchemeVersion,
        proxy.expires_at,
    )
    .execute(connection)
    .await?
    .rows_affected()
        == 1)
}

/// Replace `proxy`'s sign-in, scheme, country and expiry if it is still at
/// `generation`, healthy again at the next one.
async fn write_replace(
    connection: &mut PgConnection,
    proxy: &StoredProxy,
    generation: i64,
) -> Result<bool, PgBrowserProxiesError> {
    Ok(sqlx::query!(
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
        &proxy.credentials.ciphertext as &KmsCiphertext,
        &proxy.credentials.kms_key_id as &KmsKeyArn,
        proxy.credentials.version as SchemeVersion,
        proxy.expires_at,
        generation,
    )
    .execute(connection)
    .await?
    .rows_affected()
        == 1)
}

/// Make bad proxy `proxy_id` healthy again if it is still bad at
/// `generation`.
async fn insert_revive(
    connection: &mut PgConnection,
    proxy_id: Uuid,
    generation: i64,
) -> Result<bool, PgBrowserProxiesError> {
    Ok(sqlx::query!(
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
    .execute(connection)
    .await?
    .rows_affected()
        == 1)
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

impl BrowserProxyStore for PgBrowserProxyStore {
    type Err = PgBrowserProxiesError;

    #[tracing::instrument(skip_all, fields(found = tracing::field::Empty), err)]
    async fn computer_for_key(
        &self,
        key_hash: team_agents_core::browser_network::key::BrowserNetworkKeyHash,
    ) -> Result<Option<team_agents_core::browser_proxies::ComputerCaller>, Self::Err> {
        // The agent's seat: a removed agent's row is gone, so its key with it.
        let found = sqlx::query!(
            r#"SELECT user_id, team_id FROM team_agents WHERE browser_network_key_hash = $1"#,
            key_hash.as_slice(),
        )
        .fetch_optional(&self.pool)
        .await?;
        tracing::Span::current().record("found", found.is_some());
        found
            .map(|row| {
                Ok(team_agents_core::browser_proxies::ComputerCaller {
                    agent: user_id(row.user_id)?,
                    team: row.team_id,
                })
            })
            .transpose()
    }

    #[tracing::instrument(skip_all, fields(kept = tracing::field::Empty), err)]
    async fn renew_kept(&self, agent: &MacroUserIdStr<'_>) -> Result<Option<HeldLease>, Self::Err> {
        let kept = self.renew_fresh(agent).await?;
        tracing::Span::current().record("kept", kept.is_some());
        Ok(kept)
    }

    async fn settle(
        &self,
        agent: &MacroUserIdStr<'_>,
        pause: ComputerPause,
    ) -> Result<Option<HeldLease>, Self::Err> {
        let mut change = self.begin_change().await?;
        let now = change.now;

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
        .fetch_optional(&mut *change.transaction)
        .await?
        else {
            change.finish().await?;
            return Ok(None);
        };
        let preferred = country(&preferred)?;

        // A bad or lapsed proxy's lease has already ended, so this is a
        // usable one.
        let held = |pool: &[PoolProxy]| {
            pool.iter()
                .find(|proxy| {
                    proxy
                        .lease
                        .as_ref()
                        .is_some_and(|lease| lease.agent.as_ref() == agent.as_ref())
                })
                .map(|proxy| {
                    (
                        proxy.id,
                        proxy.country,
                        proxy.lease.as_ref().map(|lease| lease.renewed_at),
                    )
                })
        };
        match held(&change.pool) {
            None => change.get_in_line(agent).await?,
            // Past the grace window no renewal keeps it: it ends, and the
            // agent gets in line like anyone else.
            // What the sweep would decide: a lease its computer let lapse
            // ends, and the agent gets in line like anyone else (it may get
            // the same proxy straight back, as a new lease).
            Some((proxy_id, _, Some(renewed_at))) => {
                match lease::renewal_verdict(lease::lease_age(renewed_at, now), pause) {
                    RenewalVerdict::Keep => {}
                    RenewalVerdict::End(reason) => {
                        change.drop_lease(proxy_id).await?;
                        change.end_lease(agent, proxy_id, reason).await?;
                    }
                }
            }
            Some((_, _, None)) => {}
        }
        let assigned = change.serve_line().await?;
        tracing::Span::current().record("assigned", assigned.len());

        // The line was served first, so a proxy still free in the agent's
        // country is owed to nobody ahead of it.
        let current = held(&change.pool);
        let decision = lease::settle(
            current.map(|(_, country, _)| country),
            preferred,
            &change.free(),
        );
        tracing::Span::current().record("decision", tracing::field::debug(decision));
        match (decision, current) {
            (LeaseDecision::Move(replacement), Some((current_id, _, _))) => {
                let agent = agent.clone().into_owned();
                change.drop_lease(current_id).await?;
                record_release(
                    &mut change.transaction,
                    agent.as_ref(),
                    current_id,
                    BrowserNetworkEventReason::Country,
                )
                .await?;
                change
                    .take_lease(
                        &agent,
                        replacement.id,
                        Some(BrowserNetworkEventReason::Country),
                    )
                    .await?;
            }
            (LeaseDecision::Move(_) | LeaseDecision::Keep | LeaseDecision::Wait, _) => {}
        }

        // The computer asked, so it is alive: whatever it leases now is
        // renewed.
        let lease = sqlx::query_as!(
            ProxyRow,
            r#"
            UPDATE agent_browser_proxies
            SET lease_renewed_at = $2
            WHERE lease_agent_id = $1
            RETURNING id, scheme, host, port, country,
                      credentials_ciphertext AS "credentials_ciphertext: KmsCiphertext",
                      kms_key_id AS "kms_key_id: KmsKeyArn",
                      encryption_version AS "encryption_version: SchemeVersion",
                      expires_at, generation
            "#,
            agent.as_ref(),
            now,
        )
        .fetch_optional(&mut *change.transaction)
        .await?;

        change.finish().await?;
        lease
            .map(|row| {
                let lease = ProxyAtGeneration::try_from(row)?;
                Ok(HeldLease {
                    valid_for: lease::valid_for(lease.proxy.expires_at, now),
                    lease,
                })
            })
            .transpose()
    }

    #[tracing::instrument(skip_all, fields(?observation, written = tracing::field::Empty), err)]
    async fn record_observation(
        &self,
        agent: &MacroUserIdStr<'_>,
        on: Option<(Uuid, i64)>,
        observation: Observation,
    ) -> Result<Option<NewestEvent>, Self::Err> {
        let mut transaction = self.pool.begin().await?;
        // One agent's events: its row serializes its own observations. Only
        // this row is locked.
        let found = sqlx::query_scalar!(
            "SELECT 1 AS \"found!\" FROM team_agents WHERE user_id = $1 FOR UPDATE",
            agent.as_ref(),
        )
        .fetch_optional(&mut *transaction)
        .await?;
        if found.is_none() {
            return Ok(None);
        }
        // Only about the lease the agent still holds: one it lost (it moved,
        // or the lease ended) is the past, and writes nothing. The lease is
        // read on its unique `lease_agent_id`.
        if let Some((proxy_id, generation)) = on {
            let holds = sqlx::query_scalar!(
                r#"
                SELECT EXISTS (
                    SELECT 1 FROM agent_browser_proxies
                    WHERE lease_agent_id = $1 AND id = $2 AND generation = $3
                ) AS "holds!"
                "#,
                agent.as_ref(),
                proxy_id,
                generation,
            )
            .fetch_one(&mut *transaction)
            .await?;
            if !holds {
                tracing::Span::current().record("written", false);
                return Ok(None);
            }
        }
        let fallback_id = match observation {
            Observation::Fallback { id, .. } => Some(id),
            Observation::Residential => None,
        };
        let recorded = match fallback_id {
            Some(id) => {
                sqlx::query_scalar!(
                    r#"
                    SELECT EXISTS (
                        SELECT 1 FROM agent_browser_network_events
                        WHERE agent_id = $1 AND fallback_id = $2
                    ) AS "recorded!"
                    "#,
                    agent.as_ref(),
                    id,
                )
                .fetch_one(&mut *transaction)
                .await?
            }
            None => false,
        };
        let newest = sqlx::query!(
            r#"
            SELECT kind, reason
            FROM agent_browser_network_events
            WHERE agent_id = $1
            ORDER BY at DESC, id DESC
            LIMIT 1
            "#,
            agent.as_ref(),
        )
        .fetch_optional(&mut *transaction)
        .await?
        .map(|row| {
            Ok::<_, PgBrowserProxiesError>(NewestEvent {
                kind: kind(&row.kind)?,
                reason: row.reason.as_deref().map(reason_of).transpose()?,
            })
        })
        .transpose()?;
        let written = lease::observation_event(newest, recorded, observation);
        if let Some(event) = written {
            sqlx::query!(
                r#"
                INSERT INTO agent_browser_network_events (id, agent_id, at, kind, reason, fallback_id)
                VALUES ($1, $2, clock_timestamp(), $3, $4, $5)
                ON CONFLICT (agent_id, fallback_id) WHERE fallback_id IS NOT NULL DO NOTHING
                "#,
                Uuid::now_v7(),
                agent.as_ref(),
                event.kind.to_string(),
                event.reason.map(|reason| reason.to_string()),
                fallback_id,
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        tracing::Span::current().record("written", written.is_some());
        Ok(written)
    }

    #[tracing::instrument(skip_all, err)]
    async fn lease_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ProxyAtGeneration>, Self::Err> {
        let row = sqlx::query_as!(
            ProxyRow,
            r#"
            SELECT id, scheme, host, port, country,
                   credentials_ciphertext AS "credentials_ciphertext: KmsCiphertext",
                   kms_key_id AS "kms_key_id: KmsKeyArn",
                   encryption_version AS "encryption_version: SchemeVersion",
                   expires_at, generation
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
    async fn assign_waiting(&self) -> Result<Vec<Assignment>, Self::Err> {
        let mut change = self.begin_change().await?;
        let assigned = change.serve_line().await?;
        change.finish().await?;
        tracing::Span::current().record("assigned", assigned.len());
        Ok(assigned)
    }

    /// Reads the pool without its lock: `release_stale` decides again
    /// against the row.
    #[tracing::instrument(skip_all, fields(leases = tracing::field::Empty), err)]
    async fn stale_leases(&self) -> Result<Vec<StaleLease>, Self::Err> {
        let mut connection = self.pool.acquire().await?;
        let now = sqlx::query_scalar!(r#"SELECT clock_timestamp() AS "now!""#)
            .fetch_one(&mut *connection)
            .await?;
        let pool = read_pool(&mut connection).await?;
        let leases: Vec<StaleLease> = lease::round(&pool, now)
            .into_iter()
            .filter_map(|action| match action {
                RoundAction::Stale(lease) => Some(lease),
                RoundAction::Lapse(_) => None,
            })
            .collect();
        tracing::Span::current().record("leases", leases.len());
        Ok(leases)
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
    async fn find(
        &self,
        host: &Host,
        port: NonZeroU16,
    ) -> Result<Option<ExistingProxy>, Self::Err> {
        let row = sqlx::query!(
            r#"
            SELECT id, scheme, host, port, country,
                   credentials_ciphertext AS "credentials_ciphertext: KmsCiphertext",
                   kms_key_id AS "kms_key_id: KmsKeyArn",
                   encryption_version AS "encryption_version: SchemeVersion",
                   expires_at, generation, status
            FROM agent_browser_proxies
            WHERE host = $1 AND port = $2
            "#,
            host.as_str(),
            i32::from(port.get()),
        )
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };
        let status = status(&row.status)?;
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
        let added = insert_add(&mut change.transaction, proxy).await?;
        change.finish().await?;
        Ok(added)
    }

    #[tracing::instrument(skip_all, fields(proxy_id = %proxy.id, generation), err)]
    async fn replace(&self, proxy: &StoredProxy, generation: i64) -> Result<bool, Self::Err> {
        let mut change = self.begin_change().await?;
        let replaced = write_replace(&mut change.transaction, proxy, generation).await?;
        change.finish().await?;
        Ok(replaced)
    }

    #[tracing::instrument(skip_all, fields(writes = writes.len(), assigned = tracing::field::Empty), err)]
    async fn apply_import(
        &self,
        writes: &[ImportWrite],
    ) -> Result<Option<Vec<Assignment>>, Self::Err> {
        let mut change = self.begin_change().await?;
        for write in writes {
            let applied = match write {
                ImportWrite::Unchanged {
                    proxy_id,
                    generation,
                    status,
                } => {
                    sqlx::query_scalar!(
                        r#"
                        SELECT EXISTS (
                            SELECT 1 FROM agent_browser_proxies
                            WHERE id = $1 AND generation = $2 AND status = $3
                        ) AS "same!"
                        "#,
                        proxy_id,
                        generation,
                        status.to_string(),
                    )
                    .fetch_one(&mut *change.transaction)
                    .await?
                }
                ImportWrite::Add(proxy) => insert_add(&mut change.transaction, proxy).await?,
                ImportWrite::Replace { proxy, generation } => {
                    write_replace(&mut change.transaction, proxy, *generation).await?
                }
                ImportWrite::Revive {
                    proxy_id,
                    generation,
                } => insert_revive(&mut change.transaction, *proxy_id, *generation).await?,
            };
            if !applied {
                // Another change won: nothing of this list is written.
                change.transaction.rollback().await?;
                return Ok(None);
            }
        }
        // The whole list is in the pool before the line is served from it,
        // and one listed already past its expiry lapses at once.
        change.pool = read_pool(&mut change.transaction).await?;
        change.lapse_due().await?;
        let assigned = change.serve_line().await?;
        change.finish().await?;
        tracing::Span::current().record("assigned", assigned.len());
        Ok(Some(assigned))
    }

    #[tracing::instrument(skip_all, fields(%proxy_id, generation), err)]
    async fn revive(&self, proxy_id: Uuid, generation: i64) -> Result<bool, Self::Err> {
        let mut change = self.begin_change().await?;
        let revived = insert_revive(&mut change.transaction, proxy_id, generation).await?;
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
                WHERE status IN ('healthy', 'bad')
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
            RETURNING p.id, p.scheme, p.host, p.port, p.country,
                      p.credentials_ciphertext AS "credentials_ciphertext: KmsCiphertext",
                      p.kms_key_id AS "kms_key_id: KmsKeyArn",
                      p.encryption_version AS "encryption_version: SchemeVersion",
                      p.expires_at, p.generation
            "#,
            CHECK_EVERY.num_seconds(),
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?;
        tracing::Span::current().record("claimed", rows.len());
        rows.into_iter().map(ProxyAtGeneration::try_from).collect()
    }

    #[tracing::instrument(skip_all, fields(%proxy_id, generation, passed, ?weight, outcome = tracing::field::Empty), err)]
    async fn record_check(
        &self,
        proxy_id: Uuid,
        generation: i64,
        holder: Option<&MacroUserIdStr<'_>>,
        passed: bool,
        weight: CheckWeight,
    ) -> Result<CheckRecorded, Self::Err> {
        let mut change = self.begin_change().await?;
        let now = change.now;

        // A check its holder asked for counts only while it still holds it:
        // a release clears the holder without a new generation.
        let Some(proxy) = sqlx::query!(
            r#"
            SELECT consecutive_failures, lease_agent_id, status
            FROM agent_browser_proxies
            WHERE id = $1 AND generation = $2 AND status IN ('healthy', 'bad')
              AND ($3::text IS NULL OR lease_agent_id = $3)
            "#,
            proxy_id,
            generation,
            holder.map(|holder| holder.as_ref()),
        )
        .fetch_optional(&mut *change.transaction)
        .await?
        else {
            change.finish().await?;
            return Ok(CheckRecorded::Superseded);
        };

        let outcome = lease::judge_check(
            status(&proxy.status)?,
            proxy.consecutive_failures,
            passed,
            weight,
        );
        tracing::Span::current().record("outcome", tracing::field::debug(outcome));
        let failures = match outcome {
            CheckOutcome::Passed => 0,
            CheckOutcome::Failed { failures } => failures,
            CheckOutcome::StillBad => proxy.consecutive_failures,
            CheckOutcome::Revived => {
                sqlx::query!(
                    r#"
                    UPDATE agent_browser_proxies
                    SET status = 'healthy', consecutive_failures = 0, last_checked_at = $2,
                        generation = generation + 1
                    WHERE id = $1
                    "#,
                    proxy_id,
                    now,
                )
                .execute(&mut *change.transaction)
                .await?;
                if let Some(proxy) = change.pool.iter_mut().find(|proxy| proxy.id == proxy_id) {
                    proxy.status = ProxyStatus::Healthy;
                    proxy.generation += 1;
                }
                // A proxy back in the pool serves the line.
                change.serve_line().await?;
                change.finish().await?;
                return Ok(CheckRecorded::Revived);
            }
            CheckOutcome::Bad { failures } => {
                return self
                    .mark_bad(change, proxy_id, failures, proxy.lease_agent_id)
                    .await;
            }
        };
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
        .execute(&mut *change.transaction)
        .await?;
        change.finish().await?;
        Ok(CheckRecorded::Counted)
    }

    #[tracing::instrument(skip_all, fields(lapsed = tracing::field::Empty), err)]
    async fn lapse(&self) -> Result<u32, Self::Err> {
        let mut change = self.begin_change().await?;
        let lapsed = change.lapsed;
        if !change.entered_line.is_empty() {
            change.serve_line().await?;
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
                    reason: row.reason.as_deref().map(reason_of).transpose()?,
                    country: row.country.as_deref().map(country).transpose()?,
                })
            })
            .collect()
    }
}

impl PgBrowserProxyStore {
    /// Make `proxy_id` bad with `failures` counted, end its lease, put that
    /// agent in line, and serve the line.
    async fn mark_bad(
        &self,
        mut change: Change,
        proxy_id: Uuid,
        failures: i16,
        holder: Option<String>,
    ) -> Result<CheckRecorded, PgBrowserProxiesError> {
        sqlx::query!(
            r#"
            UPDATE agent_browser_proxies
            SET status = 'bad',
                consecutive_failures = $2,
                last_checked_at = $3,
                lease_agent_id = NULL,
                leased_at = NULL,
                lease_renewed_at = NULL,
                generation = generation + 1
            WHERE id = $1
            "#,
            proxy_id,
            failures,
            change.now,
        )
        .execute(&mut *change.transaction)
        .await?;
        if let Some(proxy) = change.pool.iter_mut().find(|proxy| proxy.id == proxy_id) {
            proxy.status = ProxyStatus::Bad;
            proxy.lease = None;
            proxy.generation += 1;
        }

        let released = match holder {
            Some(agent) => {
                let agent = user_id(agent)?;
                change
                    .end_lease(&agent, proxy_id, BrowserNetworkEventReason::Bad)
                    .await?;
                Some(agent)
            }
            None => None,
        };
        change.serve_line().await?;
        change.finish().await?;
        Ok(CheckRecorded::MarkedBad { released })
    }
}
