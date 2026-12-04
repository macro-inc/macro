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
use entity_access::domain::models::{AdminTeamRole, EntityAccessReceipt};
use futures::StreamExt;
use macro_user_id::user_id::MacroUserIdStr;
use opentelemetry::global;
use uuid::Uuid;

use super::browser_network::key::BrowserNetworkKey;
use super::browser_network::{
    AgentBrowserNetwork, DirectReason, LeaseRenewal, LeaseRenewed, ProxyFailed, ProxyUpstream,
    RenewLease, bypass_hosts,
};
use super::models::{ComputerState, TeamAgentError, TeamAgentRecord};
use super::ports::{Computers, EnrollmentEnvironment, TeamAgentRepository};
use lease::{
    CheckWeight, ComputerPause, ImportAction, Listed, NewestEvent, Observation, StaleAction,
    import_action, stale_action,
};

pub mod lease;
mod list;
mod models;
mod ports;
pub use list::{ProxyListError, lapses_after, parse_proxy_list};
pub use models::{
    BrowserNetworkEvent, BrowserNetworkEventKind, BrowserNetworkEventReason, BrowserNetworkEvents,
    CheckRecorded, EncryptedProxyCredentials, EventCursor, ExistingProxy, HeldLease, ImportReport,
    ImportWrite, ImportedProxy, PoolCounts, ProxyAtGeneration, ProxyCredentials, ProxyStatus,
    RoundReport, StoredProxy,
};
pub use ports::{BrowserProxyStore, ProbeVerdict, ProxyCredentialsCipher, ProxyProber};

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
pub const BAD_AFTER_FAILURES: i16 = 2;

/// The share of the pool leased at which the pool is running low.
pub const LOW_WATER: f64 = 0.8;

/// Most events one page holds.
pub const MAX_EVENTS_PAGE: u16 = 100;

/// Most proxies one round checks.
const CHECK_LIMIT: u16 = 16;

/// Checks one round runs at once; each is bounded in time by the prober.
const CHECK_CONCURRENCY: usize = 8;

/// Times one proxy's import is tried when another change to it wins.
const IMPORT_ATTEMPTS: u8 = 3;

/// The pool, for agents' computers and for operators.
pub trait BrowserProxyService: Send + Sync + 'static {
    /// The agent whose computer holds `key`, its browser network key:
    /// [`TeamAgentError::Forbidden`] for any other credential, the agent's own
    /// key among them, so only that computer's browser network reads a
    /// proxy's sign-in.
    fn computer(
        &self,
        key: &BrowserNetworkKey,
    ) -> impl Future<Output = Result<ComputerCaller, TeamAgentError>> + Send;

    /// The calling computer's browser network: its agent's lease (taken now
    /// if a proxy is free, in line otherwise), or direct while it waits.
    fn own_network(
        &self,
        caller: ComputerCaller,
    ) -> impl Future<Output = Result<AgentBrowserNetwork, TeamAgentError>> + Send;

    /// The computer renews the lease its browser runs on (or, browsing
    /// directly, asks whether a proxy freed up).
    fn renew(
        &self,
        caller: ComputerCaller,
        renewal: RenewLease,
    ) -> impl Future<Output = Result<LeaseRenewed, TeamAgentError>> + Send;

    /// The computer reports its proxy failing: Macro checks it at once, and
    /// a failed check makes it bad and moves the agent to another proxy. The
    /// agent alone can't make a proxy bad, and a report for a lease it no
    /// longer holds (another proxy or generation) is ignored.
    fn report_failed(
        &self,
        caller: ComputerCaller,
        failed: ProxyFailed,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;

    /// The residential exit `agent`'s browser runs through now, with its
    /// sign-in, for a solver that must reach a site from the same address
    /// (the CAPTCHA gateway); `None` while it has no usable lease, or has
    /// one but fell back to browsing directly. Changes nothing: no lease is taken, renewed or
    /// ended. The sign-in never reaches a span or a log.
    fn exit_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<ProxyUpstream>, TeamAgentError>> + Send;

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
    /// What this replica last said of the pool, so it logs each change once.
    pool_state: std::sync::Mutex<Option<PoolState>>,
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
            pool_state: std::sync::Mutex::new(None),
        }
    }

    /// Note the pool's state after a round; `Some` when it changed since this
    /// replica's last round, to be logged once.
    fn pool_state_changed(&self, state: PoolState) -> Option<PoolState> {
        let mut last = self
            .pool_state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (last.replace(state) != Some(state)).then_some(state)
    }
}

