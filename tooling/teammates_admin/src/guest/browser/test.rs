use std::io::{Read as _, Write as _};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use teammate_guest_protocol::browser::{
    BrowserCommand, BrowserFallback, BrowserOutcome, BrowserSetting, FallbackReason, ProxyScheme,
    ProxyUpstream,
};
use teammate_guest_protocol::frame::{GuestEvent, GuestFrame};
use tokio::sync::mpsc;
use uuid::Uuid;

use super::{BrowserConfig, BrowserNetwork, BrowserTiming, Clock, Events, Forwarder, transferred};

/// How the fake gost answers a `CONNECT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::guest) enum Answer {
    /// `200 Connection established`.
    Tunnel,
    /// `503`: the pool is down.
    PoolDown,
    /// `407`: the pool refused the sign-in.
    SignInRefused,
    /// It never listens.
    Never,
}

/// gost as its unit runs it: a listener on the staging socket answering as
/// `answer` says, until stopped (or killed behind the daemon's back).
#[derive(Clone)]
pub(in crate::guest) struct FakeForwarder {
    staging: PathBuf,
    pub answer: Arc<Mutex<Answer>>,
    pub starts: Arc<AtomicU32>,
    pub stops: Arc<AtomicU32>,
    running: Arc<Mutex<Option<Arc<AtomicBool>>>>,
}

impl FakeForwarder {
    fn new(staging: PathBuf) -> Self {
        Self {
            staging,
            answer: Arc::new(Mutex::new(Answer::Tunnel)),
            starts: Arc::default(),
            stops: Arc::default(),
            running: Arc::default(),
        }
    }

    /// gost exits on its own.
    pub fn kill(&self) {
        if let Some(stop) = self.running.lock().unwrap().take() {
            stop.store(true, Ordering::SeqCst);
        }
    }

    fn answers(&self, answer: Answer) {
        *self.answer.lock().unwrap() = answer;
    }
}

impl Forwarder for FakeForwarder {
    fn start(&self) -> bool {
        self.kill();
        self.starts.fetch_add(1, Ordering::SeqCst);
        if *self.answer.lock().unwrap() == Answer::Never {
            return true;
        }
        let listener = std::os::unix::net::UnixListener::bind(&self.staging).unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        *self.running.lock().unwrap() = Some(Arc::clone(&stop));
        let answer = Arc::clone(&self.answer);
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream.set_nonblocking(false).unwrap();
                        stream
                            .set_read_timeout(Some(Duration::from_secs(2)))
                            .unwrap();
                        let mut request = Vec::new();
                        let mut buffer = [0u8; 256];
                        while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                            match stream.read(&mut buffer) {
                                Ok(0) | Err(_) => break,
                                Ok(read) => request.extend_from_slice(&buffer[..read]),
                            }
                        }
                        // A liveness check connects and says nothing.
                        if request.is_empty() {
                            continue;
                        }
                        let status = match *answer.lock().unwrap() {
                            Answer::Tunnel => "200 Connection established",
                            Answer::PoolDown => "503 Service Unavailable",
                            Answer::SignInRefused => "407 Proxy Authentication Required",
                            Answer::Never => unreachable!("never listens"),
                        };
                        let _ = stream.write_all(format!("HTTP/1.1 {status}\r\n\r\n").as_bytes());
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        true
    }

    fn stop(&self) -> bool {
        self.stops.fetch_add(1, Ordering::SeqCst);
        self.kill();
        true
    }
}

/// Boot time the test moves.
#[derive(Clone, Default)]
pub(in crate::guest) struct FakeClock(Arc<Mutex<Duration>>);

