use std::num::NonZeroU16;

use team_agents::domain::browser_network::{
    ProxyCountry, ProxySecret, ProxyUpstream as PoolUpstream,
};
use teammate_guest_protocol::command::GuestOutcome;

use super::*;
use crate::computers::screen::fake_guest::FakeGuestCommands;

const COMPUTER: ComputerId =
    ComputerId::new_from_uuid(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0c01));
pub(in crate::computers::guest) const PROXY: Uuid =
    Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_000a);

pub(in crate::computers::guest) fn residential(
    valid_for_seconds: Option<u32>,
) -> AgentBrowserNetwork {
    AgentBrowserNetwork::Residential {
        proxy_id: PROXY,
        generation: 3,
        country: ProxyCountry::DE,
        time_zone: ProxyCountry::DE.time_zone(),
        locale: ProxyCountry::DE.locale(),
        upstream: PoolUpstream {
            scheme: PoolScheme::Socks5,
            host: "pool.example".parse().unwrap(),
            port: NonZeroU16::new(1080).unwrap(),
            username: ProxySecret::new("pool-user".to_owned()),
            password: ProxySecret::new("pool-pass".to_owned()),
        },
        bypass: vec!["macro.test".to_owned()],
        gateway: "https://gateway.example".to_owned(),
        valid_for_seconds,
    }
}

#[test]
fn a_lease_is_pushed_with_its_sign_in_and_at_most_ten_minutes_to_run() {
    let setting = setting(residential(None)).expect("residential");
    assert_eq!(
        setting,
        BrowserSetting {
            proxy_id: PROXY,
            generation: 3,
            country: "DE".to_owned(),
            time_zone: "Europe/Berlin".to_owned(),
            locale: "de-DE".to_owned(),
            bypass: vec!["macro.test".to_owned()],
            upstream: ProxyUpstream {
                scheme: ProxyScheme::Socks5,
                host: "pool.example".to_owned(),
                port: 1080,
                username: "pool-user".to_owned(),
                password: "pool-pass".to_owned(),
            },
            probe: "https://gateway.example".to_owned(),
            valid_for_ms: 600_000,
        }
    );
    assert!(setting.well_formed());
    // Never past its provider's expiry; none once that is over.
    assert_eq!(
        super::setting(residential(Some(90))).map(|setting| setting.valid_for_ms),
        Some(90_000)
    );
    assert_eq!(
        super::setting(residential(Some(86_400))).map(|setting| setting.valid_for_ms),
        Some(600_000)
    );
    assert_eq!(super::setting(residential(Some(0))), None);
    assert_eq!(
        super::setting(AgentBrowserNetwork::Direct {
            reason: team_agents::domain::browser_network::DirectReason::NoResidentialIp,
        }),
        None
    );
}

#[test]
fn a_runs_usage_counts_each_byte_once() {
    let usage = Usage::new();
    let run = Uuid::from_u128(1);
    let now = Instant::now();
    assert_eq!(usage.advance(COMPUTER, run, 100, now), 100);
    assert_eq!(usage.advance(COMPUTER, run, 100, now), 0);
    assert_eq!(usage.advance(COMPUTER, run, 250, now), 150);
    // An older total, reordered, adds nothing.
    assert_eq!(usage.advance(COMPUTER, run, 200, now), 0);
    // Another run starts from zero.
    assert_eq!(usage.advance(COMPUTER, Uuid::from_u128(2), 40, now), 40);
}

/// The pool as the loop sees it: a scripted lease, and every call
/// recorded. `rounds` is woken as each round asks, `heard` as a fallback
/// is reported.
#[derive(Default)]
pub(in crate::computers::guest) struct FakeNetwork {
    pub lease: Mutex<Option<BrowserSetting>>,
    pub asked: Mutex<u32>,
    pub rounds: tokio::sync::Notify,
    pub answered: Mutex<Vec<((Uuid, i64), BrowserOutcome)>>,
    pub fell_back: Mutex<Vec<BrowserFallback>>,
    pub heard: tokio::sync::Notify,
    pub used: Mutex<Vec<(Uuid, u64)>>,
}

impl GuestBrowserNetwork for FakeNetwork {
    fn lease(
        &self,
        _computer_id: ComputerId,
    ) -> BoxFuture<'_, Result<Option<BrowserSetting>, rootcause::Report>> {
        *self.asked.lock().unwrap() += 1;
        let lease = self.lease.lock().unwrap().clone();
        self.rounds.notify_one();
        Box::pin(async move { Ok(lease) })
    }

    fn answered(
        &self,
        _computer_id: ComputerId,
        on: (Uuid, i64),
        outcome: BrowserOutcome,
    ) -> BoxFuture<'_, ()> {
        self.answered.lock().unwrap().push((on, outcome));
        Box::pin(async {})
    }

    fn fell_back(&self, _computer_id: ComputerId, fallback: BrowserFallback) -> BoxFuture<'_, ()> {
        self.fell_back.lock().unwrap().push(fallback);
        self.heard.notify_one();
        Box::pin(async {})
    }

    fn used(&self, _computer_id: ComputerId, run_id: Uuid, total_bytes: u64) {
        self.used.lock().unwrap().push((run_id, total_bytes));
    }
}

