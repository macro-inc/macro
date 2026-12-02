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
//! its browser runs directly, in plain sight. Every lease carries its
//! proxy's generation, so a computer, a check or an import acting on an
//! older one is told or ignored. Every change of lease is a span and a log
//! line, and the pool's counts are gauges.

use std::future::Future;

use chrono::Duration;
use entity_access::domain::models::{AdminTeamRole, EntityAccessReceipt, MemberTeamRole};
use futures::StreamExt;
use macro_user_id::user_id::MacroUserIdStr;
use opentelemetry::global;
use uuid::Uuid;

use super::browser_network::{
    AgentBrowserNetwork, DirectReason, LeaseRenewal, LeaseRenewed, ProxyFailed, ProxyUpstream,
    RenewLease, bypass_hosts,
};
use super::models::{ComputerState, TeamAgentError, TeamAgentRecord};
use super::ports::{Computers, EnrollmentEnvironment, TeamAgentRepository};

mod list;
mod models;
mod ports;
pub use list::{ProxyListError, parse_proxy_list};
pub use models::{
    BrowserNetworkEvent, BrowserNetworkEventKind, BrowserNetworkEventReason, BrowserNetworkEvents,
    CheckRecorded, EncryptedProxyCredentials, EventCursor, ExistingProxy, ImportReport,
    ImportedProxy, PoolCounts, ProxyAtGeneration, ProxyCredentials, ProxyStatus, RoundReport,
    StaleLease, StoredProxy,
};
pub use ports::{BrowserProxyStore, ProxyCredentialsCipher, ProxyProber};

#[cfg(test)]
mod test;

/// A lease not renewed for this long, on a computer that isn't asleep or
/// stopped, ends: its browser crashed or its computer is gone. A waiter
/// whose computer hasn't asked for this long keeps its place but isn't
/// served. The computer renews every 5 minutes.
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

/// Most events one page holds.
pub const MAX_EVENTS_PAGE: u16 = 100;

/// Most proxies one round checks.
const CHECK_LIMIT: u16 = 50;

/// Checks one round runs at once; each is bounded in time by the prober.
const CHECK_CONCURRENCY: usize = 8;

