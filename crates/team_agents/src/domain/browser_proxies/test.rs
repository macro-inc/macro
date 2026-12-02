use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use chrono::TimeZone;
use entity_access::domain::models::EntityType;
use macro_user_id::cowlike::CowLike;

use super::*;
use crate::domain::models::{
    ComputerDetails, ComputerId, ComputerPurchase, CreatedAccount, NewAgentAccount, PersonaSeed,
    TeamAgentRecord,
};

const TEAM: &str = "0193a1b2-0000-7000-8000-0000000000aa";
const ADA: &str = "macro|ada@agents.macro.invalid";
const BOB: &str = "macro|bob@agents.macro.invalid";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn at(minutes: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap() + Duration::minutes(minutes)
}

fn agent_receipt(agent: &str) -> EntityAccessReceipt<MemberTeamRole> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(user(agent), TEAM, EntityType::Team)
}

fn admin_receipt() -> EntityAccessReceipt<AdminTeamRole> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        user("macro|admin@example.com"),
        TEAM,
        EntityType::Team,
    )
}

fn imported(host: &str, country: ProxyCountry, password: &str) -> ImportedProxy {
    ImportedProxy {
        scheme: ProxyScheme::Http,
        host: host.to_owned(),
        port: 8000,
        country,
        credentials: ProxyCredentials {
            username: ProxySecret::new("pool-user".to_owned()),
            password: ProxySecret::new(password.to_owned()),
        },
        expires_at: None,
    }
}