const RHYTHM: BrowserRhythm = BrowserRhythm {
    residential: Duration::from_secs(300),
    direct: Duration::from_secs(60),
    jitter: 0.0,
};

/// The loop over `network`, against a guest that answers leases
/// residential and `none` direct.
fn kept(
    network: &Arc<FakeNetwork>,
) -> (
    Arc<FakeGuestCommands>,
    mpsc::UnboundedSender<GuestEvent>,
    CancellationToken,
    tokio::task::JoinHandle<()>,
) {
    let commands = FakeGuestCommands::answering(|command| {
        Ok(GuestOutcome::Browser(match command {
            GuestCommand::Browser(BrowserCommand::Lease { .. }) => BrowserOutcome::Residential {},
            GuestCommand::Browser(BrowserCommand::None {}) => BrowserOutcome::Direct {},
            other => panic!("not a browser command: {other:?}"),
        }))
    });
    let (events, received) = mpsc::unbounded_channel();
    let cancel = CancellationToken::new();
    let running = tokio::spawn(keep_browser_network(
        commands.shared(),
        Arc::clone(network) as Arc<dyn GuestBrowserNetwork>,
        COMPUTER,
        received,
        RHYTHM,
        cancel.clone(),
    ));
    (commands, events, cancel, running)
}

fn leases(commands: &FakeGuestCommands) -> Vec<&'static str> {
    commands
        .sent()
        .iter()
        .map(|command| match command {
            GuestCommand::Browser(BrowserCommand::Lease { .. }) => "lease",
            GuestCommand::Browser(BrowserCommand::None {}) => "none",
            _ => "other",
        })
        .collect()
}

/// Each round asks the pool once and runs to its end before the loop
/// waits again (the fakes answer at once); the paused clock moves to the
/// next round when nothing else can run.
#[tokio::test(start_paused = true)]
async fn a_lease_is_pushed_at_once_then_renewed_and_its_answer_recorded() {
    let network = Arc::new(FakeNetwork::default());
    *network.lease.lock().unwrap() = super::setting(residential(None));
    let started = Instant::now();
    let (commands, _events, cancel, running) = kept(&network);

    network.rounds.notified().await;
    assert_eq!(leases(&commands), ["lease"]);
    assert_eq!(commands.deadlines(), [90_000]);
    network.rounds.notified().await;
    assert_eq!(started.elapsed(), RHYTHM.residential);
    assert_eq!(leases(&commands), ["lease", "lease"]);
    assert_eq!(
        *network.answered.lock().unwrap(),
        [
            ((PROXY, 3), BrowserOutcome::Residential {}),
            ((PROXY, 3), BrowserOutcome::Residential {}),
        ]
    );

    // The socket closes: the loop ends.
    cancel.cancel();
    running.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn an_agent_browsing_directly_is_asked_for_every_minute_and_told_once() {
    let network = Arc::new(FakeNetwork::default());
    let started = Instant::now();
    let (commands, _events, _cancel, _running) = kept(&network);

    for _ in 0..4 {
        network.rounds.notified().await;
    }
    assert_eq!(started.elapsed(), RHYTHM.direct * 3);
    assert_eq!(leases(&commands), ["none"]);
    assert!(network.answered.lock().unwrap().is_empty());

    // A proxy frees up: pushed on the next ask.
    *network.lease.lock().unwrap() = super::setting(residential(None));
    network.rounds.notified().await;
    assert_eq!(leases(&commands), ["none", "lease"]);
    // And when it goes again, `none` once more.
    *network.lease.lock().unwrap() = None;
    network.rounds.notified().await;
    assert_eq!(leases(&commands), ["none", "lease", "none"]);
}

#[tokio::test(start_paused = true)]
async fn a_fallback_is_reported_and_the_pool_asked_again_at_once() {
    let network = Arc::new(FakeNetwork::default());
    *network.lease.lock().unwrap() = super::setting(residential(None));
    let (commands, events, _cancel, _running) = kept(&network);
    network.rounds.notified().await;
    let pushed = Instant::now();

    events
        .send(GuestEvent::BrowserUsage {
            run_id: Uuid::from_u128(5),
            total_bytes: 4096,
        })
        .unwrap();
    let fallback = BrowserFallback {
        reason: FallbackReason::ProbeFailed,
        id: Uuid::from_u128(9),
        proxy_id: PROXY,
        generation: 3,
    };
    events
        .send(GuestEvent::BrowserFallback { fallback })
        .unwrap();
    network.rounds.notified().await;

    assert_eq!(*network.fell_back.lock().unwrap(), [fallback]);
    assert_eq!(*network.used.lock().unwrap(), [(Uuid::from_u128(5), 4096)]);
    // Macro may have moved the agent: asked and pushed again, unwaited.
    assert_eq!(pushed.elapsed(), Duration::ZERO);
    assert_eq!(commands.sent().len(), 2);
}