/// Times one proxy's import is tried when another change to it wins.
const IMPORT_ATTEMPTS: u8 = 3;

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
    /// agent alone can't make a proxy bad, and a report for a lease it no
    /// longer holds (another proxy or generation) is ignored.
    fn report_failed(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
        failed: ProxyFailed,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// Add or update proxies from a provider's list, then serve the line.
    fn import(
        &self,
        proxies: Vec<ImportedProxy>,
    ) -> impl Future<Output = Result<ImportReport, TeamAgentError>> + Send;

    /// Serve the whole line now. How many got a proxy.
    fn drain(&self) -> impl Future<Output = Result<u32, TeamAgentError>> + Send;

    /// One round of upkeep: lapse expired proxies, end unrenewed leases,
    /// check proxies, serve the line, and report the pool. Each step runs
    /// even when an earlier one failed; failures are logged and counted.
    fn round(&self) -> impl Future<Output = RoundReport> + Send;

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

/// What importing one proxy did.
enum Imported {
    Added,
    Rotated,
    Revived,
    Unchanged,
}

/// Another change to a proxy kept winning over the import's.
#[derive(Debug, thiserror::Error)]
#[error("a proxy kept changing during its import; import the list again")]
struct ImportContended;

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

fn count(items: usize) -> u32 {
    u32::try_from(items).unwrap_or(u32::MAX)
}

/// Gauge the pool (`agent_browser_proxy.*`) and say when it runs out or
/// low: the monitors in `infra/stacks/monitoring` read these lines.
/// Exhausted means agents whose computers are asking browse directly for
/// want of a proxy (the line was just served, so none is free for them);
/// running low means most of the pool is leased, or none is free though
/// nobody waits yet.
fn report_pool(counts: PoolCounts) {
    let meter = global::meter("team_agents");
    for (name, value) in [
        ("agent_browser_proxy.usable", counts.usable),
        ("agent_browser_proxy.leased", counts.leased),
        ("agent_browser_proxy.free", counts.free()),
        ("agent_browser_proxy.bad", counts.bad),
        ("agent_browser_proxy.lapsed", counts.lapsed),
        ("agent_browser_proxy.waiting", counts.waiting),
        ("agent_browser_proxy.waiting_asking", counts.waiting_asking),
    ] {
        meter.u64_gauge(name).build().record(u64::from(value), &[]);
    }

    let mostly_leased = f64::from(counts.leased) >= LOW_WATER * f64::from(counts.usable);
    if counts.waiting_asking > 0 {
        tracing::error!(
            waiting = counts.waiting,
            waiting_asking = counts.waiting_asking,
            free = counts.free(),
            leased = counts.leased,
            usable = counts.usable,
            "agent browser proxy pool exhausted"
        );
    } else if mostly_leased || counts.free() == 0 {
        tracing::warn!(
            waiting = counts.waiting,
            waiting_asking = counts.waiting_asking,
            free = counts.free(),
            leased = counts.leased,
            usable = counts.usable,
            "agent browser proxy pool running low"
        );
    }
}

/// Log a round's failed step or item and count it; the round goes on.
fn round_failed(report: &mut RoundReport, step: &'static str, error: &TeamAgentError) {
    report.errors += 1;
    tracing::error!(step, error = ?error, "agent browser proxy round step failed");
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
    /// The agent's record, checking it is an agent of `team`.
    async fn agent_of_team(
        &self,
        agent: &MacroUserIdStr<'_>,
        team: Uuid,
    ) -> Result<TeamAgentRecord, TeamAgentError> {
        self.agents
            .get(agent)
            .await
            .map_err(TeamAgentError::internal)?
            .filter(|record| record.team_id == team)
            .ok_or(TeamAgentError::NotFound)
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

    async fn assign(&self) -> Result<u32, TeamAgentError> {
        let assigned = self
            .store
            .assign_waiting()
            .await
            .map_err(TeamAgentError::internal)?;
        for (agent, proxy_id) in &assigned {
            tracing::info!(
                agent_user_id = %telemetry_id(agent),
                %proxy_id,
                "agent browser proxy leased"
            );
        }
        Ok(count(assigned.len()))
    }

    /// Add `imported`, or bring the proxy at its `host:port` up to date.
    /// Each write is conditional on what was read, so a concurrent import
    /// or lease change makes it read again.
    async fn import_one(&self, imported: &ImportedProxy) -> Result<Imported, TeamAgentError> {
        for _ in 0..IMPORT_ATTEMPTS {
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
                let added = self
                    .store
                    .add(&StoredProxy {
                        id,
                        scheme: imported.scheme,
                        host: imported.host.clone(),
                        port: imported.port,
                        country: imported.country,
                        credentials,
                        expires_at: imported.expires_at,
                    })
                    .await
                    .map_err(TeamAgentError::internal)?;
                if added {
                    return Ok(Imported::Added);
                }
                continue;
            };

            let ExistingProxy { current, status } = existing;
            // Ciphertexts differ every time, so compare the plaintext.
            let stored_credentials = self
                .cipher
                .decrypt(current.proxy.id, &current.proxy.credentials)
                .await
                .map_err(TeamAgentError::internal)?;
            let same = stored_credentials == imported.credentials
                && current.proxy.scheme == imported.scheme
                && current.proxy.country == imported.country
                && current.proxy.expires_at == imported.expires_at;

            if same && status != ProxyStatus::Bad {
                return Ok(Imported::Unchanged);
            }

            // Listing a bad proxy again as it is means the operator vouches
            // for it: healthy again, and checked like any other.
            if same {
                let revived = self
                    .store
                    .revive(current.proxy.id, current.generation)
                    .await
                    .map_err(TeamAgentError::internal)?;
                if revived {
                    return Ok(Imported::Revived);
                }
                continue;
            }

            let credentials = self
                .cipher
                .encrypt(current.proxy.id, &imported.credentials)
                .await
                .map_err(TeamAgentError::internal)?;
            let replaced = self
                .store
                .replace(
                    &StoredProxy {
                        id: current.proxy.id,
                        scheme: imported.scheme,
                        host: current.proxy.host,
                        port: current.proxy.port,
                        country: imported.country,
                        credentials,
                        expires_at: imported.expires_at,
                    },
                    current.generation,
                )
                .await
                .map_err(TeamAgentError::internal)?;
            if replaced {
                return Ok(Imported::Rotated);
            }
        }
        Err(TeamAgentError::internal(ImportContended))
    }

    /// End leases their computers stopped renewing, unless the computer is
    /// asleep or stopped and within the grace window. One agent's failure
    /// is counted and the rest go on.
    async fn end_stale_leases(&self, report: &mut RoundReport) -> Result<(), TeamAgentError> {
        let leases = self
            .store
            .stale_leases()
            .await
            .map_err(TeamAgentError::internal)?;

        for lease in leases {
            let paused = match self.paused(&lease.agent).await {
                Ok(paused) => paused,
                Err(error) => {
                    round_failed(report, "stale_lease", &error);
                    continue;
                }
            };
            if paused && !lease.past_grace {
                continue;
            }

            let reason = if paused {
                BrowserNetworkEventReason::PausedGrace
            } else {
                BrowserNetworkEventReason::Stale
            };
            match self.store.release_stale(&lease, reason).await {
                Ok(true) => {
                    report.expired += 1;
                    tracing::info!(
                        agent_user_id = %telemetry_id(&lease.agent),
                        proxy_id = %lease.proxy_id,
                        paused,
                        "agent browser proxy lease expired"
                    );
                }
                Ok(false) => {}
                Err(error) => {
                    round_failed(report, "stale_lease", &TeamAgentError::internal(error));
                }
            }
        }
        Ok(())
    }

    /// Check one claimed proxy and record the result.
    async fn check(&self, claimed: ProxyAtGeneration) -> Result<CheckRecorded, TeamAgentError> {
        let passed = self
            .prober
            .passes(&self.upstream(&claimed.proxy).await?)
            .await;
        let recorded = self
            .store
            .record_check(claimed.proxy.id, claimed.generation, passed, false)
            .await
            .map_err(TeamAgentError::internal)?;
        if let CheckRecorded::MarkedBad { .. } = recorded {
            tracing::warn!(proxy_id = %claimed.proxy.id, "agent browser proxy marked bad");
        }
        Ok(recorded)
    }

    /// Check the proxies due, a few at a time.
    async fn run_checks(&self, report: &mut RoundReport) -> Result<(), TeamAgentError> {
        let claimed = self
            .store
            .claim_due_checks(CHECK_LIMIT)
            .await
            .map_err(TeamAgentError::internal)?;

        let results: Vec<_> = futures::stream::iter(claimed)
            .map(|proxy| self.check(proxy))
            .buffer_unordered(CHECK_CONCURRENCY)
            .collect()
            .await;

        for result in results {
            match result {
                Ok(CheckRecorded::Counted) => report.checked += 1,
                Ok(CheckRecorded::MarkedBad { .. }) => {
                    report.checked += 1;
                    report.marked_bad += 1;
                }
                Ok(CheckRecorded::Superseded) => {}
                Err(error) => round_failed(report, "check", &error),
            }
        }
        Ok(())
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
            generation = tracing::field::Empty,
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
        self.agent_of_team(&agent, team).await?;

        let lease = self
            .store
            .settle(&agent)
            .await
            .map_err(TeamAgentError::internal)?;
        let Some(ProxyAtGeneration { proxy, generation }) = lease else {
            span.record("browser_network", "direct");
            tracing::warn!(
                agent_user_id = %telemetry_id(&agent),
                "agent browser runs direct: no residential IP free"
            );
            return Ok(AgentBrowserNetwork::Direct {
                reason: DirectReason::NoResidentialIp,
            });
        };

        span.record("browser_network", "residential");
        span.record("proxy_id", tracing::field::display(proxy.id));
        span.record("generation", generation);
        span.record(
            "browser_proxy_country",
            tracing::field::display(proxy.country),
        );
        let addresses = self.environment.environment()?;
        Ok(AgentBrowserNetwork::Residential {
            proxy_id: proxy.id,
            generation,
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
            generation = ?renewal.generation,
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
        self.agent_of_team(&agent, team).await?;

        // Settling renews whatever lease the agent ends up with: a computer
        // still on an older lease, or direct while it waits for a quiet
        // moment to switch, is alive, so the wait never loses the new one.
        let lease = self
            .store
            .settle(&agent)
            .await
            .map_err(TeamAgentError::internal)?;

        let renewed = match lease {
            Some(current)
                if renewal.proxy_id == Some(current.proxy.id)
                    && renewal.generation == Some(current.generation) =>
            {
                LeaseRenewal::Kept
            }
            Some(_) => LeaseRenewal::Changed,
            None => LeaseRenewal::None,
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
        fields(
            agent_user_id = tracing::field::Empty,
            proxy_id = %failed.proxy_id,
            generation = failed.generation,
            passed = tracing::field::Empty,
        ),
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
        self.agent_of_team(&agent, team).await?;

        // Only the agent's own current lease, and only Macro's own check
        // decides; the check counts only if the lease is unchanged when it
        // is recorded.
        let Some(lease) = self
            .store
            .lease_of(&agent)
            .await
            .map_err(TeamAgentError::internal)?
            .filter(|lease| {
                lease.proxy.id == failed.proxy_id && lease.generation == failed.generation
            })
        else {
            return Ok(());
        };
        let passed = self
            .prober
            .passes(&self.upstream(&lease.proxy).await?)
            .await;
        span.record("passed", passed);
        let recorded = self
            .store
            .record_check(lease.proxy.id, lease.generation, passed, true)
            .await
            .map_err(TeamAgentError::internal)?;
        if let CheckRecorded::MarkedBad { .. } = recorded {
            tracing::warn!(proxy_id = %lease.proxy.id, "agent browser proxy marked bad");
        }
        Ok(())
    }

    #[tracing::instrument(name = "team_agents.browser_proxies.import", skip_all, fields(proxies = proxies.len()), err)]
    async fn import(&self, proxies: Vec<ImportedProxy>) -> Result<ImportReport, TeamAgentError> {
        let mut report = ImportReport::default();
        for imported in &proxies {
            match self.import_one(imported).await? {
                Imported::Added => report.added += 1,
                Imported::Rotated => report.rotated += 1,
                Imported::Revived => report.revived += 1,
                Imported::Unchanged => report.unchanged += 1,
            }
        }
        report.assigned = self.assign().await?;
        tracing::info!(
            added = report.added,
            rotated = report.rotated,
            revived = report.revived,
            unchanged = report.unchanged,
            assigned = report.assigned,
            "agent browser proxies imported"
        );
        Ok(report)
    }

    #[tracing::instrument(name = "team_agents.browser_proxies.drain", skip_all, err)]
    async fn drain(&self) -> Result<u32, TeamAgentError> {
        self.assign().await
    }

    #[tracing::instrument(
        name = "team_agents.browser_proxies.round",
        skip_all,
        fields(lapsed, expired, checked, marked_bad, assigned, waiting, errors)
    )]
    async fn round(&self) -> RoundReport {
        let mut report = RoundReport::default();

        match self.store.lapse().await {
            Ok(lapsed) => report.lapsed = lapsed,
            Err(error) => round_failed(&mut report, "lapse", &TeamAgentError::internal(error)),
        }
        if let Err(error) = self.end_stale_leases(&mut report).await {
            round_failed(&mut report, "stale_leases", &error);
        }
        if let Err(error) = self.run_checks(&mut report).await {
            round_failed(&mut report, "checks", &error);
        }
        match self.assign().await {
            Ok(assigned) => report.assigned = assigned,
            Err(error) => round_failed(&mut report, "assign", &error),
        }
        match self.store.counts().await {
            Ok(counts) => {
                report.counts = counts;
                report_pool(counts);
            }
            Err(error) => round_failed(&mut report, "counts", &TeamAgentError::internal(error)),
        }

        global::meter("team_agents")
            .u64_counter("agent_browser_proxy.rounds")
            .build()
            .add(1, &[]);
        let span = tracing::Span::current();
        span.record("lapsed", report.lapsed);
        span.record("expired", report.expired);
        span.record("checked", report.checked);
        span.record("marked_bad", report.marked_bad);
        span.record("assigned", report.assigned);
        span.record("waiting", report.counts.waiting);
        span.record("errors", report.errors);
        report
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
        self.agent_of_team(agent, team).await?;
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