/// What importing one proxy did.
enum Imported {
    Added,
    Rotated,
    Revived,
    Unchanged,
}

/// A step of a round, for its failure log.
#[derive(Debug, Clone, Copy, strum::Display)]
#[strum(serialize_all = "snake_case")]
enum RoundStep {
    Lapse,
    StaleLeases,
    StaleLease,
    Checks,
    Check,
    Assign,
    Counts,
}

/// How an agent's browser reaches the web, for its span.
#[derive(Debug, Clone, Copy, strum::Display)]
#[strum(serialize_all = "snake_case")]
enum NetworkMode {
    Residential,
    Direct,
}

/// Another change to a proxy kept winning over the import's.
#[derive(Debug, thiserror::Error)]
#[error("a proxy kept changing during its import; import the list again")]
struct ImportContended;

/// The agent and team a browser network key was issued for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComputerCaller {
    /// The agent whose computer holds the key.
    pub agent: MacroUserIdStr<'static>,
    /// Its team.
    pub team: Uuid,
}

fn telemetry_id(agent: &MacroUserIdStr<'_>) -> String {
    agent_credentials::telemetry_id(agent.as_ref())
}

/// Whole seconds of `duration`, for the wire.
fn seconds(duration: Duration) -> u32 {
    u32::try_from(duration.num_seconds().clamp(0, i64::from(u32::MAX))).unwrap_or(u32::MAX)
}

fn count(items: usize) -> u32 {
    u32::try_from(items).unwrap_or(u32::MAX)
}

/// Say an agent's browser runs directly, and why: one log line
/// (`agent browser runs direct`, which the monitors read) and the
/// `agent_browser_proxy.direct` counter by reason.
pub(crate) fn runs_direct(agent: &MacroUserIdStr<'_>, reason: BrowserNetworkEventReason) {
    tracing::warn!(
        agent_user_id = %telemetry_id(agent),
        %reason,
        "agent browser runs direct"
    );
    global::meter("team_agents")
        .u64_counter("agent_browser_proxy.direct")
        .build()
        .add(
            1,
            &[opentelemetry::KeyValue::new("reason", reason.to_string())],
        );
}

/// What the pool's counts say. An empty or exhausted pool is expected: its
/// agents browse directly until a proxy frees up, so it is a state to gauge
/// and log once on change, never an error per round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr, strum::Display)]
#[strum(serialize_all = "snake_case")]
pub enum PoolState {
    /// Proxies to spare.
    Healthy,
    /// Most of the pool is leased ([`LOW_WATER`]), or none is free though
    /// nobody waits yet (an empty pool among them).
    RunningLow,
    /// Agents whose computers are asking wait with none free: they browse
    /// directly meanwhile.
    Exhausted,
    /// Agents whose computers are asking wait though proxies are free:
    /// serving the line failed, a defect rather than the pool.
    LineNotServed,
}

impl PoolState {
    /// The state `counts` (read after the line was served) say.
    pub fn of(counts: PoolCounts) -> Self {
        let mostly_leased = f64::from(counts.leased) >= LOW_WATER * f64::from(counts.usable);
        if counts.waiting_asking > 0 && counts.free() > 0 {
            Self::LineNotServed
        } else if counts.waiting_asking > 0 {
            Self::Exhausted
        } else if mostly_leased || counts.free() == 0 {
            Self::RunningLow
        } else {
            Self::Healthy
        }
    }
}