#[derive(Debug, Clone)]
struct ProxyRow {
    proxy: StoredProxy,
    healthy: bool,
    failures: i16,
    lease: Option<(MacroUserIdStr<'static>, DateTime<Utc>)>,
}

#[derive(Default)]
struct PoolState {
    proxies: Vec<ProxyRow>,
    /// Agent, waiting since, last proxy.
    waiting: Vec<(MacroUserIdStr<'static>, DateTime<Utc>)>,
    last: Vec<(MacroUserIdStr<'static>, Uuid)>,
    countries: Vec<(MacroUserIdStr<'static>, ProxyCountry)>,
    events: Vec<(MacroUserIdStr<'static>, BrowserNetworkEvent)>,
}

/// The pool in memory, with the store's documented rules.
#[derive(Clone, Default)]
struct FakeStore(Arc<Mutex<PoolState>>);

#[derive(Debug, thiserror::Error)]
#[error("fake store")]
struct FakeError;

fn event(
    agent: &MacroUserIdStr<'static>,
    state: &mut PoolState,
    kind: BrowserNetworkEventKind,
    reason: Option<BrowserNetworkEventReason>,
    country: Option<ProxyCountry>,
    now: DateTime<Utc>,
) {
    state.events.push((
        agent.clone(),
        BrowserNetworkEvent {
            id: Uuid::now_v7(),
            at: now,
            kind,
            reason,
            country,
        },
    ));
}

fn usable(row: &ProxyRow, now: DateTime<Utc>) -> bool {
    row.healthy && row.proxy.expires_at.is_none_or(|expiry| expiry > now)
}

impl BrowserProxyStore for FakeStore {
    type Err = FakeError;

    async fn lease_of(&self, agent: &MacroUserIdStr<'_>) -> Result<Option<StoredProxy>, FakeError> {
        let state = self.0.lock().unwrap();
        Ok(state
            .proxies
            .iter()
            .find(|row| {
                row.healthy
                    && row
                        .lease
                        .as_ref()
                        .is_some_and(|(holder, _)| holder.as_ref() == agent.as_ref())
            })
            .map(|row| row.proxy.clone()))
    }

    async fn renew(
        &self,
        agent: &MacroUserIdStr<'_>,
        proxy_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<bool, FakeError> {
        let mut state = self.0.lock().unwrap();
        for row in &mut state.proxies {
            if row.proxy.id == proxy_id
                && let Some((holder, renewed)) = &mut row.lease
                && holder.as_ref() == agent.as_ref()
            {
                *renewed = now;
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn wait(&self, agent: &MacroUserIdStr<'_>, now: DateTime<Utc>) -> Result<(), FakeError> {
        let mut state = self.0.lock().unwrap();
        if !state
            .waiting
            .iter()
            .any(|(waiter, _)| waiter.as_ref() == agent.as_ref())
        {
            state.waiting.push((agent.clone().into_owned(), now));
        }
        Ok(())
    }

    async fn assign_waiting(
        &self,
        now: DateTime<Utc>,
        limit: u16,
    ) -> Result<Vec<(MacroUserIdStr<'static>, Uuid)>, FakeError> {
        let mut state = self.0.lock().unwrap();
        let mut waiting = std::mem::take(&mut state.waiting);
        waiting.sort_by_key(|(_, since)| *since);
        let mut assigned = Vec::new();
        let mut left = Vec::new();
        for (agent, since) in waiting {
            if assigned.len() == usize::from(limit) {
                left.push((agent, since));
                continue;
            }
            let country = state
                .countries
                .iter()
                .find(|(holder, _)| holder == &agent)
                .map(|(_, country)| *country)
                .unwrap_or_default();
            let last = state
                .last
                .iter()
                .find(|(holder, _)| holder == &agent)
                .map(|(_, id)| *id);
            let best = state
                .proxies
                .iter()
                .enumerate()
                .filter(|(_, row)| row.lease.is_none() && usable(row, now))
                .max_by_key(|(index, row)| {
                    (
                        row.proxy.country == country,
                        Some(row.proxy.id) == last,
                        std::cmp::Reverse(*index),
                    )
                })
                .map(|(index, _)| index);
            let Some(index) = best else {
                let already_direct = state
                    .events
                    .iter()
                    .rev()
                    .find(|(holder, _)| holder == &agent)
                    .is_some_and(|(_, event)| event.kind == BrowserNetworkEventKind::Direct);
                if !already_direct {
                    event(
                        &agent,
                        &mut state,
                        BrowserNetworkEventKind::Direct,
                        Some(BrowserNetworkEventReason::PoolEmpty),
                        None,
                        now,
                    );
                }
                left.push((agent, since));
                continue;
            };
            let proxy = state.proxies[index].proxy.clone();
            state.proxies[index].lease = Some((agent.clone(), now));
            state.last.retain(|(holder, _)| holder != &agent);
            state.last.push((agent.clone(), proxy.id));
            let moved_for = state
                .events
                .iter()
                .rev()
                .find(|(holder, _)| holder == &agent)
                .and_then(|(_, event)| {
                    (event.kind == BrowserNetworkEventKind::Released)
                        .then_some(event.reason)
                        .flatten()
                })
                .filter(|reason| {
                    matches!(
                        reason,
                        BrowserNetworkEventReason::Bad
                            | BrowserNetworkEventReason::Lapsed
                            | BrowserNetworkEventReason::Country
                    )
                });
            let kind = if moved_for.is_some() {
                BrowserNetworkEventKind::Moved
            } else {
                BrowserNetworkEventKind::Leased
            };
            event(
                &agent,
                &mut state,
                kind,
                moved_for,
                Some(proxy.country),
                now,
            );
            assigned.push((agent, proxy.id));
        }
        state.waiting = left;
        Ok(assigned)
    }

    async fn release(
        &self,
        agent: &MacroUserIdStr<'_>,
        reason: BrowserNetworkEventReason,
    ) -> Result<Option<Uuid>, FakeError> {
        let mut state = self.0.lock().unwrap();
        let agent = agent.clone().into_owned();
        let mut released = None;
        for row in &mut state.proxies {
            if row
                .lease
                .as_ref()
                .is_some_and(|(holder, _)| holder == &agent)
            {
                row.lease = None;
                released = Some(row.proxy.id);
            }
        }
        if released.is_some() {
            event(
                &agent,
                &mut state,
                BrowserNetworkEventKind::Released,
                Some(reason),
                None,
                at(0),
            );
        }
        Ok(released)
    }

    async fn has_free(&self, country: ProxyCountry) -> Result<bool, FakeError> {
        let state = self.0.lock().unwrap();
        Ok(state
            .proxies
            .iter()
            .any(|row| row.lease.is_none() && row.healthy && row.proxy.country == country))
    }

    async fn stale_leases(&self, renewed_before: DateTime<Utc>) -> Result<Vec<Lease>, FakeError> {
        let state = self.0.lock().unwrap();
        Ok(state
            .proxies
            .iter()
            .filter_map(|row| {
                let (agent, renewed_at) = row.lease.clone()?;
                (renewed_at < renewed_before).then_some(Lease {
                    agent,
                    proxy_id: row.proxy.id,
                    renewed_at,
                })
            })
            .collect())
    }

    async fn release_stale(
        &self,
        lease: &Lease,
        reason: BrowserNetworkEventReason,
    ) -> Result<bool, FakeError> {
        let mut state = self.0.lock().unwrap();
        let Some(row) = state.proxies.iter_mut().find(|row| {
            row.proxy.id == lease.proxy_id
                && row.lease.as_ref().is_some_and(|(holder, renewed)| {
                    holder == &lease.agent && *renewed <= lease.renewed_at
                })
        }) else {
            return Ok(false);
        };
        row.lease = None;
        event(
            &lease.agent,
            &mut state,
            BrowserNetworkEventKind::Released,
            Some(reason),
            None,
            at(0),
        );
        Ok(true)
    }

    async fn find(&self, host: &str, port: u16) -> Result<Option<StoredProxy>, FakeError> {
        let state = self.0.lock().unwrap();
        Ok(state
            .proxies
            .iter()
            .find(|row| row.proxy.host == host && row.proxy.port == port)
            .map(|row| row.proxy.clone()))
    }

    async fn insert(&self, proxy: &StoredProxy) -> Result<(), FakeError> {
        self.0.lock().unwrap().proxies.push(ProxyRow {
            proxy: proxy.clone(),
            healthy: true,
            failures: 0,
            lease: None,
        });
        Ok(())
    }

    async fn replace(&self, proxy: &StoredProxy) -> Result<(), FakeError> {
        let mut state = self.0.lock().unwrap();
        let row = state
            .proxies
            .iter_mut()
            .find(|row| row.proxy.id == proxy.id)
            .ok_or(FakeError)?;
        row.proxy = proxy.clone();
        row.healthy = true;
        row.failures = 0;
        Ok(())
    }

    async fn due_for_check(
        &self,
        _checked_before: DateTime<Utc>,
        limit: u16,
    ) -> Result<Vec<StoredProxy>, FakeError> {
        let state = self.0.lock().unwrap();
        Ok(state
            .proxies
            .iter()
            .filter(|row| row.healthy)
            .take(usize::from(limit))
            .map(|row| row.proxy.clone())
            .collect())
    }

    async fn record_check(
        &self,
        proxy_id: Uuid,
        passed: bool,
        conclusive: bool,
        now: DateTime<Utc>,
    ) -> Result<CheckRecorded, FakeError> {
        let mut state = self.0.lock().unwrap();
        let row = state
            .proxies
            .iter_mut()
            .find(|row| row.proxy.id == proxy_id)
            .ok_or(FakeError)?;
        if passed {
            row.failures = 0;
            return Ok(CheckRecorded::Counted);
        }
        row.failures += 1;
        if row.failures < BAD_AFTER_FAILURES && !conclusive {
            return Ok(CheckRecorded::Counted);
        }
        row.healthy = false;
        let released = row.lease.take().map(|(agent, _)| agent);
        if let Some(agent) = &released {
            event(
                agent,
                &mut state,
                BrowserNetworkEventKind::Released,
                Some(BrowserNetworkEventReason::Bad),
                None,
                now,
            );
            state.waiting.push((agent.clone(), now));
        }
        Ok(CheckRecorded::MarkedBad { released })
    }

    async fn lapse(
        &self,
        now: DateTime<Utc>,
    ) -> Result<(u32, Vec<MacroUserIdStr<'static>>), FakeError> {
        let mut state = self.0.lock().unwrap();
        let mut lapsed = 0;
        let mut released = Vec::new();
        for row in &mut state.proxies {
            if row.healthy && row.proxy.expires_at.is_some_and(|expiry| expiry <= now) {
                row.healthy = false;
                lapsed += 1;
                if let Some((agent, _)) = row.lease.take() {
                    released.push(agent);
                }
            }
        }
        for agent in &released {
            event(
                agent,
                &mut state,
                BrowserNetworkEventKind::Released,
                Some(BrowserNetworkEventReason::Lapsed),
                None,
                now,
            );
            state.waiting.push((agent.clone(), now));
        }
        Ok((lapsed, released))
    }

    async fn counts(&self) -> Result<PoolCounts, FakeError> {
        let state = self.0.lock().unwrap();
        let usable_rows = state.proxies.iter().filter(|row| row.healthy);
        Ok(PoolCounts {
            usable: u32::try_from(usable_rows.clone().count()).unwrap(),
            leased: u32::try_from(usable_rows.filter(|row| row.lease.is_some()).count()).unwrap(),
            bad: u32::try_from(state.proxies.iter().filter(|row| !row.healthy).count()).unwrap(),
            lapsed: 0,
            waiting: u32::try_from(state.waiting.len()).unwrap(),
        })
    }

    async fn events(
        &self,
        agent: &MacroUserIdStr<'_>,
        before: Option<EventCursor>,
        limit: u16,
    ) -> Result<Vec<BrowserNetworkEvent>, FakeError> {
        let state = self.0.lock().unwrap();
        Ok(state
            .events
            .iter()
            .rev()
            .filter(|(holder, _)| holder.as_ref() == agent.as_ref())
            .map(|(_, event)| event.clone())
            .filter(|event| {
                before.is_none_or(|cursor| (event.at, event.id) < (cursor.at, cursor.id))
            })
            .take(usize::from(limit))
            .collect())
    }
}

/// Stores `username\npassword` as the "ciphertext".
struct PlainCipher;

impl ProxyCredentialsCipher for PlainCipher {
    type Err = FakeError;

    async fn encrypt(
        &self,
        _: Uuid,
        credentials: &ProxyCredentials,
    ) -> Result<EncryptedProxyCredentials, FakeError> {
        Ok(EncryptedProxyCredentials {
            ciphertext: format!(
                "{}\n{}",
                credentials.username.expose(),
                credentials.password.expose()
            )
            .into_bytes(),
            kms_key_id: "test-key".to_owned(),
            encryption_version: 1,
        })
    }

    async fn decrypt(
        &self,
        _: Uuid,
        encrypted: &EncryptedProxyCredentials,
    ) -> Result<ProxyCredentials, FakeError> {
        let text = String::from_utf8(encrypted.ciphertext.clone()).map_err(|_| FakeError)?;
        let (username, password) = text.split_once('\n').ok_or(FakeError)?;
        Ok(ProxyCredentials {
            username: ProxySecret::new(username.to_owned()),
            password: ProxySecret::new(password.to_owned()),
        })
    }
}

/// Every proxy passes unless told otherwise.
#[derive(Clone)]
struct Prober(Arc<AtomicBool>);

impl ProxyProber for Prober {
    async fn passes(&self, _: &ProxyUpstream) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Ada and Bob, agents of the team, each with a computer in `computer`'s
/// state.
#[derive(Clone)]
struct World {
    store: FakeStore,
    computer: Arc<Mutex<ComputerState>>,
}

impl TeamAgentRepository for World {
    type Err = FakeError;

    async fn create_account(&self, _: &NewAgentAccount) -> Result<CreatedAccount, FakeError> {
        Err(FakeError)
    }

    async fn delete_account(&self, _: &MacroUserIdStr<'_>) -> Result<(), FakeError> {
        Err(FakeError)
    }

    async fn remove_seat(&self, _: &MacroUserIdStr<'_>) -> Result<(), FakeError> {
        Err(FakeError)
    }

    async fn get(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<TeamAgentRecord>, FakeError> {
        if ![ADA, BOB].contains(&user_id.as_ref()) {
            return Ok(None);
        }
        let country = self
            .store
            .0
            .lock()
            .unwrap()
            .countries
            .iter()
            .find(|(agent, _)| agent.as_ref() == user_id.as_ref())
            .map(|(_, country)| *country)
            .unwrap_or_default();
        Ok(Some(TeamAgentRecord {
            user_id: user_id.clone().into_owned(),
            team_id: Uuid::parse_str(TEAM).unwrap(),
            created_by: None,
            persona_seed: PersonaSeed {
                creator_id: None,
                name: "Ada".to_owned(),
                job_description: String::new(),
                personality: String::new(),
                voice: None,
            },
            created_at: at(0),
            first_online_at: None,
            browser_country: country,
        }))
    }

    async fn list_for_team(&self, _: Uuid) -> Result<Vec<TeamAgentRecord>, FakeError> {
        Err(FakeError)
    }

    async fn mark_online(&self, _: &MacroUserIdStr<'_>) -> Result<(), FakeError> {
        Err(FakeError)
    }

    async fn set_browser_country(
        &self,
        user_id: &MacroUserIdStr<'_>,
        country: ProxyCountry,
    ) -> Result<(), FakeError> {
        let mut state = self.store.0.lock().unwrap();
        state
            .countries
            .retain(|(agent, _)| agent.as_ref() != user_id.as_ref());
        state
            .countries
            .push((user_id.clone().into_owned(), country));
        Ok(())
    }
}

impl Computers for World {
    async fn purchase(&self, _: ComputerPurchase) -> Result<ComputerId, TeamAgentError> {
        Err(TeamAgentError::NotFound)
    }

    async fn computer_for_agent(
        &self,
        _: Uuid,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<ComputerId>, TeamAgentError> {
        Ok(Some(ComputerId::new_from_uuid(Uuid::from_u128(1))))
    }

    async fn agent_of(
        &self,
        _: ComputerId,
    ) -> Result<Option<MacroUserIdStr<'static>>, TeamAgentError> {
        Err(TeamAgentError::NotFound)
    }

    async fn state(&self, _: Uuid, _: ComputerId) -> Result<ComputerState, TeamAgentError> {
        Ok(*self.computer.lock().unwrap())
    }

    async fn details(&self, _: Uuid, _: ComputerId) -> Result<ComputerDetails, TeamAgentError> {
        Err(TeamAgentError::NotFound)
    }

    async fn require_purchase_rollout(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> Result<(), TeamAgentError> {
        Ok(())
    }

    async fn release(&self, _: Uuid, _: ComputerId) -> Result<(), TeamAgentError> {
        Ok(())
    }

    async fn agent_online(&self, _: Uuid, _: ComputerId) -> Result<(), TeamAgentError> {
        Ok(())
    }
}

struct Addresses;

impl EnrollmentEnvironment for Addresses {
    fn environment(&self) -> Result<Vec<(&'static str, String)>, TeamAgentError> {
        Ok(vec![(
            "MACRO_GATEWAY",
            "https://gateway.example.com".to_owned(),
        )])
    }
}

type Pool = BrowserProxyServiceImpl<FakeStore, PlainCipher, Prober, World, World, Addresses>;

fn pool() -> (Pool, World, Prober) {
    let world = World {
        store: FakeStore::default(),
        computer: Arc::new(Mutex::new(ComputerState::Ready)),
    };
    let prober = Prober(Arc::new(AtomicBool::new(true)));
    let pool = BrowserProxyServiceImpl::new(
        world.store.clone(),
        PlainCipher,
        prober.clone(),
        world.clone(),
        world.clone(),
        Addresses,
    );
    (pool, world, prober)
}

fn residential_proxy(network: &AgentBrowserNetwork) -> Uuid {
    match network {
        AgentBrowserNetwork::Residential { proxy_id, .. } => *proxy_id,
        AgentBrowserNetwork::Direct { .. } => panic!("expected residential, got {network:?}"),
    }
}

fn kinds(
    world: &World,
    agent: &str,
) -> Vec<(BrowserNetworkEventKind, Option<BrowserNetworkEventReason>)> {
    world
        .store
        .0
        .lock()
        .unwrap()
        .events
        .iter()
        .filter(|(holder, _)| holder.as_ref() == agent)
        .map(|(_, event)| (event.kind, event.reason))
        .collect()
}

#[tokio::test]
async fn an_agent_leases_a_free_proxy_in_its_country_with_its_sign_in_and_macros_hosts_bypassed() {
    let (pool, world, _) = pool();
    pool.import(
        vec![
            imported("de.gate.example", ProxyCountry::De, "pw"),
            imported("us.gate.example", ProxyCountry::Us, "pw"),
        ],
        at(0),
    )
    .await
    .unwrap();

    let network = pool.own_network(agent_receipt(ADA)).await.unwrap();

    let AgentBrowserNetwork::Residential {
        country,
        time_zone,
        locale,
        upstream,
        bypass,
        ..
    } = network
    else {
        panic!("expected residential");
    };
    assert_eq!(country, ProxyCountry::Us);
    assert_eq!(time_zone, "America/New_York");
    assert_eq!(locale, "en-US");
    assert_eq!(upstream.host, "us.gate.example");
    assert_eq!(upstream.username.expose(), "pool-user");
    assert_eq!(upstream.password.expose(), "pw");
    assert_eq!(bypass, vec!["gateway.example.com"]);
    assert_eq!(
        kinds(&world, ADA),
        vec![(BrowserNetworkEventKind::Leased, None)]
    );
}

#[tokio::test]
async fn with_no_proxy_free_the_browser_runs_direct_and_moves_to_one_a_refill_frees() {
    let (pool, world, _) = pool();
    pool.import(
        vec![imported("one.gate.example", ProxyCountry::Us, "pw")],
        at(0),
    )
    .await
    .unwrap();
    residential_proxy(&pool.own_network(agent_receipt(ADA)).await.unwrap());

    // Bob finds the pool empty: direct, in line, said once however often
    // his computer asks.
    let network = pool.own_network(agent_receipt(BOB)).await.unwrap();
    assert_eq!(
        network,
        AgentBrowserNetwork::Direct {
            reason: DirectReason::NoResidentialIp
        }
    );
    let renewed = pool
        .renew(agent_receipt(BOB), RenewLease { proxy_id: None })
        .await
        .unwrap();
    assert_eq!(renewed.lease, LeaseRenewal::None);
    assert_eq!(pool.counts().await.unwrap().waiting, 1);

    let report = pool
        .import(
            vec![imported("two.gate.example", ProxyCountry::Us, "pw")],
            at(5),
        )
        .await
        .unwrap();

    assert_eq!(report.added, 1);
    assert_eq!(report.assigned, 1);
    let renewed = pool
        .renew(agent_receipt(BOB), RenewLease { proxy_id: None })
        .await
        .unwrap();
    assert_eq!(renewed.lease, LeaseRenewal::Changed);
    let network = pool.own_network(agent_receipt(BOB)).await.unwrap();
    assert_eq!(
        Some(residential_proxy(&network)),
        world
            .store
            .0
            .lock()
            .unwrap()
            .proxies
            .iter()
            .find(|row| row.proxy.host == "two.gate.example")
            .map(|row| row.proxy.id)
    );
    assert_eq!(
        kinds(&world, BOB),
        vec![
            (
                BrowserNetworkEventKind::Direct,
                Some(BrowserNetworkEventReason::PoolEmpty)
            ),
            (BrowserNetworkEventKind::Leased, None),
        ]
    );
}

#[tokio::test]
async fn the_line_is_served_oldest_first() {
    let (pool, _, _) = pool();
    assert!(matches!(
        pool.own_network(agent_receipt(BOB)).await.unwrap(),
        AgentBrowserNetwork::Direct { .. }
    ));
    assert!(matches!(
        pool.own_network(agent_receipt(ADA)).await.unwrap(),
        AgentBrowserNetwork::Direct { .. }
    ));

    pool.import(
        vec![imported("one.gate.example", ProxyCountry::Us, "pw")],
        at(5),
    )
    .await
    .unwrap();

    // Bob asked first.
    assert_eq!(
        pool.renew(agent_receipt(BOB), RenewLease { proxy_id: None })
            .await
            .unwrap()
            .lease,
        LeaseRenewal::Changed
    );
    assert_eq!(
        pool.renew(agent_receipt(ADA), RenewLease { proxy_id: None })
            .await
            .unwrap()
            .lease,
        LeaseRenewal::None
    );
}

#[tokio::test]
async fn a_proxy_failing_mid_use_moves_the_agent_to_another_never_direct_while_one_is_free() {
    let (pool, world, prober) = pool();
    pool.import(
        vec![
            imported("one.gate.example", ProxyCountry::Us, "pw"),
            imported("two.gate.example", ProxyCountry::Us, "pw"),
        ],
        at(0),
    )
    .await
    .unwrap();
    let first = residential_proxy(&pool.own_network(agent_receipt(ADA)).await.unwrap());

    prober.0.store(false, Ordering::SeqCst);
    pool.report_failed(agent_receipt(ADA), ProxyFailed { proxy_id: first })
        .await
        .unwrap();

    let renewed = pool
        .renew(
            agent_receipt(ADA),
            RenewLease {
                proxy_id: Some(first),
            },
        )
        .await
        .unwrap();
    assert_eq!(renewed.lease, LeaseRenewal::Changed);
    let second = residential_proxy(&pool.own_network(agent_receipt(ADA)).await.unwrap());
    assert_ne!(second, first);
    assert_eq!(
        kinds(&world, ADA),
        vec![
            (BrowserNetworkEventKind::Leased, None),
            (
                BrowserNetworkEventKind::Released,
                Some(BrowserNetworkEventReason::Bad)
            ),
            (
                BrowserNetworkEventKind::Moved,
                Some(BrowserNetworkEventReason::Bad)
            ),
        ]
    );

    // With no other proxy free, the agent's next failure leaves it direct.
    pool.report_failed(agent_receipt(ADA), ProxyFailed { proxy_id: second })
        .await
        .unwrap();
    assert_eq!(
        pool.renew(
            agent_receipt(ADA),
            RenewLease {
                proxy_id: Some(second)
            }
        )
        .await
        .unwrap()
        .lease,
        LeaseRenewal::None
    );
}

#[tokio::test]
async fn an_agent_can_only_report_its_own_proxy_and_only_macros_check_makes_it_bad() {
    let (pool, world, prober) = pool();
    pool.import(
        vec![
            imported("one.gate.example", ProxyCountry::Us, "pw"),
            imported("two.gate.example", ProxyCountry::Us, "pw"),
        ],
        at(0),
    )
    .await
    .unwrap();
    let adas = residential_proxy(&pool.own_network(agent_receipt(ADA)).await.unwrap());
    let bobs = residential_proxy(&pool.own_network(agent_receipt(BOB)).await.unwrap());

    prober.0.store(false, Ordering::SeqCst);
    pool.report_failed(agent_receipt(ADA), ProxyFailed { proxy_id: bobs })
        .await
        .unwrap();
    prober.0.store(true, Ordering::SeqCst);
    pool.report_failed(agent_receipt(ADA), ProxyFailed { proxy_id: adas })
        .await
        .unwrap();

    assert_eq!(pool.counts().await.unwrap().bad, 0);
    assert!(
        world
            .store
            .0
            .lock()
            .unwrap()
            .proxies
            .iter()
            .all(|row| row.healthy && row.lease.is_some())
    );
}

#[tokio::test]
async fn an_agent_moves_to_its_country_once_a_proxy_there_is_free() {
    let (pool, world, _) = pool();
    pool.import(
        vec![imported("us.gate.example", ProxyCountry::Us, "pw")],
        at(0),
    )
    .await
    .unwrap();
    let us = residential_proxy(&pool.own_network(agent_receipt(ADA)).await.unwrap());
    world
        .set_browser_country(&user(ADA), ProxyCountry::De)
        .await
        .unwrap();

    // Nothing in Germany yet: it keeps its IP.
    assert_eq!(
        pool.renew(agent_receipt(ADA), RenewLease { proxy_id: Some(us) })
            .await
            .unwrap()
            .lease,
        LeaseRenewal::Kept
    );

    pool.import(
        vec![imported("de.gate.example", ProxyCountry::De, "pw")],
        at(5),
    )
    .await
    .unwrap();

    assert_eq!(
        pool.renew(agent_receipt(ADA), RenewLease { proxy_id: Some(us) })
            .await
            .unwrap()
            .lease,
        LeaseRenewal::Changed
    );
    let AgentBrowserNetwork::Residential {
        country, time_zone, ..
    } = pool.own_network(agent_receipt(ADA)).await.unwrap()
    else {
        panic!("expected residential");
    };
    assert_eq!(country, ProxyCountry::De);
    assert_eq!(time_zone, "Europe/Berlin");
    assert_eq!(
        kinds(&world, ADA).last(),
        Some(&(
            BrowserNetworkEventKind::Moved,
            Some(BrowserNetworkEventReason::Country)
        ))
    );
}

#[tokio::test]
async fn a_rebinding_agent_gets_its_last_proxy_back_when_it_is_free() {
    let (pool, world, _) = pool();
    pool.import(
        vec![
            imported("one.gate.example", ProxyCountry::Us, "pw"),
            imported("two.gate.example", ProxyCountry::Us, "pw"),
            imported("three.gate.example", ProxyCountry::Us, "pw"),
        ],
        at(0),
    )
    .await
    .unwrap();
    // Bob takes the first, Ada the second.
    residential_proxy(&pool.own_network(agent_receipt(BOB)).await.unwrap());
    let adas = residential_proxy(&pool.own_network(agent_receipt(ADA)).await.unwrap());
    world
        .store
        .release(&user(ADA), BrowserNetworkEventReason::Stale)
        .await
        .unwrap();

    let again = residential_proxy(&pool.own_network(agent_receipt(ADA)).await.unwrap());

    assert_eq!(again, adas);
}

#[tokio::test]
async fn a_lease_ends_when_renewals_stop_but_a_sleeping_computer_keeps_it_through_the_grace() {
    let (pool, world, _) = pool();
    pool.import(
        vec![imported("one.gate.example", ProxyCountry::Us, "pw")],
        at(0),
    )
    .await
    .unwrap();
    let proxy = residential_proxy(&pool.own_network(agent_receipt(ADA)).await.unwrap());
    world.store.0.lock().unwrap().proxies[0].lease = Some((user(ADA), at(0)));

    // Asleep for half an hour: kept.
    *world.computer.lock().unwrap() = ComputerState::Paused;
    let report = pool.round(at(30)).await.unwrap();
    assert_eq!(report.expired, 0);

    // Asleep past the grace window: released, and a waking computer's
    // renewal finds no lease (it reads again and gets a new one).
    let report = pool.round(at(25 * 60)).await.unwrap();
    assert_eq!(report.expired, 1);
    assert_eq!(
        kinds(&world, ADA).last(),
        Some(&(
            BrowserNetworkEventKind::Released,
            Some(BrowserNetworkEventReason::PausedGrace)
        ))
    );

    // Awake but silent (crashed, or a lost host): released after 15 minutes.
    *world.computer.lock().unwrap() = ComputerState::Ready;
    let again = residential_proxy(&pool.own_network(agent_receipt(ADA)).await.unwrap());
    assert_eq!(again, proxy);
    world.store.0.lock().unwrap().proxies[0].lease = Some((user(ADA), at(30 * 60)));
    assert_eq!(pool.round(at(30 * 60 + 10)).await.unwrap().expired, 0);
    assert_eq!(pool.round(at(30 * 60 + 16)).await.unwrap().expired, 1);
    assert_eq!(
        kinds(&world, ADA).last(),
        Some(&(
            BrowserNetworkEventKind::Released,
            Some(BrowserNetworkEventReason::Stale)
        ))
    );
}

#[tokio::test]
async fn a_renewal_that_raced_the_sweep_keeps_its_lease() {
    let (_, world, _) = pool();
    let store = world.store.clone();
    store
        .insert(&StoredProxy {
            id: Uuid::from_u128(7),
            scheme: ProxyScheme::Http,
            host: "one.gate.example".to_owned(),
            port: 8000,
            country: ProxyCountry::Us,
            credentials: EncryptedProxyCredentials {
                ciphertext: b"pool-user\npw".to_vec(),
                kms_key_id: "test-key".to_owned(),
                encryption_version: 1,
            },
            expires_at: None,
        })
        .await
        .unwrap();
    store.0.lock().unwrap().proxies[0].lease = Some((user(ADA), at(0)));
    let stale = store.stale_leases(at(20)).await.unwrap();
    assert_eq!(stale.len(), 1);

    // The computer renews between the sweep's read and its release.
    store
        .renew(&user(ADA), Uuid::from_u128(7), at(19))
        .await
        .unwrap();

    assert!(
        !store
            .release_stale(&stale[0], BrowserNetworkEventReason::Stale)
            .await
            .unwrap()
    );
    assert!(store.lease_of(&user(ADA)).await.unwrap().is_some());
}

#[tokio::test]
async fn a_lapsed_proxy_moves_its_agent_to_another() {
    let (pool, world, _) = pool();
    // Computers read on the wall clock, so the expiry is a day from now.
    let now = Utc::now();
    let mut lapsing = imported("old.gate.example", ProxyCountry::Us, "pw");
    lapsing.expires_at = Some(now + Duration::days(1));
    pool.import(vec![lapsing], now).await.unwrap();
    let old = residential_proxy(&pool.own_network(agent_receipt(ADA)).await.unwrap());
    pool.import(
        vec![imported("new.gate.example", ProxyCountry::Us, "pw")],
        now,
    )
    .await
    .unwrap();

    let report = pool.round(now + Duration::days(2)).await.unwrap();

    assert_eq!(report.lapsed, 1);
    assert_eq!(report.assigned, 1);
    assert_eq!(
        pool.renew(
            agent_receipt(ADA),
            RenewLease {
                proxy_id: Some(old)
            }
        )
        .await
        .unwrap()
        .lease,
        LeaseRenewal::Changed
    );
    assert_eq!(
        kinds(&world, ADA).last(),
        Some(&(
            BrowserNetworkEventKind::Moved,
            Some(BrowserNetworkEventReason::Lapsed)
        ))
    );
}

#[tokio::test]
async fn reimporting_a_list_is_idempotent_and_a_rotated_password_revives_a_bad_proxy() {
    let (pool, world, prober) = pool();
    let list = vec![
        imported("one.gate.example", ProxyCountry::Us, "shared"),
        imported("two.gate.example", ProxyCountry::Us, "shared"),
    ];
    let first = pool.import(list.clone(), at(0)).await.unwrap();
    assert_eq!(first.added, 2);

    let again = pool.import(list, at(1)).await.unwrap();
    assert_eq!((again.added, again.rotated, again.unchanged), (0, 0, 2));

    // One goes bad; the provider rotates its password.
    prober.0.store(false, Ordering::SeqCst);
    pool.round(at(2)).await.unwrap();
    pool.round(at(3)).await.unwrap();
    pool.round(at(4)).await.unwrap();
    assert_eq!(pool.counts().await.unwrap().bad, 2);
    prober.0.store(true, Ordering::SeqCst);

    let rotated = pool
        .import(
            vec![imported("one.gate.example", ProxyCountry::Us, "rotated")],
            at(5),
        )
        .await
        .unwrap();

    assert_eq!(rotated.rotated, 1);
    let counts = pool.counts().await.unwrap();
    assert_eq!((counts.usable, counts.bad), (1, 1));
    assert_eq!(world.store.0.lock().unwrap().proxies.len(), 2);
}

#[tokio::test]
async fn a_proxy_goes_bad_after_three_failed_checks_in_a_row_and_a_pass_resets_the_count() {
    let (pool, _, prober) = pool();
    pool.import(
        vec![imported("one.gate.example", ProxyCountry::Us, "pw")],
        at(0),
    )
    .await
    .unwrap();

    prober.0.store(false, Ordering::SeqCst);
    assert_eq!(pool.round(at(10)).await.unwrap().marked_bad, 0);
    assert_eq!(pool.round(at(20)).await.unwrap().marked_bad, 0);
    prober.0.store(true, Ordering::SeqCst);
    pool.round(at(30)).await.unwrap();
    prober.0.store(false, Ordering::SeqCst);
    assert_eq!(pool.round(at(40)).await.unwrap().marked_bad, 0);
    assert_eq!(pool.round(at(50)).await.unwrap().marked_bad, 0);
    assert_eq!(pool.round(at(60)).await.unwrap().marked_bad, 1);
}

#[tokio::test]
async fn a_round_reports_a_pool_with_agents_waiting_as_exhausted() {
    let (pool, _, _) = pool();
    pool.own_network(agent_receipt(ADA)).await.unwrap();

    let report = pool.round(at(1)).await.unwrap();

    assert_eq!(report.counts.waiting, 1);
    assert_eq!(report.counts.free(), 0);
}

#[tokio::test]
async fn an_account_that_isnt_an_agent_of_the_team_gets_nothing() {
    let (pool, _, _) = pool();
    pool.import(
        vec![imported("one.gate.example", ProxyCountry::Us, "pw")],
        at(0),
    )
    .await
    .unwrap();

    let stranger = EntityAccessReceipt::dangerously_assert_authenticated_user(
        user("macro|person@example.com"),
        TEAM,
        EntityType::Team,
    );
    let other_team = EntityAccessReceipt::dangerously_assert_authenticated_user(
        user(ADA),
        "0193a1b2-0000-7000-8000-0000000000bb",
        EntityType::Team,
    );

    assert!(matches!(
        pool.own_network(stranger).await,
        Err(TeamAgentError::NotFound)
    ));
    assert!(matches!(
        pool.own_network(other_team).await,
        Err(TeamAgentError::NotFound)
    ));
    assert_eq!(pool.counts().await.unwrap().leased, 0);
}

#[tokio::test]
async fn an_admin_pages_an_agents_events_newest_first() {
    let (pool, _, _) = pool();
    // Direct, then leased (computers read on the wall clock).
    pool.own_network(agent_receipt(ADA)).await.unwrap();
    pool.import(
        vec![
            imported("one.gate.example", ProxyCountry::Us, "pw"),
            imported("two.gate.example", ProxyCountry::Us, "pw"),
        ],
        Utc::now(),
    )
    .await
    .unwrap();

    let first = pool
        .events(admin_receipt(), &user(ADA), None, 1)
        .await
        .unwrap();
    assert_eq!(first.entries.len(), 1);
    assert_eq!(first.entries[0].kind, BrowserNetworkEventKind::Leased);
    let cursor = first.next_cursor.expect("a full page has a cursor");

    let second = pool
        .events(admin_receipt(), &user(ADA), Some(cursor), 10)
        .await
        .unwrap();
    assert_eq!(
        second
            .entries
            .iter()
            .map(|event| event.kind)
            .collect::<Vec<_>>(),
        vec![BrowserNetworkEventKind::Direct]
    );
    assert_eq!(second.next_cursor, None);

    assert!(matches!(
        pool.events(admin_receipt(), &user("macro|person@example.com"), None, 10)
            .await,
        Err(TeamAgentError::NotFound)
    ));
}

#[test]
fn a_provider_list_parses_with_shared_credentials_comments_and_colons_in_passwords() {
    let proxies = parse_proxy_list(
        "# ten static IPs\n\n203.0.113.10:12323:shared:p@ss:word\n203.0.113.11:12323:shared:p@ss:word\n",
        ProxyCountry::Us,
        ProxyScheme::Http,
        None,
    )
    .unwrap();

    assert_eq!(proxies.len(), 2);
    assert_eq!(proxies[0].host, "203.0.113.10");
    assert_eq!(proxies[0].port, 12323);
    assert_eq!(proxies[0].credentials.username.expose(), "shared");
    assert_eq!(proxies[0].credentials.password.expose(), "p@ss:word");
    assert_eq!(proxies[1].host, "203.0.113.11");
}

#[test]
fn a_bad_line_is_named_by_number_never_by_its_text() {
    for list in [
        "203.0.113.10:12323:shared\n",
        "203.0.113.10:0:shared:secret\n",
        "203.0.113.10:not-a-port:shared:secret\n",
        ":12323:shared:secret\n",
    ] {
        let error = parse_proxy_list(list, ProxyCountry::Us, ProxyScheme::Http, None).unwrap_err();
        assert_eq!(error, ProxyListError { line: 1 });
        assert!(!error.to_string().contains("secret"));
    }
}

#[tokio::test]
async fn a_computer_waiting_for_a_quiet_moment_keeps_the_lease_it_was_given() {
    let (pool, world, _) = pool();
    assert!(matches!(
        pool.own_network(agent_receipt(ADA)).await.unwrap(),
        AgentBrowserNetwork::Direct { .. }
    ));
    pool.import(
        vec![imported("one.gate.example", ProxyCountry::Us, "pw")],
        at(0),
    )
    .await
    .unwrap();
    world.store.0.lock().unwrap().proxies[0].lease = Some((user(ADA), at(0)));

    // Still direct, busy: it renews with no proxy for 20 minutes.
    assert_eq!(
        pool.renew(agent_receipt(ADA), RenewLease { proxy_id: None })
            .await
            .unwrap()
            .lease,
        LeaseRenewal::Changed
    );

    let renewed_at = world.store.0.lock().unwrap().proxies[0]
        .lease
        .as_ref()
        .map(|(_, renewed)| *renewed)
        .unwrap();
    assert!(renewed_at > at(0));
}
