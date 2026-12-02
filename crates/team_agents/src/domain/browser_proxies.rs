//! Macro's pool of residential proxies and the leases agents' browsers hold
//! on them.
//!
//! Each proxy is one exit IP the provider sold. An agent's computer leases
//! one while its browser runs and renews the lease every few minutes; the
//! lease ends when renewals stop (a crashed or lost computer after
//! [`LEASE_STALE_AFTER`], a computer asleep or stopped after
//! [`PAUSED_GRACE`]), when the agent is removed (the row's foreign key), or
//! when the proxy goes bad or lapses. The lease is the agent's, not its
//! computer's: a computer enrolled again or moved to another host keeps it. An
//! agent with no lease waits in line, oldest first; until a proxy frees up
//! its browser runs directly, in plain sight. Every change of lease is a
//! span and a log line, and the pool's counts are gauges.

use std::future::Future;

use chrono::{DateTime, Duration, Utc};
use entity_access::domain::models::{AdminTeamRole, EntityAccessReceipt, MemberTeamRole};
use macro_user_id::user_id::MacroUserIdStr;
use opentelemetry::global;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::browser_network::{
    AgentBrowserNetwork, DirectReason, LeaseRenewal, LeaseRenewed, ProxyCountry, ProxyFailed,
    ProxyScheme, ProxySecret, ProxyUpstream, RenewLease, bypass_hosts,
};
use super::models::{ComputerState, TeamAgentError};
use super::ports::{Computers, EnrollmentEnvironment, TeamAgentRepository};

mod list;
pub use list::{ProxyListError, parse_proxy_list};

#[cfg(test)]
mod test;

/// A lease not renewed for this long, on a computer that isn't asleep or
/// stopped, ends: its browser crashed or its computer is gone. The computer
/// renews every 5 minutes.
pub const LEASE_STALE_AFTER: Duration = Duration::minutes(15);

/// A computer asleep or stopped keeps its lease this long after its last
/// renewal, so a nap (overcommit relief hibernates idle computers) keeps
/// its IP.
pub const PAUSED_GRACE: Duration = Duration::hours(1);

/// How often each healthy proxy is checked.
pub const CHECK_EVERY: Duration = Duration::minutes(10);

/// Failed checks in a row that make a proxy bad.
pub const BAD_AFTER_FAILURES: i16 = 3;

/// The share of the pool leased at which the pool is running low.
pub const LOW_WATER: f64 = 0.8;

/// Most waiting agents one assignment serves.
const ASSIGN_LIMIT: u16 = 256;

/// Most events one page holds.
pub const MAX_EVENTS_PAGE: u16 = 100;

/// Most proxies one round checks.
const CHECK_LIMIT: u16 = 50;

/// A proxy's sign-in, decrypted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyCredentials {
    /// The username.
    pub username: ProxySecret,
    /// The password.
    pub password: ProxySecret,
}

/// A proxy's sign-in as stored: KMS ciphertext bound to the proxy's id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptedProxyCredentials {
    /// The KMS ciphertext of `username:password`.
    pub ciphertext: Vec<u8>,
    /// The KMS key that encrypted it.
    pub kms_key_id: String,
    /// The scheme that produced it.
    pub encryption_version: i16,
}

/// A proxy as the pool stores it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredProxy {
    /// Its id.
    pub id: Uuid,
    /// How to talk to it.
    pub scheme: ProxyScheme,
    /// Its host.
    pub host: String,
    /// Its port.
    pub port: u16,
    /// Where its exit IP is.
    pub country: ProxyCountry,
    /// Its sign-in.
    pub credentials: EncryptedProxyCredentials,
    /// When the provider stops serving it, if it said.
    pub expires_at: Option<DateTime<Utc>>,
}

/// A proxy read from a provider's list, to import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedProxy {
    /// How to talk to it.
    pub scheme: ProxyScheme,
    /// Its host.
    pub host: String,
    /// Its port.
    pub port: u16,
    /// Where its exit IP is.
    pub country: ProxyCountry,
    /// Its sign-in.
    pub credentials: ProxyCredentials,
    /// When the provider stops serving it, if it said.
    pub expires_at: Option<DateTime<Utc>>,
}