impl FakeClock {
    pub fn advance(&self, by: Duration) {
        *self.0.lock().unwrap() += by;
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Duration {
        *self.0.lock().unwrap()
    }
}

/// A browser network over files in `directory`, a fake gost and clock, and
/// metrics on `metrics_port` (closed by default).
pub(in crate::guest) struct Browser {
    pub network: BrowserNetwork,
    pub events: Arc<Events>,
    pub forwarder: FakeForwarder,
    pub clock: FakeClock,
    pub config: BrowserConfig,
}

pub(in crate::guest) fn browser_config(directory: &Path, metrics_port: u16) -> BrowserConfig {
    let run = directory.join("browser");
    for name in ["private", "config", "public"] {
        std::fs::create_dir_all(run.join(name)).unwrap();
    }
    BrowserConfig {
        unit: "macro-browser-net.service".to_owned(),
        configuration: run.join("config/forwarder.json"),
        staging: run.join("private/candidate.sock"),
        socket: run.join("private/forwarder.sock"),
        published: run.join("public/browser.json"),
        applied: run.join("applied.json"),
        metrics_port,
    }
}

pub(in crate::guest) fn timing() -> BrowserTiming {
    BrowserTiming {
        tick: Duration::from_millis(20),
        retry_after: Duration::from_secs(600),
        usage_every: Duration::from_secs(60),
        start_wait: Duration::from_millis(500),
        probe_timeout: Duration::from_millis(500),
        probe_attempts: 2,
        probe_retry: Duration::from_millis(10),
    }
}

/// A port nothing listens on.
fn closed_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

pub(in crate::guest) fn browser(directory: &Path) -> Browser {
    browser_with(browser_config(directory, closed_port()))
}

fn browser_with(config: BrowserConfig) -> Browser {
    let events = Arc::new(Events::default());
    let forwarder = FakeForwarder::new(config.staging.clone());
    let clock = FakeClock::default();
    let network = BrowserNetwork::spawn(
        config.clone(),
        Arc::new(forwarder.clone()),
        Box::new(clock.clone()),
        Arc::clone(&events),
        timing(),
    )
    .unwrap();
    Browser {
        network,
        events,
        forwarder,
        clock,
        config,
    }
}

impl Browser {
    async fn lease(&self, setting: BrowserSetting) -> BrowserOutcome {
        self.network
            .run(BrowserCommand::Lease {
                setting: Box::new(setting),
            })
            .await
    }

