use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use chrono::{DateTime, TimeZone, Utc};
use entity_access::domain::models::EntityType;
use macro_kms::{KmsCiphertext, KmsKeyArn, SchemeVersion, SealedDirect};
use macro_user_id::cowlike::CowLike;

use super::*;
use crate::domain::browser_network::{
    FailureReason, FallbackReason, FallbackReport, ProxyCountry, ProxyScheme, ProxySecret,
};
use crate::domain::models::{
    ComputerDetails, ComputerId, ComputerPurchase, CreatedAccount, NewAgentAccount, PersonaSeed,
    TeamAgentRecord,
};

mod fake_store;
use fake_store::{FakeError, FakeStore, ProxyRow};

const TEAM: &str = "0193a1b2-0000-7000-8000-0000000000aa";
const ADA: &str = "macro|ada@agents.macro.invalid";
const BOB: &str = "macro|bob@agents.macro.invalid";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn at(minutes: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap() + Duration::minutes(minutes)
}

fn agent_caller(agent: &str) -> ComputerCaller {
    ComputerCaller {
        agent: user(agent),
        team: Uuid::parse_str(TEAM).unwrap(),
    }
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
        host: host.parse().unwrap(),
        port: std::num::NonZeroU16::new(8000).unwrap(),
        country,
        credentials: ProxyCredentials {
            username: ProxySecret::new("pool-user".to_owned()),
            password: ProxySecret::new(password.to_owned()),
        },
        expires_at: None,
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
    ) -> Result<SealedDirect, FakeError> {
        Ok(SealedDirect {
            ciphertext: KmsCiphertext::for_tests(
                format!(
                    "{}\n{}",
                    credentials.username.expose(),
                    credentials.password.expose()
                )
                .into_bytes(),
            ),
            kms_key_id: KmsKeyArn::new("test-key".to_owned()).unwrap(),
            version: SchemeVersion::new(1),
        })
    }

    async fn decrypt(
        &self,
        _: Uuid,
        encrypted: &SealedDirect,
    ) -> Result<ProxyCredentials, FakeError> {
        let text =
            String::from_utf8(encrypted.ciphertext.as_bytes().to_vec()).map_err(|_| FakeError)?;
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
    async fn probe(&self, _: &ProxyUpstream) -> ProbeVerdict {
        if self.0.load(Ordering::SeqCst) {
            ProbeVerdict::Passed
        } else {
            ProbeVerdict::Failed
        }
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
                portrait: None,
            },
            created_at: at(0),
            first_online_at: None,
            activity: None,
            browser_country: country,
        }))
    }

    async fn list_for_team(&self, _: Uuid) -> Result<Vec<TeamAgentRecord>, FakeError> {
        Err(FakeError)
    }

    async fn mark_online(&self, _: &MacroUserIdStr<'_>) -> Result<(), FakeError> {
        Err(FakeError)
    }

    async fn update_profile(
        &self,
        _: &MacroUserIdStr<'_>,
        _: Uuid,
        _: &crate::domain::models::TeamAgentProfileChange,
    ) -> Result<bool, FakeError> {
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

    async fn set_browser_network_key(
        &self,
        _: &MacroUserIdStr<'_>,
        _: Option<crate::domain::browser_network::key::BrowserNetworkKeyHash>,
    ) -> Result<(), FakeError> {
        Err(FakeError)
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
    world.set_clock(at(0));
    (pool, world, prober)
}

impl World {
    /// Set the database's clock.
    fn set_clock(&self, time: DateTime<Utc>) {
        self.store.0.lock().unwrap().clock = time;
    }

    fn proxy_id(&self, host: &str) -> Uuid {
        self.store
            .0
            .lock()
            .unwrap()
            .proxies
            .iter()
            .find(|row| row.proxy.host.as_str() == host)
            .map(|row| row.proxy.id)
            .unwrap()
    }
}

/// The proxy and generation of a residential network.
fn lease(network: &AgentBrowserNetwork) -> (Uuid, i64) {
    match network {
        AgentBrowserNetwork::Residential {
            proxy_id,
            generation,
            ..
        } => (*proxy_id, *generation),
        AgentBrowserNetwork::Direct { .. } => panic!("expected residential, got {network:?}"),
    }
}

/// A fallback the computer applied, named `id`, from no lease.
fn fallback(reason: FallbackReason, id: u128) -> Option<FallbackReport> {
    Some(FallbackReport {
        reason,
        id: Uuid::from_u128(id),
        proxy_id: None,
        generation: None,
    })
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
async fn only_the_computers_browser_network_key_reaches_the_network() {
    let (pool, world, _) = pool();
    let key = crate::domain::browser_network::key::BrowserNetworkKey::mint();
    world
        .store
        .0
        .lock()
        .unwrap()
        .keys
        .push((key.hash(), agent_caller(ADA)));

    assert_eq!(pool.computer(&key).await.unwrap(), agent_caller(ADA));
    // Another key (an older guest's, or one never issued) is refused.
    let other = crate::domain::browser_network::key::BrowserNetworkKey::mint();
    assert!(matches!(
        pool.computer(&other).await,
        Err(TeamAgentError::Forbidden(_))
    ));
}

#[tokio::test]
async fn an_agent_leases_a_free_proxy_in_its_country_with_its_sign_in_and_macros_hosts_bypassed() {
    let (pool, world, _) = pool();
    pool.import(vec![
        imported("de.gate.example", ProxyCountry::DE, "pw"),
        imported("us.gate.example", ProxyCountry::US, "pw"),
    ])
    .await
    .unwrap();

    let network = pool.own_network(agent_caller(ADA)).await.unwrap();

    let AgentBrowserNetwork::Residential {
        generation,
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
    assert_eq!(generation, 1);
    assert_eq!(country, ProxyCountry::US);
    assert_eq!(time_zone, chrono_tz::America::New_York);
    assert_eq!(locale, "en-US");
    assert_eq!(upstream.host.as_str(), "us.gate.example");
    assert_eq!(upstream.username.expose(), "pool-user");
    assert_eq!(upstream.password.expose(), "pw");
    assert_eq!(bypass, vec!["gateway.example.com"]);
    assert_eq!(
        kinds(&world, ADA),
        vec![(BrowserNetworkEventKind::Leased, None)]
    );
}

#[tokio::test]
async fn an_agents_exit_is_the_proxy_it_leases_with_its_sign_in_and_none_without_one_and_asking_takes_nothing()
 {
    let (pool, world, _) = pool();
    pool.import(vec![imported("one.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();

    // Asking for an exit takes no lease: Ada has none yet.
    assert_eq!(pool.exit_of(&user(ADA)).await.unwrap(), None);
    assert!(kinds(&world, ADA).is_empty());

    lease(&pool.own_network(agent_caller(ADA)).await.unwrap());
    let exit = pool.exit_of(&user(ADA)).await.unwrap().expect("an exit");
    assert_eq!(exit.host.as_str(), "one.gate.example");
    assert_eq!(exit.username.expose(), "pool-user");
    assert_eq!(exit.password.expose(), "pw");
    // Bob waits in line, browsing directly: no exit.
    pool.own_network(agent_caller(BOB)).await.unwrap();
    assert_eq!(pool.exit_of(&user(BOB)).await.unwrap(), None);
}

#[tokio::test]
async fn with_no_proxy_free_the_browser_runs_direct_and_moves_to_one_a_refill_frees() {
    let (pool, world, _) = pool();
    pool.import(vec![imported("one.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();
    lease(&pool.own_network(agent_caller(ADA)).await.unwrap());

    // Bob finds the pool empty: direct, in line, said once however often
    // his computer asks.
    let network = pool.own_network(agent_caller(BOB)).await.unwrap();
    assert_eq!(
        network,
        AgentBrowserNetwork::Direct {
            reason: DirectReason::NoResidentialIp
        }
    );
    let renewed = pool
        .renew(
            agent_caller(BOB),
            RenewLease {
                proxy_id: None,
                generation: None,
                fallback: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(renewed.lease, LeaseRenewal::None);
    assert_eq!(pool.counts().await.unwrap().waiting, 1);

    world.set_clock(at(5));
    let report = pool
        .import(vec![imported("two.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();

    assert_eq!(report.added, 1);
    assert_eq!(report.assigned, 1);
    let renewed = pool
        .renew(
            agent_caller(BOB),
            RenewLease {
                proxy_id: None,
                generation: None,
                fallback: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(renewed.lease, LeaseRenewal::Changed);
    let network = pool.own_network(agent_caller(BOB)).await.unwrap();
    assert_eq!(lease(&network).0, world.proxy_id("two.gate.example"));
    assert_eq!(
        kinds(&world, BOB),
        vec![
            (
                BrowserNetworkEventKind::Direct,
                Some(BrowserNetworkEventReason::NoneFree)
            ),
            (BrowserNetworkEventKind::Leased, None),
        ]
    );
}

#[tokio::test]
async fn the_line_is_served_oldest_first() {
    let (pool, world, _) = pool();
    assert!(matches!(
        pool.own_network(agent_caller(BOB)).await.unwrap(),
        AgentBrowserNetwork::Direct { .. }
    ));
    world.set_clock(at(1));
    assert!(matches!(
        pool.own_network(agent_caller(ADA)).await.unwrap(),
        AgentBrowserNetwork::Direct { .. }
    ));

    world.set_clock(at(5));
    pool.import(vec![imported("one.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();

    // Bob asked first.
    let direct = RenewLease {
        proxy_id: None,
        generation: None,
        fallback: None,
    };
    assert_eq!(
        pool.renew(agent_caller(BOB), direct).await.unwrap().lease,
        LeaseRenewal::Changed
    );
    assert_eq!(
        pool.renew(agent_caller(ADA), direct).await.unwrap().lease,
        LeaseRenewal::None
    );
}

#[tokio::test]
async fn a_proxy_failing_mid_use_moves_the_agent_to_another_never_direct_while_one_is_free() {
    let (pool, world, prober) = pool();
    pool.import(vec![
        imported("one.gate.example", ProxyCountry::US, "pw"),
        imported("two.gate.example", ProxyCountry::US, "pw"),
    ])
    .await
    .unwrap();
    let (first, generation) = lease(&pool.own_network(agent_caller(ADA)).await.unwrap());

    prober.0.store(false, Ordering::SeqCst);
    pool.report_failed(
        agent_caller(ADA),
        ProxyFailed {
            proxy_id: first,
            generation,
            reason: FailureReason::ProbeFailed,
            fallback_id: Uuid::from_u128(3841),
        },
    )
    .await
    .unwrap();

    let renewed = pool
        .renew(
            agent_caller(ADA),
            RenewLease {
                proxy_id: Some(first),
                generation: Some(generation),
                fallback: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(renewed.lease, LeaseRenewal::Changed);
    let (second, second_generation) = lease(&pool.own_network(agent_caller(ADA)).await.unwrap());
    assert_ne!(second, first);
    assert_eq!(
        kinds(&world, ADA),
        vec![
            (BrowserNetworkEventKind::Leased, None),
            (
                BrowserNetworkEventKind::Direct,
                Some(BrowserNetworkEventReason::ProbeFailed)
            ),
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

    // With no other proxy free, the agent's next failure leaves it direct,
    // said once.
    pool.report_failed(
        agent_caller(ADA),
        ProxyFailed {
            proxy_id: second,
            generation: second_generation,
            reason: FailureReason::ProbeFailed,
            fallback_id: Uuid::from_u128(3842),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        pool.renew(
            agent_caller(ADA),
            RenewLease {
                proxy_id: Some(second),
                generation: Some(second_generation),
                fallback: None,
            }
        )
        .await
        .unwrap()
        .lease,
        LeaseRenewal::None
    );
    assert_eq!(
        kinds(&world, ADA)[4..],
        [
            (
                BrowserNetworkEventKind::Direct,
                Some(BrowserNetworkEventReason::ProbeFailed)
            ),
            (
                BrowserNetworkEventKind::Released,
                Some(BrowserNetworkEventReason::Bad)
            ),
            (
                BrowserNetworkEventKind::Direct,
                Some(BrowserNetworkEventReason::NoneFree)
            ),
        ]
    );
}

#[tokio::test]
async fn a_computer_browsing_directly_for_its_own_reason_keeps_its_lease_and_is_recorded_once() {
    let (pool, world, _) = pool();
    pool.import(vec![imported("one.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();
    let (proxy_id, generation) = lease(&pool.own_network(agent_caller(ADA)).await.unwrap());
    let fallen_back = |reason, id| RenewLease {
        proxy_id: Some(proxy_id),
        generation: Some(generation),
        fallback: fallback(reason, id),
    };

    for _ in 0..2 {
        assert_eq!(
            pool.renew(
                agent_caller(ADA),
                fallen_back(FallbackReason::Unreachable, 1)
            )
            .await
            .unwrap()
            .lease,
            LeaseRenewal::Kept
        );
    }
    assert_eq!(
        pool.renew(
            agent_caller(ADA),
            fallen_back(FallbackReason::ForwarderExited, 2)
        )
        .await
        .unwrap()
        .lease,
        LeaseRenewal::Kept
    );

    assert_eq!(
        kinds(&world, ADA),
        vec![
            (BrowserNetworkEventKind::Leased, None),
            (
                BrowserNetworkEventKind::Direct,
                Some(BrowserNetworkEventReason::Unreachable)
            ),
            (
                BrowserNetworkEventKind::Direct,
                Some(BrowserNetworkEventReason::ForwarderExited)
            ),
        ]
    ); // It keeps its lease but runs directly: it has no exit to solve from.
    assert_eq!(pool.exit_of(&user(ADA)).await.unwrap(), None);
    // Back on its proxy, the exit is its proxy again.
    pool.renew(
        agent_caller(ADA),
        RenewLease {
            proxy_id: Some(proxy_id),
            generation: Some(generation),
            fallback: None,
        },
    )
    .await
    .unwrap();
    assert!(pool.exit_of(&user(ADA)).await.unwrap().is_some());
}

#[tokio::test]
async fn an_agent_can_only_report_its_own_current_lease_and_only_macros_check_makes_it_bad() {
    let (pool, world, prober) = pool();
    pool.import(vec![
        imported("one.gate.example", ProxyCountry::US, "pw"),
        imported("two.gate.example", ProxyCountry::US, "pw"),
    ])
    .await
    .unwrap();
    let (adas, adas_generation) = lease(&pool.own_network(agent_caller(ADA)).await.unwrap());
    let (bobs, bobs_generation) = lease(&pool.own_network(agent_caller(BOB)).await.unwrap());

    prober.0.store(false, Ordering::SeqCst);
    // Bob's proxy, and Ada's own at an older generation.
    pool.report_failed(
        agent_caller(ADA),
        ProxyFailed {
            proxy_id: bobs,
            generation: bobs_generation,
            reason: FailureReason::ProbeFailed,
            fallback_id: Uuid::from_u128(3843),
        },
    )
    .await
    .unwrap();
    pool.report_failed(
        agent_caller(ADA),
        ProxyFailed {
            proxy_id: adas,
            generation: adas_generation - 1,
            reason: FailureReason::ProbeFailed,
            fallback_id: Uuid::from_u128(3844),
        },
    )
    .await
    .unwrap();
    prober.0.store(true, Ordering::SeqCst);
    pool.report_failed(
        agent_caller(ADA),
        ProxyFailed {
            proxy_id: adas,
            generation: adas_generation,
            reason: FailureReason::ProbeFailed,
            fallback_id: Uuid::from_u128(3845),
        },
    )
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
            .all(|row| row.status == ProxyStatus::Healthy && row.lease.is_some())
    );
}

#[tokio::test]
async fn an_agent_moves_to_its_country_once_a_proxy_there_is_free() {
    let (pool, world, _) = pool();
    pool.import(vec![imported("us.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();
    let (us, generation) = lease(&pool.own_network(agent_caller(ADA)).await.unwrap());
    world
        .set_browser_country(&user(ADA), ProxyCountry::DE)
        .await
        .unwrap();
    let running = RenewLease {
        proxy_id: Some(us),
        generation: Some(generation),
        fallback: None,
    };

    // Nothing in Germany yet: it keeps its IP.
    assert_eq!(
        pool.renew(agent_caller(ADA), running).await.unwrap().lease,
        LeaseRenewal::Kept
    );

    pool.import(vec![imported("de.gate.example", ProxyCountry::DE, "pw")])
        .await
        .unwrap();

    assert_eq!(
        pool.renew(agent_caller(ADA), running).await.unwrap().lease,
        LeaseRenewal::Changed
    );
    let AgentBrowserNetwork::Residential {
        country, time_zone, ..
    } = pool.own_network(agent_caller(ADA)).await.unwrap()
    else {
        panic!("expected residential");
    };
    assert_eq!(country, ProxyCountry::DE);
    assert_eq!(time_zone, chrono_tz::Europe::Berlin);
    assert_eq!(
        kinds(&world, ADA)[1..],
        [
            (
                BrowserNetworkEventKind::Released,
                Some(BrowserNetworkEventReason::Country)
            ),
            (
                BrowserNetworkEventKind::Moved,
                Some(BrowserNetworkEventReason::Country)
            ),
        ]
    );
}

#[tokio::test]
async fn a_rotated_sign_in_changes_the_generation_so_the_computer_reloads() {
    let (pool, _, _) = pool();
    pool.import(vec![imported("one.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();
    let (proxy, generation) = lease(&pool.own_network(agent_caller(ADA)).await.unwrap());

    let report = pool
        .import(vec![imported(
            "one.gate.example",
            ProxyCountry::US,
            "rotated",
        )])
        .await
        .unwrap();
    assert_eq!(report.rotated, 1);

    assert_eq!(
        pool.renew(
            agent_caller(ADA),
            RenewLease {
                proxy_id: Some(proxy),
                generation: Some(generation),
                fallback: None,
            }
        )
        .await
        .unwrap()
        .lease,
        LeaseRenewal::Changed
    );
    let AgentBrowserNetwork::Residential {
        proxy_id,
        generation: reloaded,
        upstream,
        ..
    } = pool.own_network(agent_caller(ADA)).await.unwrap()
    else {
        panic!("expected residential");
    };
    assert_eq!((proxy_id, reloaded), (proxy, generation + 1));
    assert_eq!(upstream.password.expose(), "rotated");
}

#[tokio::test]
async fn an_agent_back_after_its_lease_ended_gets_its_last_proxy_when_it_is_free() {
    let (pool, world, _) = pool();
    pool.import(vec![
        imported("one.gate.example", ProxyCountry::US, "pw"),
        imported("two.gate.example", ProxyCountry::US, "pw"),
        imported("three.gate.example", ProxyCountry::US, "pw"),
    ])
    .await
    .unwrap();
    // Bob takes the first, Ada the second; Ada's computer goes silent.
    lease(&pool.own_network(agent_caller(BOB)).await.unwrap());
    let (adas, _) = lease(&pool.own_network(agent_caller(ADA)).await.unwrap());
    world.set_clock(at(10));
    lease(&pool.own_network(agent_caller(BOB)).await.unwrap());
    world.set_clock(at(16));
    assert_eq!(pool.round().await.expired, 1);

    let (again, _) = lease(&pool.own_network(agent_caller(ADA)).await.unwrap());

    assert_eq!(again, adas);
}

#[tokio::test]
async fn a_lease_ends_when_renewals_stop_but_a_sleeping_computer_keeps_it_through_the_grace() {
    let (pool, world, _) = pool();
    pool.import(vec![imported("one.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();
    let (proxy, _) = lease(&pool.own_network(agent_caller(ADA)).await.unwrap());

    // Asleep for half an hour: kept.
    *world.computer.lock().unwrap() = ComputerState::Paused;
    world.set_clock(at(30));
    assert_eq!(pool.round().await.expired, 0);

    // Asleep past the grace window: released, and a waking computer's
    // renewal finds no lease (it reads again and gets a new one).
    world.set_clock(at(61));
    assert_eq!(pool.round().await.expired, 1);
    assert_eq!(
        kinds(&world, ADA).last(),
        Some(&(
            BrowserNetworkEventKind::Released,
            Some(BrowserNetworkEventReason::PausedGrace)
        ))
    );

    // Awake but silent (crashed, or a lost host): released after 15 minutes.
    *world.computer.lock().unwrap() = ComputerState::Ready;
    world.set_clock(at(90));
    let (again, _) = lease(&pool.own_network(agent_caller(ADA)).await.unwrap());
    assert_eq!(again, proxy);
    world.set_clock(at(100));
    assert_eq!(pool.round().await.expired, 0);
    world.set_clock(at(106));
    assert_eq!(pool.round().await.expired, 1);
    assert_eq!(
        kinds(&world, ADA).last(),
        Some(&(
            BrowserNetworkEventKind::Released,
            Some(BrowserNetworkEventReason::Stale)
        ))
    );
}

#[tokio::test]
async fn a_lapsed_proxy_moves_its_agent_to_another() {
    let (pool, world, _) = pool();
    let mut lapsing = imported("old.gate.example", ProxyCountry::US, "pw");
    lapsing.expires_at = Some(at(10));
    pool.import(vec![lapsing]).await.unwrap();
    let (old, generation) = lease(&pool.own_network(agent_caller(ADA)).await.unwrap());
    pool.import(vec![imported("new.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();

    world.set_clock(at(12));
    let report = pool.round().await;

    assert_eq!(report.lapsed, 1);
    assert_eq!(report.counts.leased, 1);
    assert_eq!(
        pool.renew(
            agent_caller(ADA),
            RenewLease {
                proxy_id: Some(old),
                generation: Some(generation),
                fallback: None,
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
async fn reimporting_a_list_is_idempotent_and_revives_a_bad_proxy_rotated_or_not() {
    let (pool, world, prober) = pool();
    let list = vec![
        imported("one.gate.example", ProxyCountry::US, "shared"),
        imported("two.gate.example", ProxyCountry::US, "shared"),
    ];
    let first = pool.import(list.clone()).await.unwrap();
    assert_eq!(first.added, 2);

    let again = pool.import(list.clone()).await.unwrap();
    assert_eq!(
        (again.added, again.rotated, again.revived, again.unchanged),
        (0, 0, 0, 2)
    );

    // Both go bad; the provider rotates one's password and fixes the other.
    prober.0.store(false, Ordering::SeqCst);
    for minute in [10, 21, 32] {
        world.set_clock(at(minute));
        pool.round().await;
    }
    assert_eq!(pool.counts().await.unwrap().bad, 2);
    prober.0.store(true, Ordering::SeqCst);

    let report = pool
        .import(vec![
            imported("one.gate.example", ProxyCountry::US, "rotated"),
            imported("two.gate.example", ProxyCountry::US, "shared"),
        ])
        .await
        .unwrap();

    assert_eq!((report.rotated, report.revived), (1, 1));
    let counts = pool.counts().await.unwrap();
    assert_eq!((counts.usable, counts.bad), (2, 0));
    assert_eq!(world.store.0.lock().unwrap().proxies.len(), 2);
}

#[tokio::test]
async fn a_proxy_goes_bad_after_two_failed_checks_in_a_row_and_a_pass_resets_the_count() {
    let (pool, world, prober) = pool();
    pool.import(vec![imported("one.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();

    let mut marked_bad = Vec::new();
    for (minute, passes) in [(10, false), (21, true), (32, false), (43, false)] {
        world.set_clock(at(minute));
        prober.0.store(passes, Ordering::SeqCst);
        marked_bad.push(pool.round().await.marked_bad);
    }

    assert_eq!(marked_bad, vec![0, 0, 0, 1]);
}

#[tokio::test]
async fn a_proxy_is_checked_once_per_interval_however_many_rounds_run() {
    let (pool, world, prober) = pool();
    pool.import(vec![imported("one.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();
    prober.0.store(false, Ordering::SeqCst);

    let checked: Vec<u32> = {
        let mut checked = Vec::new();
        for minute in [0, 1, 2, 9, 11] {
            world.set_clock(at(minute));
            checked.push(pool.round().await.checked);
        }
        checked
    };

    assert_eq!(checked, vec![1, 0, 0, 0, 1]);
    // Two checks, both failed: the second made it bad.
    assert_eq!(pool.counts().await.unwrap().bad, 1);
}

#[tokio::test]
async fn a_failing_step_doesnt_stop_the_rest_of_the_round() {
    let (pool, world, _) = pool();
    // A proxy whose sign-in won't decrypt fails its check; the line is
    // still served from the healthy one.
    pool.import(vec![imported("good.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();
    world.store.0.lock().unwrap().proxies.insert(
        0,
        ProxyRow {
            proxy: StoredProxy {
                id: Uuid::from_u128(9),
                scheme: ProxyScheme::Http,
                host: "broken.gate.example".parse().unwrap(),
                port: std::num::NonZeroU16::new(8000).unwrap(),
                country: ProxyCountry::US,
                credentials: SealedDirect {
                    ciphertext: KmsCiphertext::for_tests(b"undecryptable".to_vec()),
                    kms_key_id: KmsKeyArn::new("test-key".to_owned()).unwrap(),
                    version: SchemeVersion::new(1),
                },
                expires_at: None,
            },
            status: ProxyStatus::Healthy,
            failures: 0,
            generation: 0,
            last_checked: None,
            lease: Some((user(BOB), at(0))),
        },
    );
    {
        let mut state = world.store.0.lock().unwrap();
        state.waiting.push((user(ADA), at(0)));
        state.asked.push((user(ADA), at(0)));
    }

    let report = pool.round().await;

    assert_eq!(report.errors, 1);
    assert_eq!(report.checked, 1);
    assert_eq!(report.assigned, 1);
    assert_eq!(report.counts.leased, 2);
}

#[tokio::test]
async fn a_round_reports_a_pool_with_asking_agents_waiting_as_exhausted() {
    let (pool, world, _) = pool();
    pool.own_network(agent_caller(ADA)).await.unwrap();

    world.set_clock(at(1));
    let report = pool.round().await;
    assert_eq!(report.counts.waiting, 1);
    assert_eq!(report.counts.waiting_asking, 1);
    assert_eq!(report.counts.free(), 0);

    // Its computer stopped asking: it keeps its place, but isn't demand.
    world.set_clock(at(20));
    let report = pool.round().await;
    assert_eq!(report.counts.waiting, 1);
    assert_eq!(report.counts.waiting_asking, 0);
}

#[tokio::test]
async fn an_account_that_isnt_an_agent_of_the_team_gets_nothing() {
    let (pool, _, _) = pool();
    pool.import(vec![imported("one.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();

    let stranger = agent_caller("macro|person@example.com");
    let other_team = ComputerCaller {
        agent: user(ADA),
        team: Uuid::parse_str("0193a1b2-0000-7000-8000-0000000000bb").unwrap(),
    };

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
    let (pool, world, _) = pool();
    // Direct, then leased.
    pool.own_network(agent_caller(ADA)).await.unwrap();
    world.set_clock(at(1));
    pool.import(vec![
        imported("one.gate.example", ProxyCountry::US, "pw"),
        imported("two.gate.example", ProxyCountry::US, "pw"),
    ])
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

#[tokio::test]
async fn a_computer_waiting_for_a_quiet_moment_keeps_the_lease_it_was_given() {
    let (pool, world, _) = pool();
    assert!(matches!(
        pool.own_network(agent_caller(ADA)).await.unwrap(),
        AgentBrowserNetwork::Direct { .. }
    ));
    pool.import(vec![imported("one.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();

    // Still direct, busy: it renews with no proxy for 20 minutes.
    world.set_clock(at(20));
    assert_eq!(
        pool.renew(
            agent_caller(ADA),
            RenewLease {
                proxy_id: None,
                generation: None,
                fallback: None,
            }
        )
        .await
        .unwrap()
        .lease,
        LeaseRenewal::Changed
    );

    let renewed_at = world.store.0.lock().unwrap().proxies[0]
        .lease
        .as_ref()
        .map(|(_, renewed)| *renewed);
    assert_eq!(renewed_at, Some(at(20)));
}

#[test]
fn a_provider_list_parses_with_shared_credentials_comments_and_colons_in_passwords() {
    let proxies = parse_proxy_list(
        "# ten static IPs\n\n203.0.113.10:12323:shared:p@ss:word\nGate.Example.COM :12323:shared:p@ss:word\n",
        ProxyCountry::US,
        ProxyScheme::Http,
        None,
    )
    .unwrap();

    assert_eq!(proxies.len(), 2);
    assert_eq!(proxies[0].host.as_str(), "203.0.113.10");
    assert_eq!(proxies[0].port.get(), 12323);
    assert_eq!(proxies[0].credentials.username.expose(), "shared");
    assert_eq!(proxies[0].credentials.password.expose(), "p@ss:word");
    assert_eq!(proxies[1].host.as_str(), "gate.example.com");
}

#[test]
fn a_bad_line_is_named_by_number_never_by_its_text() {
    for list in [
        "203.0.113.10:12323:shared\n",
        "203.0.113.10:0:shared:secret\n",
        "203.0.113.10:not-a-port:shared:secret\n",
        ":12323:shared:secret\n",
    ] {
        let error = parse_proxy_list(list, ProxyCountry::US, ProxyScheme::Http, None).unwrap_err();
        assert_eq!(error, ProxyListError::Malformed { line: 1 });
        assert!(!error.to_string().contains("secret"));
    }
}

#[test]
fn one_endpoint_listed_twice_is_one_proxy_and_with_two_sign_ins_is_refused() {
    let repeated = parse_proxy_list(
        "gate.example:8000:user:secret\nGATE.example:8000:user:secret\n",
        ProxyCountry::US,
        ProxyScheme::Http,
        None,
    )
    .unwrap();
    assert_eq!(repeated.len(), 1);

    let error = parse_proxy_list(
        "gate.example:8000:user:secret\n# rotated\nGate.Example:8000:user:other-secret\n",
        ProxyCountry::US,
        ProxyScheme::Http,
        None,
    )
    .unwrap_err();
    assert_eq!(
        error,
        ProxyListError::Conflicting {
            first: 1,
            second: 3
        }
    );
    assert!(!error.to_string().contains("secret"));
}

#[tokio::test]
async fn a_computer_back_on_residential_is_recorded_and_a_fallback_once_by_its_id() {
    let (pool, world, _) = pool();
    pool.import(vec![
        imported("one.gate.example", ProxyCountry::US, "pw"),
        imported("two.gate.example", ProxyCountry::US, "pw"),
    ])
    .await
    .unwrap();
    let (proxy_id, generation) = lease(&pool.own_network(agent_caller(ADA)).await.unwrap());
    let renew = |fallback| RenewLease {
        proxy_id: Some(proxy_id),
        generation: Some(generation),
        fallback,
    };

    pool.renew(
        agent_caller(ADA),
        renew(fallback(FallbackReason::Unreachable, 1)),
    )
    .await
    .unwrap();
    pool.renew(agent_caller(ADA), renew(None)).await.unwrap();
    pool.renew(agent_caller(ADA), renew(None)).await.unwrap();
    // Back, then a new fallback for the same reason is news.
    pool.renew(
        agent_caller(ADA),
        renew(fallback(FallbackReason::Unreachable, 2)),
    )
    .await
    .unwrap();
    // The same fallback reported again, even naming an older lease, is not.
    pool.renew(
        agent_caller(ADA),
        RenewLease {
            proxy_id: Some(proxy_id),
            generation: Some(generation - 1),
            fallback: fallback(FallbackReason::Unreachable, 2),
        },
    )
    .await
    .unwrap();

    assert_eq!(
        kinds(&world, ADA),
        vec![
            (BrowserNetworkEventKind::Leased, None),
            (
                BrowserNetworkEventKind::Direct,
                Some(BrowserNetworkEventReason::Unreachable)
            ),
            (BrowserNetworkEventKind::Resumed, None),
            (
                BrowserNetworkEventKind::Direct,
                Some(BrowserNetworkEventReason::Unreachable)
            ),
        ]
    );
}

#[tokio::test]
async fn a_fallback_from_a_lease_the_agent_no_longer_holds_writes_nothing() {
    let (pool, world, _) = pool();
    pool.import(vec![imported("one.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();
    let (proxy_id, generation) = lease(&pool.own_network(agent_caller(ADA)).await.unwrap());
    // A rotated sign-in: the lease moves to the next generation.
    pool.import(vec![imported("one.gate.example", ProxyCountry::US, "pw2")])
        .await
        .unwrap();
    let from = |generation: i64, id: u128| {
        Some(FallbackReport {
            reason: FallbackReason::ProbeFailed,
            id: Uuid::from_u128(id),
            proxy_id: Some(proxy_id),
            generation: Some(generation),
        })
    };

    // First seen, but about the generation it no longer holds: nothing.
    pool.renew(
        agent_caller(ADA),
        RenewLease {
            proxy_id: Some(proxy_id),
            generation: Some(generation),
            fallback: from(generation, 7),
        },
    )
    .await
    .unwrap();
    pool.report_failed(
        agent_caller(ADA),
        ProxyFailed {
            proxy_id,
            generation,
            reason: FailureReason::ProbeFailed,
            fallback_id: Uuid::from_u128(8),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        kinds(&world, ADA),
        vec![(BrowserNetworkEventKind::Leased, None)]
    );

    // About the lease it holds: recorded.
    pool.renew(
        agent_caller(ADA),
        RenewLease {
            proxy_id: Some(proxy_id),
            generation: Some(generation + 1),
            fallback: from(generation + 1, 9),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        kinds(&world, ADA),
        vec![
            (BrowserNetworkEventKind::Leased, None),
            (
                BrowserNetworkEventKind::Direct,
                Some(BrowserNetworkEventReason::ProbeFailed)
            ),
        ]
    );
}

#[tokio::test]
async fn a_kept_lease_says_how_long_its_provider_still_serves_it() {
    let (pool, _, _) = pool();
    let mut expiring = imported("one.gate.example", ProxyCountry::US, "pw");
    expiring.expires_at = Some(at(600));
    pool.import(vec![expiring]).await.unwrap();
    let (proxy_id, generation) = lease(&pool.own_network(agent_caller(ADA)).await.unwrap());

    let renewed = pool
        .renew(
            agent_caller(ADA),
            RenewLease {
                proxy_id: Some(proxy_id),
                generation: Some(generation),
                fallback: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(renewed.lease, LeaseRenewal::Kept);
    assert_eq!(renewed.valid_for_seconds, Some(600 * 60));
}

#[tokio::test]
async fn a_renewal_past_the_grace_window_ends_the_lease_and_the_agent_gets_in_line() {
    let (pool, world, _) = pool();
    pool.import(vec![imported("one.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();
    let (proxy_id, generation) = lease(&pool.own_network(agent_caller(ADA)).await.unwrap());

    // Asleep past the grace window, and the sweep hasn't run.
    world.set_clock(at(61));
    let renewed = pool
        .renew(
            agent_caller(ADA),
            RenewLease {
                proxy_id: Some(proxy_id),
                generation: Some(generation),
                fallback: None,
            },
        )
        .await
        .unwrap();
    // The line is served at once: the same proxy, as a new lease.
    assert_eq!(renewed.lease, LeaseRenewal::Changed);
    assert_eq!(
        kinds(&world, ADA),
        vec![
            (BrowserNetworkEventKind::Leased, None),
            (
                BrowserNetworkEventKind::Released,
                Some(BrowserNetworkEventReason::PausedGrace)
            ),
            (BrowserNetworkEventKind::Leased, None),
        ]
    );
}

#[tokio::test]
async fn a_bad_proxy_that_passes_its_check_again_comes_back() {
    let (pool, world, prober) = pool();
    pool.import(vec![imported("one.gate.example", ProxyCountry::US, "pw")])
        .await
        .unwrap();
    prober.0.store(false, Ordering::SeqCst);
    for minutes in [0, 11, 22] {
        world.set_clock(at(minutes));
        pool.round().await;
    }
    assert_eq!(pool.counts().await.unwrap().bad, 1);

    prober.0.store(true, Ordering::SeqCst);
    world.set_clock(at(33));
    let report = pool.round().await;
    assert_eq!(report.revived, 1);
    assert_eq!(pool.counts().await.unwrap().bad, 0);
    assert!(matches!(
        pool.own_network(agent_caller(ADA)).await.unwrap(),
        AgentBrowserNetwork::Residential { .. }
    ));
}

#[test]
fn an_empty_or_exhausted_pool_is_a_state_not_a_failure() {
    let counts = |usable, leased, waiting_asking| PoolCounts {
        usable,
        leased,
        bad: 0,
        lapsed: 0,
        waiting: waiting_asking,
        waiting_asking,
    };
    // No proxies at all: agents browse directly, by design.
    assert_eq!(PoolState::of(counts(0, 0, 0)), PoolState::RunningLow);
    assert_eq!(PoolState::of(counts(0, 0, 2)), PoolState::Exhausted);
    assert_eq!(PoolState::of(counts(10, 10, 1)), PoolState::Exhausted);
    assert_eq!(PoolState::of(counts(10, 8, 0)), PoolState::RunningLow);
    assert_eq!(PoolState::of(counts(10, 2, 0)), PoolState::Healthy);
    // Free proxies and asking waiters after the line was served: a defect.
    assert_eq!(PoolState::of(counts(10, 2, 1)), PoolState::LineNotServed);
}

#[tokio::test]
async fn an_empty_pool_with_an_asking_waiter_is_said_once_not_every_round() {
    let (pool, _, _) = pool();
    // Bob asks for a proxy from an empty pool: direct at once, in line.
    assert_eq!(
        pool.own_network(agent_caller(BOB)).await.unwrap(),
        AgentBrowserNetwork::Direct {
            reason: DirectReason::NoResidentialIp
        }
    );

    let first = pool.round().await;
    assert_eq!(PoolState::of(first.counts), PoolState::Exhausted);
    assert_eq!(
        pool.pool_state_changed(PoolState::of(first.counts)),
        None,
        "the round already noted the change"
    );
    pool.round().await;
    assert_eq!(pool.pool_state_changed(PoolState::Exhausted), None);
    assert_eq!(
        pool.pool_state_changed(PoolState::Healthy),
        Some(PoolState::Healthy)
    );
}