/// What importing a list did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// New proxies.
    pub added: u32,
    /// Proxies already in the pool whose sign-in, country or expiry changed
    /// (a rotated password); they are healthy again.
    pub rotated: u32,
    /// Proxies already in the pool, unchanged.
    pub unchanged: u32,
    /// Waiting agents that got a proxy afterwards.
    pub assigned: u32,
}

/// What happened to an agent's browser network, for its Activity.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::Display, strum::EnumString,
)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum BrowserNetworkEventKind {
    /// It leased a proxy: residential from now, exiting in `country`.
    Leased,
    /// It leased another proxy right after losing one (`reason`: its proxy
    /// went bad or lapsed, or it moved to its own country).
    Moved,
    /// Its lease ended (see the reason); it reads again or waits.
    Released,
    /// No proxy was free: its browser runs directly until one frees up.
    Direct,
}

/// Why an agent's browser network changed.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::Display, strum::EnumString,
)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum BrowserNetworkEventReason {
    /// The pool had no healthy proxy free.
    PoolEmpty,
    /// Moved to a proxy in the agent's own country.
    Country,
    /// Its proxy failed Macro's checks.
    Bad,
    /// Its proxy passed the provider's expiry.
    Lapsed,
    /// Its computer stopped renewing while not asleep (crashed, or gone).
    Stale,
    /// Its computer stayed asleep or stopped past [`PAUSED_GRACE`].
    PausedGrace,
}

/// One change of an agent's browser network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct BrowserNetworkEvent {
    /// Its id (v7), the cursor's tiebreak.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub id: Uuid,
    /// When.
    pub at: DateTime<Utc>,
    /// What.
    pub kind: BrowserNetworkEventKind,
    /// Why, when it says more than the kind.
    pub reason: Option<BrowserNetworkEventReason>,
    /// The exit country, for a lease.
    pub country: Option<ProxyCountry>,
}

/// Where a page of events continues: before this event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct EventCursor {
    /// The last event's time.
    pub at: DateTime<Utc>,
    /// The last event's id.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub id: Uuid,
}

/// A page of an agent's browser network events, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct BrowserNetworkEvents {
    /// The events.
    pub entries: Vec<BrowserNetworkEvent>,
    /// Where the next page starts, when there may be one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<EventCursor>,
}

/// A lease the pool holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lease {
    /// The agent holding it.
    pub agent: MacroUserIdStr<'static>,
    /// The proxy.
    pub proxy_id: Uuid,
    /// When its computer last renewed it.
    pub renewed_at: DateTime<Utc>,
}

/// What a proxy check changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckRecorded {
    /// Passed, or failed fewer than [`BAD_AFTER_FAILURES`] times in a row.
    Counted,
    /// The proxy is bad now; the agent that leased it, if any, lost the
    /// lease and waits for another.
    MarkedBad {
        /// The agent that leased it.
        released: Option<MacroUserIdStr<'static>>,
    },
}

/// The pool's counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PoolCounts {
    /// Healthy, unlapsed proxies.
    pub usable: u32,
    /// Of those, leased.
    pub leased: u32,
    /// Bad proxies.
    pub bad: u32,
    /// Proxies past their provider's expiry.
    pub lapsed: u32,
    /// Agents waiting for a proxy, browsing directly meanwhile.
    pub waiting: u32,
}

impl PoolCounts {
    /// Usable proxies nobody leases.
    pub fn free(&self) -> u32 {
        self.usable.saturating_sub(self.leased)
    }
}

/// What one round of the pool did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoundReport {
    /// Proxies that lapsed.
    pub lapsed: u32,
    /// Leases that ended for want of renewal.
    pub expired: u32,
    /// Proxies checked.
    pub checked: u32,
    /// Proxies that went bad.
    pub marked_bad: u32,
    /// Waiting agents that got a proxy.
    pub assigned: u32,
    /// The pool afterwards.
    pub counts: PoolCounts,
}