    fn published(&self) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(&self.config.published).unwrap()).unwrap()
    }

    /// The events reported so far, through a connection attached now.
    fn reported(&self) -> Vec<GuestEvent> {
        let (sender, mut frames) = mpsc::unbounded_channel();
        self.events.attach(1, sender);
        self.events.detach(1);
        let mut events = Vec::new();
        while let Ok(frame) = frames.try_recv() {
            let GuestFrame::Event { event } = frame else {
                panic!("not an event: {frame:?}");
            };
            events.push(event);
        }
        events
    }

    /// Until the network publishes `mode`.
    async fn wait_for_mode(&self, mode: &str) -> serde_json::Value {
        for _ in 0..200 {
            if let Ok(text) = std::fs::read_to_string(&self.config.published) {
                let published: serde_json::Value = serde_json::from_str(&text).unwrap();
                if published["mode"] == mode {
                    return published;
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("never published {mode}");
    }
}

pub(in crate::guest) const PROXY: Uuid = Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_000a);

pub(in crate::guest) fn setting(generation: i64) -> BrowserSetting {
    BrowserSetting {
        proxy_id: PROXY,
        generation,
        country: "DE".to_owned(),
        time_zone: "Europe/Berlin".to_owned(),
        locale: "de-DE".to_owned(),
        bypass: vec!["macro.test".to_owned()],
        upstream: ProxyUpstream {
            scheme: ProxyScheme::Http,
            host: "pool.example".to_owned(),
            port: 3128,
            username: "pool-user".to_owned(),
            password: "pool-pass".to_owned(),
        },
        probe: "https://gateway.example".to_owned(),
        valid_for_ms: 600_000,
    }
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

fn fallback_of(outcome: &BrowserOutcome) -> BrowserFallback {
    match outcome {
        BrowserOutcome::Fallback { fallback } => *fallback,
        other => panic!("not a fallback: {other:?}"),
    }
}

#[tokio::test]
async fn a_lease_is_probed_on_the_staging_socket_then_published_residential() {
    let directory = tempfile::tempdir().unwrap();
    let browser = browser(directory.path());

    assert_eq!(
        browser.lease(setting(3)).await,
        BrowserOutcome::Residential {}
    );

    assert_eq!(browser.forwarder.starts.load(Ordering::SeqCst), 1);
    // Live where Chromium's relay connects; nothing left on staging.
    assert!(browser.config.socket.exists());
    assert!(!browser.config.staging.exists());
    // gost's configuration is root-only and has the sign-in; nothing the
    // browser reads does.
    let configuration = std::fs::read_to_string(&browser.config.configuration).unwrap();
    assert_eq!(mode(&browser.config.configuration), 0o600);
    let configuration: serde_json::Value = serde_json::from_str(&configuration).unwrap();
    let node = &configuration["chains"][0]["hops"][0]["nodes"][0];
    assert_eq!(node["addr"], "pool.example:3128");
    assert_eq!(node["connector"]["type"], "http");
    assert_eq!(node["connector"]["auth"]["password"], "pool-pass");
    assert_eq!(node["dialer"]["type"], "tcp");
    assert_eq!(
        configuration["services"][0]["addr"],
        browser.config.staging.to_str().unwrap()
    );
    assert_eq!(configuration["log"]["level"], "fatal");
    assert_eq!(mode(&browser.config.published), 0o644);
    assert_eq!(
        browser.published(),
        serde_json::json!({
            "mode": "residential",
            "country": "DE",
            "timeZone": "Europe/Berlin",
            "locale": "de-DE",
            "bypass": ["macro.test"],
        })
    );
    assert!(browser.reported().is_empty());
}

#[tokio::test]
async fn a_renewal_moves_the_deadline_and_checks_the_live_route_without_a_restart() {
    let directory = tempfile::tempdir().unwrap();
    let browser = browser(directory.path());
    browser.lease(setting(3)).await;

    for _ in 0..3 {
        browser.clock.advance(Duration::from_secs(300));
        let renewed = BrowserSetting {
            valid_for_ms: 600_000,
            ..setting(3)
        };
        assert_eq!(browser.lease(renewed).await, BrowserOutcome::Residential {});
    }
    // 15 minutes on a 10-minute lease, renewed every 5: never expired.
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(browser.published()["mode"], "residential");
    assert_eq!(browser.forwarder.starts.load(Ordering::SeqCst), 1);

    // The route failing on a renewal falls back.
    browser.forwarder.answers(Answer::PoolDown);
    let fallback = fallback_of(&browser.lease(setting(3)).await);
    assert_eq!(fallback.reason, FallbackReason::ProbeFailed);
    assert_eq!(browser.published()["failure"], "tunnel_refused");
}

#[tokio::test]
async fn a_failing_proxy_falls_back_once_by_id_and_is_tried_again_after_a_while() {
    let directory = tempfile::tempdir().unwrap();
    let browser = browser(directory.path());
    browser.forwarder.answers(Answer::PoolDown);

    let outcome = browser.lease(setting(3)).await;

    let fallback = fallback_of(&outcome);
    assert_eq!(
        (fallback.reason, fallback.proxy_id, fallback.generation),
        (FallbackReason::ProbeFailed, PROXY, 3)
    );
    // gost is stopped at once and its sign-in gone from the disk.
    assert!(!browser.config.configuration.exists());
    assert!(!browser.config.socket.exists());
    assert_eq!(
        browser.published(),
        serde_json::json!({
            "mode": "direct",
            "reason": "probeFailed",
            "failure": "tunnel_refused",
            "fallback": {"id": fallback.id, "proxyId": PROXY, "generation": 3},
        })
    );
    assert_eq!(
        browser.reported(),
        [GuestEvent::BrowserFallback { fallback }]
    );

    // A renewal before the retry is due answers the same fallback, untried.
    browser.forwarder.answers(Answer::Tunnel);
    browser.clock.advance(Duration::from_secs(300));
    assert_eq!(browser.lease(setting(3)).await, outcome);
    assert_eq!(browser.forwarder.starts.load(Ordering::SeqCst), 1);
    assert!(browser.reported().is_empty());

    // Past it, the proxy is tried again, and works.
    browser.clock.advance(Duration::from_secs(300));
    assert_eq!(
        browser.lease(setting(3)).await,
        BrowserOutcome::Residential {}
    );
    assert_eq!(browser.forwarder.starts.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn the_same_fallback_again_keeps_its_id_and_a_new_lease_is_tried_at_once() {
    let directory = tempfile::tempdir().unwrap();
    let browser = browser(directory.path());
    browser.forwarder.answers(Answer::SignInRefused);

    let first = fallback_of(&browser.lease(setting(3)).await);
    assert_eq!(browser.published()["failure"], "auth");
    browser.clock.advance(Duration::from_secs(600));
    let again = fallback_of(&browser.lease(setting(3)).await);
    assert_eq!(again.id, first.id);
    // Each attempt that fails is reported, so the harness checks the proxy.
    assert_eq!(browser.reported().len(), 2);

    // Macro moves the lease (a new generation): tried at once.
    browser.forwarder.answers(Answer::Tunnel);
    assert_eq!(
        browser.lease(setting(4)).await,
        BrowserOutcome::Residential {}
    );
}

#[tokio::test]
async fn a_lease_the_harness_stops_renewing_falls_back_on_time_and_its_next_lease_brings_it_back() {
    let directory = tempfile::tempdir().unwrap();
    let browser = browser(directory.path());
    browser.lease(setting(3)).await;

    browser.clock.advance(Duration::from_secs(601));
    let published = browser.wait_for_mode("direct").await;

    assert_eq!(published["reason"], "unreachable");
    assert_eq!(published["failure"], "expired");
    assert!(!browser.config.socket.exists());
    assert!(!browser.config.configuration.exists());
    let reported = browser.reported();
    assert!(
        matches!(reported.as_slice(), [GuestEvent::BrowserFallback { fallback }] if fallback.reason == FallbackReason::Unreachable),
        "{reported:?}"
    );
    // The harness is back: the renewal is tried at once.
    assert_eq!(
        browser.lease(setting(3)).await,
        BrowserOutcome::Residential {}
    );
}

#[tokio::test]
async fn a_forwarder_that_exits_falls_back_and_one_that_never_listens_too() {
    let directory = tempfile::tempdir().unwrap();
    let browser = browser(directory.path());
    browser.lease(setting(3)).await;

    browser.forwarder.kill();
    let published = browser.wait_for_mode("direct").await;
    assert_eq!(published["reason"], "forwarderExited");
    assert_eq!(published["failure"], "exited");

    browser.forwarder.answers(Answer::Never);
    let fallback = fallback_of(&browser.lease(setting(4)).await);
    assert_eq!(fallback.reason, FallbackReason::ForwarderExited);
    assert_eq!(browser.published()["failure"], "forwarder");
}

#[tokio::test]
async fn none_stops_the_forwarder_and_publishes_direct() {
    let directory = tempfile::tempdir().unwrap();
    let browser = browser(directory.path());
    browser.lease(setting(3)).await;

    assert_eq!(
        browser.network.run(BrowserCommand::None {}).await,
        BrowserOutcome::Direct {}
    );

    assert!(browser.forwarder.stops.load(Ordering::SeqCst) >= 1);
    assert!(!browser.config.socket.exists());
    assert!(!browser.config.configuration.exists());
    assert_eq!(
        browser.published(),
        serde_json::json!({
            "mode": "direct",
            "reason": "noResidentialIp",
            "failure": null,
            "fallback": null,
        })
    );
    // A lease after it is a new one.
    assert_eq!(
        browser.lease(setting(3)).await,
        BrowserOutcome::Residential {}
    );
    assert_eq!(browser.forwarder.starts.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_malformed_lease_changes_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let browser = browser(directory.path());
    browser.lease(setting(3)).await;
    let mut malformed = setting(4);
    malformed.bypass = vec!["macro.test;rm -rf".to_owned()];

    assert_eq!(browser.lease(malformed).await, BrowserOutcome::Malformed {});

    assert_eq!(browser.forwarder.starts.load(Ordering::SeqCst), 1);
    assert_eq!(browser.published()["mode"], "residential");
}

#[tokio::test]
async fn removing_the_agent_unpublishes_the_network() {
    let directory = tempfile::tempdir().unwrap();
    let browser = browser(directory.path());
    browser.lease(setting(3)).await;

    browser.network.drop_lease().await;

    assert!(!browser.config.published.exists());
    assert!(!browser.config.socket.exists());
    assert!(!browser.config.configuration.exists());
}

#[tokio::test]
async fn a_restarted_daemon_keeps_the_fallback_the_browser_started_on() {
    let directory = tempfile::tempdir().unwrap();
    let config = browser_config(directory.path(), closed_port());
    let id = Uuid::from_u128(77);
    std::fs::write(
        &config.applied,
        serde_json::json!({
            "mode": "direct",
            "reason": "probeFailed",
            "failure": "connect",
            "fallback": {"id": id, "proxyId": PROXY, "generation": 3},
            "agent": true,
        })
        .to_string(),
    )
    .unwrap();
    // What an earlier daemon left is gone at start.
    std::fs::write(&config.published, "{}").unwrap();
    std::fs::write(&config.configuration, "{}").unwrap();
    let browser = browser_with(config);
    assert!(!browser.config.published.exists());
    assert!(!browser.config.configuration.exists());

    browser.forwarder.answers(Answer::PoolDown);
    assert_eq!(fallback_of(&browser.lease(setting(3)).await).id, id);
    // Another lease's fallback is a new one.
    assert_ne!(fallback_of(&browser.lease(setting(4)).await).id, id);
}

#[tokio::test]
async fn events_wait_for_a_socket() {
    let events = Events::default();
    let fallback = BrowserFallback {
        reason: FallbackReason::Unreachable,
        id: Uuid::from_u128(1),
        proxy_id: PROXY,
        generation: 3,
    };
    events.push(GuestEvent::BrowserFallback { fallback });
    let (sender, mut frames) = mpsc::unbounded_channel();
    events.attach(1, sender.clone());
    assert_eq!(
        frames.try_recv().unwrap(),
        GuestFrame::Event {
            event: GuestEvent::BrowserFallback { fallback }
        }
    );
    events.push(GuestEvent::BrowserUsage {
        run_id: Uuid::from_u128(2),
        total_bytes: 10,
    });
    assert!(frames.try_recv().is_ok());
    // Detaching another attachment changes nothing.
    events.detach(0);
    events.push(GuestEvent::BrowserUsage {
        run_id: Uuid::from_u128(2),
        total_bytes: 20,
    });
    assert!(frames.try_recv().is_ok());
}

#[test]
fn usage_sums_both_directions_over_every_service() {
    let metrics = "# HELP gost_service_transfer_input_bytes_total x\n\
        gost_service_transfer_input_bytes_total{host=\"h\",service=\"browser\"} 1200\n\
        gost_service_transfer_output_bytes_total{host=\"h\",service=\"browser\"} 3.4e+03\n\
        gost_service_transfer_input_bytes_totally_else 99\n\
        gost_service_requests_total{service=\"browser\"} 7\n";
    assert_eq!(transferred(metrics), Some(4600));
    assert_eq!(transferred("gost_service_requests_total 7\n"), None);
}

#[tokio::test]
async fn the_forwarders_bytes_are_reported_as_it_stops() {
    let directory = tempfile::tempdir().unwrap();
    let metrics = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = metrics.local_addr().unwrap().port();
    tokio::spawn(async move {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        loop {
            let (mut stream, _) = metrics.accept().await.unwrap();
            let mut buffer = [0u8; 1024];
            let _ = stream.read(&mut buffer).await;
            let body = "gost_service_transfer_input_bytes_total{service=\"browser\"} 5000\n";
            let _ = stream
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await;
        }
    });
    let browser = browser_with(browser_config(directory.path(), port));
    browser.lease(setting(3)).await;

    browser.network.run(BrowserCommand::None {}).await;

    let reported = browser.reported();
    assert!(
        matches!(
            reported.as_slice(),
            [GuestEvent::BrowserUsage {
                total_bytes: 5000,
                ..
            }]
        ),
        "{reported:?}"
    );
}

#[test]
#[cfg(target_os = "linux")]
fn a_lease_works_where_the_unit_refuses_openat2_and_other_socket_families() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().to_owned();
    std::thread::spawn(move || {
        crate::guest::agent_home::test::refuse_openat2_on_this_thread();
        refuse_other_socket_families_on_this_thread();
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let browser = browser(&path);
                assert_eq!(
                    browser.lease(setting(3)).await,
                    BrowserOutcome::Residential {}
                );
                browser.forwarder.answers(Answer::PoolDown);
                assert!(matches!(
                    browser.lease(setting(4)).await,
                    BrowserOutcome::Fallback { .. }
                ));
                assert_eq!(
                    browser.network.run(BrowserCommand::None {}).await,
                    BrowserOutcome::Direct {}
                );
                browser.network.drop_lease().await;
            });
    })
    .join()
    .unwrap();
}

/// Refuse `socket` for any family but `AF_UNIX`, `AF_INET` and `AF_INET6`
/// on this thread, as the unit's `RestrictAddressFamilies` does.
#[cfg(target_os = "linux")]
fn refuse_other_socket_families_on_this_thread() {
    const SOCKET: u32 = libc::SYS_socket as u32;
    let allowed = [libc::AF_UNIX, libc::AF_INET, libc::AF_INET6].map(|family| family as u32);
    let statement = |code: u32, jt: u8, jf: u8, k: u32| libc::sock_filter {
        code: code as u16,
        jt,
        jf,
        k,
    };
    let filter = [
        statement(libc::BPF_LD | libc::BPF_W | libc::BPF_ABS, 0, 0, 0),
        statement(libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K, 0, 5, SOCKET),
        // The first argument, the family (its low word).
        statement(libc::BPF_LD | libc::BPF_W | libc::BPF_ABS, 0, 0, 16),
        statement(
            libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K,
            3,
            0,
            allowed[0],
        ),
        statement(
            libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K,
            2,
            0,
            allowed[1],
        ),
        statement(
            libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K,
            1,
            0,
            allowed[2],
        ),
        statement(
            libc::BPF_RET | libc::BPF_K,
            0,
            0,
            libc::SECCOMP_RET_ERRNO | libc::EAFNOSUPPORT as u32,
        ),
        statement(libc::BPF_RET | libc::BPF_K, 0, 0, libc::SECCOMP_RET_ALLOW),
    ];
    let program = libc::sock_fprog {
        len: filter.len() as u16,
        filter: filter.as_ptr().cast_mut(),
    };
    // SAFETY: plain prctl calls; the filter outlives the call, which copies it.
    unsafe {
        assert_eq!(libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0), 0);
        assert_eq!(
            libc::prctl(
                libc::PR_SET_SECCOMP,
                libc::SECCOMP_MODE_FILTER,
                &program as *const libc::sock_fprog
            ),
            0
        );
    }
}