/// Gauge the pool (`agent_browser_proxy.*`), and log its state when it
/// `changed` since this replica's last round: once per change, so an empty
/// pool (agents browsing directly, by design) is not an error every round.
/// The monitors in `infra/stacks/monitoring` read these lines.
fn report_pool(counts: PoolCounts, changed: Option<PoolState>) {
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

    let Some(state) = changed else { return };
    match state {
        PoolState::LineNotServed => tracing::error!(
            waiting_asking = counts.waiting_asking,
            free = counts.free(),
            "agent browser proxy line not served"
        ),
        PoolState::Exhausted => tracing::warn!(
            waiting = counts.waiting,
            waiting_asking = counts.waiting_asking,
            free = counts.free(),
            leased = counts.leased,
            usable = counts.usable,
            "agent browser proxy pool exhausted"
        ),
        PoolState::RunningLow => tracing::warn!(
            waiting = counts.waiting,
            waiting_asking = counts.waiting_asking,
            free = counts.free(),
            leased = counts.leased,
            usable = counts.usable,
            "agent browser proxy pool running low"
        ),
        PoolState::Healthy => tracing::info!(
            free = counts.free(),
            leased = counts.leased,
            usable = counts.usable,
            "agent browser proxy pool has proxies to spare"
        ),
    }
}