/// The pool's storage. Every change of a lease writes a
/// [`BrowserNetworkEvent`] for its agent in the same transaction: a lease
/// taken (`leased` with its country, or `moved` with the reason when the
/// agent's previous lease ended for `bad`, `lapsed` or `country` with no
/// lease in between), one ended (`released`, with why), and an agent put in
/// line (`direct`, `pool_empty`) when it wasn't already.
pub trait BrowserProxyStore: Send + Sync + 'static {
    /// Storage failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The healthy, unlapsed proxy `agent` leases, if any.
    fn lease_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<StoredProxy>, Self::Err>> + Send;

    /// Renew `agent`'s lease on `proxy_id`; false if it doesn't hold it.
    fn renew(
        &self,
        agent: &MacroUserIdStr<'_>,
        proxy_id: Uuid,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Put `agent` in line for a proxy, keeping its place if it already is.
    fn wait(
        &self,
        agent: &MacroUserIdStr<'_>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Lease free proxies to waiting agents, oldest first, at most `limit`:
    /// each gets a healthy, unlapsed proxy in its country if one is free,
    /// preferring the last one it held, else any free one. Agents and
    /// proxies another assignment holds are skipped (`SKIP LOCKED`), so two
    /// never lease one proxy. Returns who got which.
    fn assign_waiting(
        &self,
        now: DateTime<Utc>,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<(MacroUserIdStr<'static>, Uuid)>, Self::Err>> + Send;

    /// End `agent`'s lease for `reason`, keeping the proxy as its last one.
    /// Returns the proxy it held.
    fn release(
        &self,
        agent: &MacroUserIdStr<'_>,
        reason: BrowserNetworkEventReason,
    ) -> impl Future<Output = Result<Option<Uuid>, Self::Err>> + Send;

    /// Whether a healthy, unlapsed proxy in `country` is free.
    fn has_free(
        &self,
        country: ProxyCountry,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Leases last renewed before `renewed_before`.
    fn stale_leases(
        &self,
        renewed_before: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<Lease>, Self::Err>> + Send;

    /// End the lease for `reason` if it is still `lease` (renewed no later
    /// than then), so a renewal that raced the sweep keeps it. True if it
    /// ended.
    fn release_stale(
        &self,
        lease: &Lease,
        reason: BrowserNetworkEventReason,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// The proxy at `host:port`, whatever its status.
    fn find(
        &self,
        host: &str,
        port: u16,
    ) -> impl Future<Output = Result<Option<StoredProxy>, Self::Err>> + Send;

    /// Add a proxy.
    fn insert(&self, proxy: &StoredProxy) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Replace a proxy's sign-in, country and expiry, and make it healthy
    /// again with no failures counted. Its lease stays.
    fn replace(&self, proxy: &StoredProxy) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Healthy, unlapsed proxies last checked before `checked_before` (or
    /// never), at most `limit`.
    fn due_for_check(
        &self,
        checked_before: DateTime<Utc>,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<StoredProxy>, Self::Err>> + Send;

    /// Record a check of `proxy_id`: a pass clears its failures; a failure
    /// counts one, and the [`BAD_AFTER_FAILURES`]th in a row (or any, with
    /// `conclusive`) makes it bad, ends its lease and puts that agent in
    /// line.
    fn record_check(
        &self,
        proxy_id: Uuid,
        passed: bool,
        conclusive: bool,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<CheckRecorded, Self::Err>> + Send;

    /// Mark healthy proxies past their expiry lapsed, ending their leases and
    /// putting those agents in line. Returns the agents that lost a lease,
    /// and how many proxies lapsed.
    fn lapse(
        &self,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(u32, Vec<MacroUserIdStr<'static>>), Self::Err>> + Send;

    /// The pool's counts.
    fn counts(&self) -> impl Future<Output = Result<PoolCounts, Self::Err>> + Send;

    /// `agent`'s events, newest first, before `before`, at most `limit`.
    fn events(
        &self,
        agent: &MacroUserIdStr<'_>,
        before: Option<EventCursor>,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<BrowserNetworkEvent>, Self::Err>> + Send;
}

/// Encrypts and decrypts proxies' sign-ins, each bound to its proxy.
pub trait ProxyCredentialsCipher: Send + Sync + 'static {
    /// KMS or encoding failure; says nothing of the plaintext.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Encrypt `credentials` for `proxy_id`.
    fn encrypt(
        &self,
        proxy_id: Uuid,
        credentials: &ProxyCredentials,
    ) -> impl Future<Output = Result<EncryptedProxyCredentials, Self::Err>> + Send;

    /// Decrypt `proxy_id`'s sign-in.
    fn decrypt(
        &self,
        proxy_id: Uuid,
        encrypted: &EncryptedProxyCredentials,
    ) -> impl Future<Output = Result<ProxyCredentials, Self::Err>> + Send;
}

/// Checks a proxy from Macro's side.
pub trait ProxyProber: Send + Sync + 'static {
    /// Whether a tunnel through `upstream` reaches Macro's gateway.
    fn passes(&self, upstream: &ProxyUpstream) -> impl Future<Output = bool> + Send;
}

/// The pool, for agents' computers and for operators.
pub trait BrowserProxyService: Send + Sync + 'static {
    /// The calling agent's browser network: its lease (taken now if a proxy
    /// is free, in line otherwise), or direct while it waits. Refused for an
    /// account that isn't an agent of the receipt's team.
    fn own_network(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<AgentBrowserNetwork, TeamAgentError>> + Send;

    /// The computer renews the lease its browser runs on (or, browsing
    /// directly, asks whether a proxy freed up).
    fn renew(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
        renewal: RenewLease,
    ) -> impl Future<Output = Result<LeaseRenewed, TeamAgentError>> + Send;

    /// The computer reports its proxy failing: Macro checks it at once, and
    /// a failed check makes it bad and moves the agent to another proxy. The
    /// agent alone can't make a proxy bad.
    fn report_failed(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
        failed: ProxyFailed,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// Add or update proxies from a provider's list, then serve the line.
    fn import(
        &self,
        proxies: Vec<ImportedProxy>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<ImportReport, TeamAgentError>> + Send;

    /// One round of upkeep: lapse expired proxies, end unrenewed leases,
    /// check proxies, serve the line, and report the pool.
    fn round(
        &self,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<RoundReport, TeamAgentError>> + Send;

    /// The pool's counts.
    fn counts(&self) -> impl Future<Output = Result<PoolCounts, TeamAgentError>> + Send;

    /// An agent's browser network events, newest first, before `before`, at
    /// most `limit` (up to [`MAX_EVENTS_PAGE`]): for its Activity, to a team
    /// admin or owner of its team (404 for an agent of another team).
    fn events(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        before: Option<EventCursor>,
        limit: u16,
    ) -> impl Future<Output = Result<BrowserNetworkEvents, TeamAgentError>> + Send;
}

/// The pool over its ports.
pub struct BrowserProxyServiceImpl<Store, Cipher, Prober, Agents, Computer, Env> {
    store: Store,
    cipher: Cipher,
    prober: Prober,
    agents: Agents,
    computers: Computer,
    environment: Env,
}

impl<Store, Cipher, Prober, Agents, Computer, Env>
    BrowserProxyServiceImpl<Store, Cipher, Prober, Agents, Computer, Env>
{
    /// Build the pool service.
    pub fn new(
        store: Store,
        cipher: Cipher,
        prober: Prober,
        agents: Agents,
        computers: Computer,
        environment: Env,
    ) -> Self {
        Self {
            store,
            cipher,
            prober,
            agents,
            computers,
            environment,
        }
    }
}

fn caller(
    receipt: &EntityAccessReceipt<MemberTeamRole>,
) -> Result<(MacroUserIdStr<'static>, Uuid), TeamAgentError> {
    let agent = receipt
        .acting_user_id()
        .cloned()
        .ok_or(TeamAgentError::NotEnabled)?;
    let team = Uuid::parse_str(&receipt.entity().entity_id).map_err(TeamAgentError::internal)?;
    Ok((agent, team))
}

fn telemetry_id(agent: &MacroUserIdStr<'_>) -> String {
    agent_credentials::telemetry_id(agent.as_ref())
}

/// Gauge the pool (`agent_browser_proxy.*`) and say when it runs out or
/// low: the monitors in `infra/stacks/monitoring` read these lines.
fn report_pool(counts: PoolCounts) {
    let meter = global::meter("team_agents");
    for (name, value) in [
        ("agent_browser_proxy.usable", counts.usable),
        ("agent_browser_proxy.leased", counts.leased),
        ("agent_browser_proxy.free", counts.free()),
        ("agent_browser_proxy.bad", counts.bad),
        ("agent_browser_proxy.lapsed", counts.lapsed),
        ("agent_browser_proxy.waiting", counts.waiting),
    ] {
        meter.u64_gauge(name).build().record(u64::from(value), &[]);
    }

    let fields = (counts.waiting, counts.free(), counts.leased, counts.usable);
    if counts.waiting > 0 || counts.free() == 0 {
        tracing::error!(
            waiting = fields.0,
            free = fields.1,
            bound = fields.2,
            total = fields.3,
            "agent browser proxy pool exhausted"
        );
    } else if f64::from(counts.leased) >= LOW_WATER * f64::from(counts.usable) {
        tracing::warn!(
            waiting = fields.0,
            free = fields.1,
            bound = fields.2,
            total = fields.3,
            "agent browser proxy pool running low"
        );
    }
}

impl<Store, Cipher, Prober, Agents, Computer, Env>
    BrowserProxyServiceImpl<Store, Cipher, Prober, Agents, Computer, Env>
where
    Store: BrowserProxyStore,
    Cipher: ProxyCredentialsCipher,
    Prober: ProxyProber,
    Agents: TeamAgentRepository,
    Computer: Computers,
    Env: EnrollmentEnvironment,
{
    /// The agent's preferred country, checking it is an agent of `team`.
    async fn preferred_country(
        &self,
        agent: &MacroUserIdStr<'_>,
        team: Uuid,
    ) -> Result<ProxyCountry, TeamAgentError> {
        let record = self
            .agents
            .get(agent)
            .await
            .map_err(TeamAgentError::internal)?
            .filter(|record| record.team_id == team)
            .ok_or(TeamAgentError::NotFound)?;
        Ok(record.browser_country)
    }

    async fn upstream(&self, proxy: &StoredProxy) -> Result<ProxyUpstream, TeamAgentError> {
        let credentials = self
            .cipher
            .decrypt(proxy.id, &proxy.credentials)
            .await
            .map_err(TeamAgentError::internal)?;
        Ok(ProxyUpstream {
            scheme: proxy.scheme,
            host: proxy.host.clone(),
            port: proxy.port,
            username: credentials.username,
            password: credentials.password,
        })
    }

    async fn assign(&self, now: DateTime<Utc>) -> Result<u32, TeamAgentError> {
        let assigned = self
            .store
            .assign_waiting(now, ASSIGN_LIMIT)
            .await
            .map_err(TeamAgentError::internal)?;
        for (agent, proxy_id) in &assigned {
            tracing::info!(
                agent_user_id = %telemetry_id(agent),
                %proxy_id,
                "agent browser proxy leased"
            );
        }
        Ok(u32::try_from(assigned.len()).unwrap_or(u32::MAX))
    }

    /// The agent's lease, after moving it to its preferred country when it
    /// runs elsewhere and a proxy there is free, and after taking one in
    /// line when it has none.
    async fn settle_lease(
        &self,
        agent: &MacroUserIdStr<'_>,
        preferred: ProxyCountry,
        now: DateTime<Utc>,
    ) -> Result<Option<StoredProxy>, TeamAgentError> {
        let lease = self
            .store
            .lease_of(agent)
            .await
            .map_err(TeamAgentError::internal)?;

        if let Some(proxy) = &lease {
            let elsewhere = proxy.country != preferred;
            if !elsewhere {
                return Ok(lease);
            }
            let free_there = self
                .store
                .has_free(preferred)
                .await
                .map_err(TeamAgentError::internal)?;
            if !free_there {
                return Ok(lease);
            }
            self.store
                .release(agent, BrowserNetworkEventReason::Country)
                .await
                .map_err(TeamAgentError::internal)?;
            tracing::info!(
                agent_user_id = %telemetry_id(agent),
                proxy_id = %proxy.id,
                from = %proxy.country,
                to = %preferred,
                "agent browser proxy released for the agent's country"
            );
        }

        self.store
            .wait(agent, now)
            .await
            .map_err(TeamAgentError::internal)?;
        self.assign(now).await?;
        self.store
            .lease_of(agent)
            .await
            .map_err(TeamAgentError::internal)
    }
}

impl<Store, Cipher, Prober, Agents, Computer, Env> BrowserProxyService
    for BrowserProxyServiceImpl<Store, Cipher, Prober, Agents, Computer, Env>
where
    Store: BrowserProxyStore,
    Cipher: ProxyCredentialsCipher,
    Prober: ProxyProber,
    Agents: TeamAgentRepository,
    Computer: Computers,
    Env: EnrollmentEnvironment,
{
    #[tracing::instrument(
        name = "team_agents.browser_network",
        skip_all,
        fields(
            agent_user_id = tracing::field::Empty,
            browser_network = tracing::field::Empty,
            proxy_id = tracing::field::Empty,
            browser_proxy_country = tracing::field::Empty,
        ),
        err
    )]
    async fn own_network(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<AgentBrowserNetwork, TeamAgentError> {
        let (agent, team) = caller(&receipt)?;
        let span = tracing::Span::current();
        span.record("agent_user_id", telemetry_id(&agent));
        let preferred = self.preferred_country(&agent, team).await?;
        let now = Utc::now();

        let Some(proxy) = self.settle_lease(&agent, preferred, now).await? else {
            span.record("browser_network", "direct");
            tracing::warn!(
                agent_user_id = %telemetry_id(&agent),
                "agent browser runs direct: no residential IP free"
            );
            return Ok(AgentBrowserNetwork::Direct {
                reason: DirectReason::NoResidentialIp,
            });
        };

        self.store
            .renew(&agent, proxy.id, now)
            .await
            .map_err(TeamAgentError::internal)?;
        span.record("browser_network", "residential");
        span.record("proxy_id", tracing::field::display(proxy.id));
        span.record(
            "browser_proxy_country",
            tracing::field::display(proxy.country),
        );
        let addresses = self.environment.environment()?;
        Ok(AgentBrowserNetwork::Residential {
            proxy_id: proxy.id,
            country: proxy.country,
            time_zone: proxy.country.time_zone().to_owned(),
            locale: proxy.country.locale().to_owned(),
            upstream: self.upstream(&proxy).await?,
            bypass: bypass_hosts(&addresses),
        })
    }

    #[tracing::instrument(
        name = "team_agents.browser_network.renew",
        skip_all,
        fields(
            agent_user_id = tracing::field::Empty,
            proxy_id = ?renewal.proxy_id,
            lease = tracing::field::Empty,
        ),
        err
    )]
    async fn renew(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
        renewal: RenewLease,
    ) -> Result<LeaseRenewed, TeamAgentError> {
        let (agent, team) = caller(&receipt)?;
        let span = tracing::Span::current();
        span.record("agent_user_id", telemetry_id(&agent));
        let preferred = self.preferred_country(&agent, team).await?;
        let now = Utc::now();

        let lease = self.settle_lease(&agent, preferred, now).await?;

        // A computer still on another proxy, or direct while it waits for
        // a quiet moment to switch, is alive: its new lease is renewed too,
        // so the wait never loses it.
        if let Some(proxy) = &lease {
            self.store
                .renew(&agent, proxy.id, now)
                .await
                .map_err(TeamAgentError::internal)?;
        }
        let renewed = match (lease, renewal.proxy_id) {
            (Some(proxy), Some(running)) if proxy.id == running => LeaseRenewal::Kept,
            (Some(_), _) => LeaseRenewal::Changed,
            (None, _) => LeaseRenewal::None,
        };
        span.record("lease", tracing::field::display(renewed));
        if renewed != LeaseRenewal::Kept {
            tracing::info!(
                agent_user_id = %telemetry_id(&agent),
                lease = %renewed,
                "agent browser proxy lease changed"
            );
        }
        Ok(LeaseRenewed { lease: renewed })
    }

    #[tracing::instrument(
        name = "team_agents.browser_network.failed",
        skip_all,
        fields(agent_user_id = tracing::field::Empty, proxy_id = %failed.proxy_id, passed = tracing::field::Empty),
        err
    )]
    async fn report_failed(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
        failed: ProxyFailed,
    ) -> Result<(), TeamAgentError> {
        let (agent, team) = caller(&receipt)?;
        let span = tracing::Span::current();
        span.record("agent_user_id", telemetry_id(&agent));
        self.preferred_country(&agent, team).await?;

        // Only the agent's own proxy, and only Macro's own check decides.
        let Some(proxy) = self
            .store
            .lease_of(&agent)
            .await
            .map_err(TeamAgentError::internal)?
            .filter(|proxy| proxy.id == failed.proxy_id)
        else {
            return Ok(());
        };
        let passed = self.prober.passes(&self.upstream(&proxy).await?).await;
        span.record("passed", passed);
        let now = Utc::now();
        let recorded = self
            .store
            .record_check(proxy.id, passed, true, now)
            .await
            .map_err(TeamAgentError::internal)?;
        if let CheckRecorded::MarkedBad { .. } = recorded {
            tracing::warn!(proxy_id = %proxy.id, "agent browser proxy marked bad");
            self.assign(now).await?;
        }
        Ok(())
    }

    #[tracing::instrument(name = "team_agents.browser_proxies.import", skip_all, fields(proxies = proxies.len()), err)]
    async fn import(
        &self,
        proxies: Vec<ImportedProxy>,
        now: DateTime<Utc>,
    ) -> Result<ImportReport, TeamAgentError> {
        let mut report = ImportReport::default();
        for imported in proxies {
            let existing = self
                .store
                .find(&imported.host, imported.port)
                .await
                .map_err(TeamAgentError::internal)?;

            let Some(existing) = existing else {
                let id = Uuid::now_v7();
                let credentials = self
                    .cipher
                    .encrypt(id, &imported.credentials)
                    .await
                    .map_err(TeamAgentError::internal)?;
                self.store
                    .insert(&StoredProxy {
                        id,
                        scheme: imported.scheme,
                        host: imported.host,
                        port: imported.port,
                        country: imported.country,
                        credentials,
                        expires_at: imported.expires_at,
                    })
                    .await
                    .map_err(TeamAgentError::internal)?;
                report.added += 1;
                continue;
            };

            // Ciphertexts differ every time, so compare the plaintext.
            let current = self
                .cipher
                .decrypt(existing.id, &existing.credentials)
                .await
                .map_err(TeamAgentError::internal)?;
            let same = current == imported.credentials
                && existing.scheme == imported.scheme
                && existing.country == imported.country
                && existing.expires_at == imported.expires_at;
            if same {
                report.unchanged += 1;
                continue;
            }
            let credentials = self
                .cipher
                .encrypt(existing.id, &imported.credentials)
                .await
                .map_err(TeamAgentError::internal)?;
            self.store
                .replace(&StoredProxy {
                    id: existing.id,
                    scheme: imported.scheme,
                    host: existing.host,
                    port: existing.port,
                    country: imported.country,
                    credentials,
                    expires_at: imported.expires_at,
                })
                .await
                .map_err(TeamAgentError::internal)?;
            report.rotated += 1;
        }
        report.assigned = self.assign(now).await?;
        tracing::info!(
            added = report.added,
            rotated = report.rotated,
            unchanged = report.unchanged,
            assigned = report.assigned,
            "agent browser proxies imported"
        );
        Ok(report)
    }

    #[tracing::instrument(
        name = "team_agents.browser_proxies.round",
        skip_all,
        fields(lapsed, expired, checked, marked_bad, assigned, waiting),
        err
    )]
    async fn round(&self, now: DateTime<Utc>) -> Result<RoundReport, TeamAgentError> {
        let mut report = RoundReport::default();

        let (lapsed, _) = self
            .store
            .lapse(now)
            .await
            .map_err(TeamAgentError::internal)?;
        report.lapsed = lapsed;

        // A lease past its renewal ends, unless its computer is asleep or
        // stopped and within the grace window.
        for lease in self
            .store
            .stale_leases(now - LEASE_STALE_AFTER)
            .await
            .map_err(TeamAgentError::internal)?
        {
            let paused = self.paused(&lease.agent).await?;
            let within_grace = lease.renewed_at > now - PAUSED_GRACE;
            if paused && within_grace {
                continue;
            }
            let reason = if paused {
                BrowserNetworkEventReason::PausedGrace
            } else {
                BrowserNetworkEventReason::Stale
            };
            let ended = self
                .store
                .release_stale(&lease, reason)
                .await
                .map_err(TeamAgentError::internal)?;
            if ended {
                report.expired += 1;
                tracing::info!(
                    agent_user_id = %telemetry_id(&lease.agent),
                    proxy_id = %lease.proxy_id,
                    paused,
                    "agent browser proxy lease expired"
                );
            }
        }

        for proxy in self
            .store
            .due_for_check(now - CHECK_EVERY, CHECK_LIMIT)
            .await
            .map_err(TeamAgentError::internal)?
        {
            let passed = self.prober.passes(&self.upstream(&proxy).await?).await;
            report.checked += 1;
            let recorded = self
                .store
                .record_check(proxy.id, passed, false, now)
                .await
                .map_err(TeamAgentError::internal)?;
            if let CheckRecorded::MarkedBad { .. } = recorded {
                report.marked_bad += 1;
                tracing::warn!(proxy_id = %proxy.id, "agent browser proxy marked bad");
            }
        }

        report.assigned = self.assign(now).await?;
        report.counts = self
            .store
            .counts()
            .await
            .map_err(TeamAgentError::internal)?;
        report_pool(report.counts);

        let span = tracing::Span::current();
        span.record("lapsed", report.lapsed);
        span.record("expired", report.expired);
        span.record("checked", report.checked);
        span.record("marked_bad", report.marked_bad);
        span.record("assigned", report.assigned);
        span.record("waiting", report.counts.waiting);
        Ok(report)
    }

    async fn counts(&self) -> Result<PoolCounts, TeamAgentError> {
        self.store.counts().await.map_err(TeamAgentError::internal)
    }

    #[tracing::instrument(
        name = "team_agents.browser_network.events",
        skip_all,
        fields(agent_user_id = %telemetry_id(agent), limit),
        err
    )]
    async fn events(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        before: Option<EventCursor>,
        limit: u16,
    ) -> Result<BrowserNetworkEvents, TeamAgentError> {
        let team =
            Uuid::parse_str(&receipt.entity().entity_id).map_err(TeamAgentError::internal)?;
        self.preferred_country(agent, team).await?;
        let limit = limit.clamp(1, MAX_EVENTS_PAGE);
        let entries = self
            .store
            .events(agent, before, limit)
            .await
            .map_err(TeamAgentError::internal)?;
        let full = entries.len() == usize::from(limit);
        let next_cursor = entries.last().filter(|_| full).map(|event| EventCursor {
            at: event.at,
            id: event.id,
        });
        Ok(BrowserNetworkEvents {
            entries,
            next_cursor,
        })
    }
}

impl<Store, Cipher, Prober, Agents, Computer, Env>
    BrowserProxyServiceImpl<Store, Cipher, Prober, Agents, Computer, Env>
where
    Agents: TeamAgentRepository,
    Computer: Computers,
{
    /// Whether the agent's computer is asleep, stopped or waking, so its
    /// lease keeps the grace window. An agent with no record or computer
    /// isn't paused: its lease ends.
    async fn paused(&self, agent: &MacroUserIdStr<'_>) -> Result<bool, TeamAgentError> {
        let Some(record) = self
            .agents
            .get(agent)
            .await
            .map_err(TeamAgentError::internal)?
        else {
            return Ok(false);
        };
        let Some(computer) = self
            .computers
            .computer_for_agent(record.team_id, agent)
            .await?
        else {
            return Ok(false);
        };
        let state = self.computers.state(record.team_id, computer).await?;
        Ok(matches!(state, ComputerState::Paused))
    }
}