/// Log a round's failed step or item and count it; the round goes on.
fn round_failed(report: &mut RoundReport, step: RoundStep, error: &TeamAgentError) {
    report.errors += 1;
    tracing::error!(%step, error = ?error, "agent browser proxy round step failed");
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

    /// The calling agent, checked to be an agent of `team` with a live
    /// computer (bought, not failed or released): its browser network is
    /// only for the browser on that computer, so an agent without one gets
    /// nothing (the proxy's sign-in least of all). Whether that computer is
    /// asleep or waking now.
    async fn agent_with_computer(
        &self,
        agent: &MacroUserIdStr<'_>,
        team: Uuid,
    ) -> Result<ComputerPause, TeamAgentError> {
        self.agent_of_team(agent, team).await?;
        let computer = self
            .computers
            .computer_for_agent(team, agent)
            .await?
            .ok_or(TeamAgentError::NotFound)?;
        match self.computers.state(team, computer).await? {
            ComputerState::Purchasing | ComputerState::Failed | ComputerState::Released => {
                Err(TeamAgentError::NotFound)
            }
            ComputerState::Paused => Ok(ComputerPause::Paused),
            ComputerState::SettingUp
            | ComputerState::Ready
            | ComputerState::AwaitingAgent
            | ComputerState::Unhealthy => Ok(ComputerPause::NotPaused),
        }
    }

    /// The lease the calling agent holds after asking: renewed without the
    /// pool's lock when nothing can change, else settled under it.
    async fn hold(
        &self,
        agent: &MacroUserIdStr<'_>,
        team: Uuid,
    ) -> Result<Option<HeldLease>, TeamAgentError> {
        let pause = self.agent_with_computer(agent, team).await?;
        if let Some(kept) = self
            .store
            .renew_kept(agent)
            .await
            .map_err(TeamAgentError::internal)?
        {
            return Ok(Some(kept));
        }
        self.store
            .settle(agent, pause)
            .await
            .map_err(TeamAgentError::internal)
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
        for assignment in &assigned {
            tracing::info!(
                agent_user_id = %telemetry_id(&assignment.agent),
                proxy_id = %assignment.proxy.id,
                "agent browser proxy leased"
            );
        }
        Ok(count(assigned.len()))
    }

    /// What importing `imported` would write, from the pool as it is now:
    /// a new proxy, a replaced or revived one (each conditional on the
    /// generation read), or nothing.
    async fn prepare_import(
        &self,
        imported: &ImportedProxy,
    ) -> Result<(Imported, Option<ImportWrite>), TeamAgentError> {
        let existing = self
            .store
            .find(&imported.host, imported.port)
            .await
            .map_err(TeamAgentError::internal)?;
        let listed = match &existing {
            None => Listed::New,
            Some(ExistingProxy { current, status }) => {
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
                if same {
                    Listed::Same(*status)
                } else {
                    Listed::Changed
                }
            }
        };

        Ok(match (import_action(listed), existing) {
            (ImportAction::Unchanged, Some(ExistingProxy { current, status })) => (
                Imported::Unchanged,
                Some(ImportWrite::Unchanged {
                    proxy_id: current.proxy.id,
                    generation: current.generation,
                    status,
                }),
            ),
            (ImportAction::Add, _) => {
                let id = Uuid::now_v7();
                let credentials = self
                    .cipher
                    .encrypt(id, &imported.credentials)
                    .await
                    .map_err(TeamAgentError::internal)?;
                let proxy = StoredProxy {
                    id,
                    scheme: imported.scheme,
                    host: imported.host.clone(),
                    port: imported.port,
                    country: imported.country,
                    credentials,
                    expires_at: imported.expires_at,
                };
                (Imported::Added, Some(ImportWrite::Add(proxy)))
            }
            (ImportAction::Revive, Some(ExistingProxy { current, .. })) => (
                Imported::Revived,
                Some(ImportWrite::Revive {
                    proxy_id: current.proxy.id,
                    generation: current.generation,
                }),
            ),
            (ImportAction::Replace, Some(ExistingProxy { current, .. })) => {
                let credentials = self
                    .cipher
                    .encrypt(current.proxy.id, &imported.credentials)
                    .await
                    .map_err(TeamAgentError::internal)?;
                let proxy = StoredProxy {
                    id: current.proxy.id,
                    scheme: imported.scheme,
                    host: current.proxy.host,
                    port: current.proxy.port,
                    country: imported.country,
                    credentials,
                    expires_at: imported.expires_at,
                };
                (
                    Imported::Rotated,
                    Some(ImportWrite::Replace {
                        proxy,
                        generation: current.generation,
                    }),
                )
            }
            // Only a proxy found is unchanged, revived or replaced.
            (ImportAction::Unchanged | ImportAction::Revive | ImportAction::Replace, None) => {
                return Err(TeamAgentError::internal(ImportContended));
            }
        })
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
            let pause = match self.paused(&lease.agent).await {
                Ok(pause) => pause,
                // Past the grace window no computer state keeps it.
                Err(_) if lease.past_grace => ComputerPause::Paused,
                Err(error) => {
                    round_failed(report, RoundStep::StaleLease, &error);
                    continue;
                }
            };
            let reason = match stale_action(&lease, pause) {
                StaleAction::Keep => continue,
                StaleAction::Release(reason) => reason,
            };
            match self.store.release_stale(&lease, reason).await {
                Ok(true) => {
                    report.expired += 1;
                    tracing::info!(
                        agent_user_id = %telemetry_id(&lease.agent),
                        proxy_id = %lease.proxy_id,
                        %reason,
                        "agent browser proxy lease expired"
                    );
                }
                Ok(false) => {}
                Err(error) => {
                    round_failed(
                        report,
                        RoundStep::StaleLease,
                        &TeamAgentError::internal(error),
                    );
                }
            }
        }
        Ok(())
    }

    /// What the agent's computer says of its browser, about the lease it
    /// names: recorded once per transition, for its current lease only.
    async fn observe(
        &self,
        agent: &MacroUserIdStr<'_>,
        on: Option<(Uuid, i64)>,
        observation: Observation,
    ) -> Result<(), TeamAgentError> {
        let written = self
            .store
            .record_observation(agent, on, observation)
            .await
            .map_err(TeamAgentError::internal)?;
        match written {
            Some(NewestEvent {
                kind: BrowserNetworkEventKind::Direct,
                reason: Some(reason),
            }) => runs_direct(agent, reason),
            Some(NewestEvent {
                kind: BrowserNetworkEventKind::Resumed,
                ..
            }) => tracing::info!(
                agent_user_id = %telemetry_id(agent),
                "agent browser back on its residential IP"
            ),
            Some(_) | None => {}
        }
        Ok(())
    }

    /// Probe one claimed proxy.
    async fn probe(
        &self,
        claimed: ProxyAtGeneration,
    ) -> Result<(ProxyAtGeneration, ProbeVerdict), TeamAgentError> {
        let verdict = self
            .prober
            .probe(&self.upstream(&claimed.proxy).await?)
            .await;
        Ok((claimed, verdict))
    }

    /// Record one routine check.
    async fn record(
        &self,
        claimed: &ProxyAtGeneration,
        passed: bool,
    ) -> Result<CheckRecorded, TeamAgentError> {
        let recorded = self
            .store
            .record_check(
                claimed.proxy.id,
                claimed.generation,
                None,
                passed,
                CheckWeight::Routine,
            )
            .await
            .map_err(TeamAgentError::internal)?;
        if let CheckRecorded::MarkedBad { .. } = recorded {
            tracing::warn!(proxy_id = %claimed.proxy.id, "agent browser proxy marked bad");
        }
        Ok(recorded)
    }

    /// Check the proxies due, a few at a time, then record what was
    /// learned: nothing from a probe that couldn't reach the gateway
    /// directly either, and no failure from a batch that failed as a whole
    /// ([`lease::shared_outage`]: Macro's own path to the pool is down).
    async fn run_checks(&self, report: &mut RoundReport) -> Result<(), TeamAgentError> {
        let claimed = self
            .store
            .claim_due_checks(CHECK_LIMIT)
            .await
            .map_err(TeamAgentError::internal)?;

        let probed: Vec<_> = futures::stream::iter(claimed)
            .map(|proxy| self.probe(proxy))
            .buffer_unordered(CHECK_CONCURRENCY)
            .collect()
            .await;
        let mut verdicts = Vec::new();
        for result in probed {
            match result {
                Ok(probed) => verdicts.push(probed),
                Err(error) => round_failed(report, RoundStep::Check, &error),
            }
        }
        let passed = verdicts
            .iter()
            .filter(|(_, verdict)| *verdict == ProbeVerdict::Passed)
            .count();
        let failed = verdicts
            .iter()
            .filter(|(_, verdict)| *verdict == ProbeVerdict::Failed)
            .count();
        let outage = lease::shared_outage(passed, failed);
        if outage {
            tracing::warn!(
                failed,
                "agent browser proxy checks all failed: not counted against the proxies"
            );
        }

        for (claimed, verdict) in &verdicts {
            let passed = match verdict {
                ProbeVerdict::Passed => true,
                ProbeVerdict::Failed if !outage => false,
                ProbeVerdict::Failed | ProbeVerdict::Inconclusive => continue,
            };
            match self.record(claimed, passed).await {
                Ok(CheckRecorded::Counted) => report.checked += 1,
                Ok(CheckRecorded::MarkedBad { .. }) => {
                    report.checked += 1;
                    report.marked_bad += 1;
                }
                Ok(CheckRecorded::Revived) => {
                    report.checked += 1;
                    report.revived += 1;
                }
                Ok(CheckRecorded::Superseded) => {}
                Err(error) => round_failed(report, RoundStep::Check, &error),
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
        name = "team_agents.browser_network.computer",
        skip_all,
        fields(agent_user_id = tracing::field::Empty),
        err
    )]
    async fn computer(&self, key: &BrowserNetworkKey) -> Result<ComputerCaller, TeamAgentError> {
        let caller = self
            .store
            .computer_for_key(key.hash())
            .await
            .map_err(TeamAgentError::internal)?
            .ok_or(TeamAgentError::Forbidden(
                "the browser network takes only its computer's browser network key",
            ))?;
        tracing::Span::current().record("agent_user_id", telemetry_id(&caller.agent));
        Ok(caller)
    }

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
        caller: ComputerCaller,
    ) -> Result<AgentBrowserNetwork, TeamAgentError> {
        let ComputerCaller { agent, team } = caller;
        let span = tracing::Span::current();
        span.record("agent_user_id", telemetry_id(&agent));
        let Some(HeldLease {
            lease: ProxyAtGeneration { proxy, generation },
            valid_for,
        }) = self.hold(&agent, team).await?
        else {
            span.record(
                "browser_network",
                tracing::field::display(NetworkMode::Direct),
            );
            return Ok(AgentBrowserNetwork::Direct {
                reason: DirectReason::NoResidentialIp,
            });
        };

        span.record(
            "browser_network",
            tracing::field::display(NetworkMode::Residential),
        );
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
            valid_for_seconds: valid_for.map(seconds),
        })
    }

    #[tracing::instrument(
        name = "team_agents.browser_network.exit",
        skip_all,
        fields(
            agent_user_id = tracing::field::Empty,
            browser_network = tracing::field::Empty,
            proxy_id = tracing::field::Empty,
        ),
        err
    )]
    async fn exit_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ProxyUpstream>, TeamAgentError> {
        let span = tracing::Span::current();
        span.record("agent_user_id", telemetry_id(agent));
        let lease = self
            .store
            .lease_of(agent)
            .await
            .map_err(TeamAgentError::internal)?;
        // A browser that fell back keeps its lease but runs directly.
        let newest = self
            .store
            .events(agent, None, 1)
            .await
            .map_err(TeamAgentError::internal)?
            .into_iter()
            .next()
            .map(|event| NewestEvent {
                kind: event.kind,
                reason: event.reason,
            });
        let Some(ProxyAtGeneration { proxy, .. }) = lease.filter(|_| !lease::fell_back(newest))
        else {
            span.record(
                "browser_network",
                tracing::field::display(NetworkMode::Direct),
            );
            return Ok(None);
        };
        span.record(
            "browser_network",
            tracing::field::display(NetworkMode::Residential),
        );
        span.record("proxy_id", tracing::field::display(proxy.id));
        Ok(Some(self.upstream(&proxy).await?))
    }

    #[tracing::instrument(
        name = "team_agents.browser_network.renew",
        skip_all,
        fields(
            agent_user_id = tracing::field::Empty,
            proxy_id = ?renewal.proxy_id,
            generation = ?renewal.generation,
            fallback = ?renewal.fallback,
            lease = tracing::field::Empty,
        ),
        err
    )]
    async fn renew(
        &self,
        caller: ComputerCaller,
        renewal: RenewLease,
    ) -> Result<LeaseRenewed, TeamAgentError> {
        let ComputerCaller { agent, team } = caller;
        let span = tracing::Span::current();
        span.record("agent_user_id", telemetry_id(&agent));
        // Settling renews whatever lease the agent ends up with: a computer
        // still on an older lease, or direct while it waits for a quiet
        // moment to switch, is alive, so the wait never loses the new one.
        let held = self.hold(&agent, team).await?;

        let renewed = lease::renewal(
            &renewal,
            held.as_ref()
                .map(|current| (current.lease.proxy.id, current.lease.generation)),
        );
        span.record("lease", tracing::field::display(renewed));
        // A fallback is recorded once by its id, and only while the agent
        // still holds the lease it fell back from (or, one from before any
        // lease, whatever it holds); a return to residential only on the
        // lease the agent holds.
        let held_lease = held
            .as_ref()
            .map(|current| (current.lease.proxy.id, current.lease.generation));
        let observation = match renewal.fallback {
            Some(fallback) => Some((
                fallback.proxy_id.zip(fallback.generation),
                Observation::Fallback {
                    reason: fallback.reason,
                    id: fallback.id,
                },
            )),
            None if renewed == LeaseRenewal::Kept => Some((held_lease, Observation::Residential)),
            None => None,
        };
        if let Some((on, observation)) = observation {
            self.observe(&agent, on, observation).await?;
        }
        if renewed != LeaseRenewal::Kept {
            tracing::info!(
                agent_user_id = %telemetry_id(&agent),
                lease = %renewed,
                "agent browser proxy lease changed"
            );
        }
        let valid_for_seconds = match renewed {
            LeaseRenewal::Kept => held.and_then(|current| current.valid_for).map(seconds),
            LeaseRenewal::Changed | LeaseRenewal::None => None,
        };
        Ok(LeaseRenewed {
            lease: renewed,
            valid_for_seconds,
        })
    }

    #[tracing::instrument(
        name = "team_agents.browser_network.failed",
        skip_all,
        fields(
            agent_user_id = tracing::field::Empty,
            proxy_id = %failed.proxy_id,
            generation = failed.generation,
            reason = %failed.reason,
            verdict = tracing::field::Empty,
        ),
        err
    )]
    async fn report_failed(
        &self,
        caller: ComputerCaller,
        failed: ProxyFailed,
    ) -> Result<(), TeamAgentError> {
        let ComputerCaller { agent, team } = caller;
        let span = tracing::Span::current();
        span.record("agent_user_id", telemetry_id(&agent));
        self.agent_with_computer(&agent, team).await?;
        self.observe(
            &agent,
            Some((failed.proxy_id, failed.generation)),
            Observation::Fallback {
                reason: failed.reason.into(),
                id: failed.fallback_id,
            },
        )
        .await?;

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
        let verdict = self.prober.probe(&self.upstream(&lease.proxy).await?).await;
        span.record("verdict", tracing::field::display(verdict));
        let passed = match verdict {
            ProbeVerdict::Passed => true,
            ProbeVerdict::Failed => false,
            ProbeVerdict::Inconclusive => return Ok(()),
        };
        let recorded = self
            .store
            .record_check(
                lease.proxy.id,
                lease.generation,
                Some(&agent),
                passed,
                CheckWeight::Conclusive,
            )
            .await
            .map_err(TeamAgentError::internal)?;
        if let CheckRecorded::MarkedBad { .. } = recorded {
            tracing::warn!(proxy_id = %lease.proxy.id, "agent browser proxy marked bad");
        }
        Ok(())
    }

    #[tracing::instrument(name = "team_agents.browser_proxies.import", skip_all, fields(proxies = proxies.len()), err)]
    async fn import(&self, proxies: Vec<ImportedProxy>) -> Result<ImportReport, TeamAgentError> {
        // The whole list lands in one change with the line served after it,
        // so no waiter is served from half a list; a race with another
        // change reads the list again.
        let mut attempt = 0;
        let report = loop {
            attempt += 1;
            let mut report = ImportReport::default();
            let mut writes = Vec::new();
            for imported in &proxies {
                let (imported, write) = self.prepare_import(imported).await?;
                match imported {
                    Imported::Added => report.added += 1,
                    Imported::Rotated => report.rotated += 1,
                    Imported::Revived => report.revived += 1,
                    Imported::Unchanged => report.unchanged += 1,
                }
                writes.extend(write);
            }
            match self
                .store
                .apply_import(&writes)
                .await
                .map_err(TeamAgentError::internal)?
            {
                Some(assigned) => {
                    report.assigned = count(assigned.len());
                    break report;
                }
                None if attempt < IMPORT_ATTEMPTS => continue,
                None => return Err(TeamAgentError::internal(ImportContended)),
            }
        };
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
        fields(
            lapsed,
            expired,
            checked,
            marked_bad,
            assigned,
            waiting,
            waiting_asking,
            free,
            pool_state,
            errors
        )
    )]
    async fn round(&self) -> RoundReport {
        let mut report = RoundReport::default();

        match self.store.lapse().await {
            Ok(lapsed) => report.lapsed = lapsed,
            Err(error) => round_failed(
                &mut report,
                RoundStep::Lapse,
                &TeamAgentError::internal(error),
            ),
        }
        if let Err(error) = self.end_stale_leases(&mut report).await {
            round_failed(&mut report, RoundStep::StaleLeases, &error);
        }
        if let Err(error) = self.run_checks(&mut report).await {
            round_failed(&mut report, RoundStep::Checks, &error);
        }
        match self.assign().await {
            Ok(assigned) => report.assigned = assigned,
            Err(error) => round_failed(&mut report, RoundStep::Assign, &error),
        }
        match self.store.counts().await {
            Ok(counts) => {
                report.counts = counts;
                let state = PoolState::of(counts);
                tracing::Span::current().record("pool_state", <&'static str>::from(state));
                report_pool(counts, self.pool_state_changed(state));
            }
            Err(error) => round_failed(
                &mut report,
                RoundStep::Counts,
                &TeamAgentError::internal(error),
            ),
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
        span.record("waiting_asking", report.counts.waiting_asking);
        span.record("free", report.counts.free());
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
    async fn paused(&self, agent: &MacroUserIdStr<'_>) -> Result<ComputerPause, TeamAgentError> {
        let Some(record) = self
            .agents
            .get(agent)
            .await
            .map_err(TeamAgentError::internal)?
        else {
            return Ok(ComputerPause::NotPaused);
        };
        let Some(computer) = self
            .computers
            .computer_for_agent(record.team_id, agent)
            .await?
        else {
            return Ok(ComputerPause::NotPaused);
        };
        Ok(
            match self.computers.state(record.team_id, computer).await? {
                ComputerState::Paused => ComputerPause::Paused,
                ComputerState::Purchasing
                | ComputerState::SettingUp
                | ComputerState::Ready
                | ComputerState::AwaitingAgent
                | ComputerState::Unhealthy
                | ComputerState::Failed
                | ComputerState::Released => ComputerPause::NotPaused,
            },
        )
    }
}
