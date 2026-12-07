//! `browser.lease` and `browser.none`: the agent's browser network, from the
//! lease the harness pushes. The daemon runs the forwarder (gost) through
//! the image's `macro-browser-net.service`, which runs it as its own user
//! with no capabilities and is bound to the daemon's unit, so it never
//! outlives the daemon that watches its deadline. The daemon:
//!
//! - writes gost's configuration (with the proxy's sign-in) root-only, for
//!   the unit's `LoadCredential`, and starts the unit;
//! - probes the candidate on a staging socket the browser can't reach (an
//!   HTTP `CONNECT` through it to Macro's gateway), and only then moves it
//!   to the socket Chromium's relay connects to;
//! - publishes what the browser starts with (`browser.json`, root's and
//!   world-readable, never a credential), which the image's switcher and
//!   `agent-browser-check` read as they read the old script's;
//! - falls back to direct, stopping gost at once, when the lease runs out
//!   unrenewed (`unreachable`), the route fails a probe (`probeFailed`) or
//!   gost exits (`forwarderExited`), and says so in a
//!   `GuestEvent::BrowserFallback` and in every outcome while it lasts. A
//!   probe or forwarder failure is tried again on a renewal at least
//!   [`BrowserTiming::retry_after`] later; an expiry on the next renewal.
//! - reports gost's byte counters as `GuestEvent::BrowserUsage` every
//!   [`BrowserTiming::usage_every`] while it runs, and as it stops.
//!
//! Deadlines are boot time, which counts a suspend and never steps back.
//! Failures are journaled as fixed categories, never gost's words or a
//! host.

#[cfg(test)]
pub(super) mod test;

use std::collections::VecDeque;
use std::io::Write as _;
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;
use teammate_guest_protocol::browser::{
    BrowserCommand, BrowserFallback, BrowserOutcome, BrowserSetting, FallbackReason, ProxyScheme,
};
use teammate_guest_protocol::frame::{GuestEvent, GuestFrame};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;
use zeroize::Zeroizing;

/// The most events kept while no socket is up; the oldest go first.
const MAX_PENDING_EVENTS: usize = 32;
/// The most a forwarder's `CONNECT` answer is read for its status line.
const MAX_ANSWER_BYTES: usize = 4096;
/// The most gost's metrics page is read.
const MAX_METRICS_BYTES: usize = 1024 * 1024;

/// What `_agent.nix` gives the daemon (`--browser-network`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct BrowserConfig {
    /// The forwarder's unit, `macro-browser-net.service`.
    pub unit: String,
    /// gost's configuration, root's and 0600 in a root-only directory; the
    /// unit loads it as a credential.
    pub configuration: PathBuf,
    /// Where a candidate's gost listens until it passes its probe.
    pub staging: PathBuf,
    /// Where Chromium's relay connects (`systemd-socket-proxyd`).
    pub socket: PathBuf,
    /// What the browser should run on (`browser.json`).
    pub published: PathBuf,
    /// Root's snapshot of what the browser started with
    /// (`agent-browser-check`), which keeps a fallback's id across a
    /// restart of the daemon.
    pub applied: PathBuf,
    /// gost's metrics on loopback, for the usage reports.
    pub metrics_port: u16,
}

impl BrowserConfig {
    pub fn load(path: &Path) -> Result<Self, rootcause::Report> {
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }
}

/// The browser network's clocks.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BrowserTiming {
    /// How often the running forwarder and the lease's deadline are looked at.
    pub tick: Duration,
    /// How long a proxy that failed stays unused before a renewal tries it again.
    pub retry_after: Duration,
    /// How often gost's byte counters are reported while it runs.
    pub usage_every: Duration,
    /// How long gost may take to listen.
    pub start_wait: Duration,
    /// How long one probe may take.
    pub probe_timeout: Duration,
    /// Probes of a candidate before it counts as failed, and the wait
    /// between them.
    pub probe_attempts: u32,
    pub probe_retry: Duration,
}

impl Default for BrowserTiming {
    fn default() -> Self {
        Self {
            tick: Duration::from_secs(1),
            retry_after: Duration::from_secs(600),
            usage_every: Duration::from_secs(60),
            start_wait: Duration::from_secs(10),
            probe_timeout: Duration::from_secs(10),
            probe_attempts: 4,
            probe_retry: Duration::from_secs(1),
        }
    }
}

/// The forwarder's unit.
pub(crate) trait Forwarder: Send + Sync + 'static {
    /// Start it, or start it again, on the configuration just written;
    /// whether systemd did.
    fn start(&self) -> bool;
    /// Stop it; whether systemd did.
    fn stop(&self) -> bool;
}

/// The forwarder's unit through `systemctl`.
pub(crate) struct SystemctlForwarder(pub String);

impl Forwarder for SystemctlForwarder {
    fn start(&self) -> bool {
        systemctl(&["restart", &self.0])
    }

    fn stop(&self) -> bool {
        systemctl(&["stop", &self.0])
    }
}

fn systemctl(args: &[&str]) -> bool {
    std::process::Command::new("systemctl")
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Seconds since boot, as a [`Duration`].
pub(crate) trait Clock: Send + Sync + 'static {
    fn now(&self) -> Duration;
}

/// `CLOCK_BOOTTIME`: counts a suspend, never steps back.
pub(crate) struct Boottime;

impl Clock for Boottime {
    fn now(&self) -> Duration {
        let time = rustix::time::clock_gettime(rustix::time::ClockId::Boottime);
        Duration::new(
            u64::try_from(time.tv_sec).unwrap_or(0),
            u32::try_from(time.tv_nsec).unwrap_or(0),
        )
    }
}

/// Events for the harness: sent on the socket that is up, else kept for the
/// next (at most [`MAX_PENDING_EVENTS`]).
#[derive(Default)]
pub(crate) struct Events(Mutex<EventsInner>);

#[derive(Default)]
struct EventsInner {
    connection: Option<(u64, mpsc::UnboundedSender<GuestFrame>)>,
    pending: VecDeque<GuestEvent>,
}

impl Events {
    fn inner(&self) -> std::sync::MutexGuard<'_, EventsInner> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Send events to `connection` (`attachment` names it), the kept ones first.
    pub fn attach(&self, attachment: u64, connection: mpsc::UnboundedSender<GuestFrame>) {
        let mut inner = self.inner();
        while let Some(event) = inner.pending.pop_front() {
            let _ = connection.send(GuestFrame::Event { event });
        }
        inner.connection = Some((attachment, connection));
    }

    /// Keep events from now on, unless a newer connection replaced `attachment`.
    pub fn detach(&self, attachment: u64) {
        let mut inner = self.inner();
        if inner
            .connection
            .as_ref()
            .is_some_and(|(current, _)| *current == attachment)
        {
            inner.connection = None;
        }
    }

    pub fn push(&self, event: GuestEvent) {
        let mut inner = self.inner();
        if let Some((_, connection)) = &inner.connection
            && connection
                .send(GuestFrame::Event {
                    event: event.clone(),
                })
                .is_ok()
        {
            return;
        }
        if inner.pending.len() >= MAX_PENDING_EVENTS {
            inner.pending.pop_front();
        }
        inner.pending.push_back(event);
    }
}

/// What the browser network is asked.
enum Request {
    Command(BrowserCommand, oneshot::Sender<BrowserOutcome>),
    /// The agent is removed: no lease, nothing published.
    Drop(oneshot::Sender<()>),
}

/// The browser network's handle: commands run one at a time on its own task.
#[derive(Clone)]
pub(crate) struct BrowserNetwork {
    requests: mpsc::Sender<Request>,
}

impl BrowserNetwork {
    /// Start the browser network on its own task: nothing runs or is
    /// published until the harness pushes a lease (it does on connect).
    pub fn spawn(
        config: BrowserConfig,
        forwarder: Arc<dyn Forwarder>,
        clock: Box<dyn Clock>,
        events: Arc<Events>,
        timing: BrowserTiming,
    ) -> Result<Self, rootcause::Report> {
        let usage = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build()?;
        let (requests, received) = mpsc::channel(8);
        let mut network = Network {
            config,
            forwarder,
            clock,
            events,
            timing,
            usage,
            held: None,
            mode: Mode::Unpublished,
            run: None,
        };
        network.reset();
        tokio::spawn(network.serve(received));
        Ok(Self { requests })
    }

    /// Run a browser command to its outcome.
    pub async fn run(&self, command: BrowserCommand) -> BrowserOutcome {
        let (answer, answered) = oneshot::channel();
        if self
            .requests
            .send(Request::Command(command, answer))
            .await
            .is_err()
        {
            return BrowserOutcome::Failed {};
        }
        answered.await.unwrap_or(BrowserOutcome::Failed {})
    }

    /// Drop the lease and unpublish the network: the agent is gone.
    pub async fn drop_lease(&self) {
        let (answer, answered) = oneshot::channel();
        if self.requests.send(Request::Drop(answer)).await.is_ok() {
            let _ = answered.await;
        }
    }
}

/// Why the browser runs directly, as the journal and `browser.json` name
/// it: fixed words, never gost's, curl's or a host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum Failure {
    /// Nothing answered, or the answer wasn't HTTP.
    Connect,
    /// No answer in time.
    Timeout,
    /// The proxy refused the sign-in (407).
    Auth,
    /// The proxy, or gost, refused the tunnel.
    TunnelRefused,
    /// Nothing listened where gost should.
    Forwarder,
    /// gost exited.
    Exited,
    /// The lease's validity ran out.
    Expired,
    /// gost's configuration could not be written, or its unit not started.
    Config,
}

/// The lease the browser network holds.
struct Held {
    setting: BrowserSetting,
    /// When it may no longer be used, in boot time.
    deadline: Duration,
}

/// What the browser runs on, as published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Nothing is published: the switcher and the browser read direct,
    /// Macro unreachable.
    Unpublished,
    /// No residential IP.
    Direct,
    /// Through the held lease.
    Residential,
    /// Direct though a lease is held.
    Fallback {
        reason: FallbackReason,
        failure: Failure,
        id: Uuid,
        at: Duration,
        /// The lease it fell back from.
        lease: (Uuid, i64),
    },
}

struct Network {
    config: BrowserConfig,
    forwarder: Arc<dyn Forwarder>,
    clock: Box<dyn Clock>,
    events: Arc<Events>,
    timing: BrowserTiming,
    usage: reqwest::Client,
    held: Option<Held>,
    mode: Mode,
    /// The running forwarder's id, for its usage reports, and when it next reports.
    run: Option<(Uuid, Duration)>,
}

impl Network {
    async fn serve(mut self, mut requests: mpsc::Receiver<Request>) {
        let mut tick = tokio::time::interval(self.timing.tick);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                request = requests.recv() => match request {
                    Some(Request::Command(command, answer)) => {
                        let outcome = match command {
                            BrowserCommand::Lease { setting } => self.lease(*setting).await,
                            BrowserCommand::None {} => self.none().await,
                        };
                        let _ = answer.send(outcome);
                    }
                    Some(Request::Drop(answer)) => {
                        self.stop_forwarder().await;
                        self.held = None;
                        self.mode = Mode::Unpublished;
                        if let Err(error) = remove(&self.config.published) {
                            tracing::error!(error = %error, "the browser network could not be unpublished");
                        }
                        let _ = answer.send(());
                    }
                    None => {
                        self.stop_forwarder().await;
                        return;
                    }
                },
                _ = tick.tick() => self.watch().await,
            }
        }
    }

    /// At start: no forwarder, nothing published, no configuration left.
    fn reset(&mut self) {
        self.forwarder.stop();
        for path in [
            &self.config.configuration,
            &self.config.staging,
            &self.config.socket,
            &self.config.published,
        ] {
            if let Err(error) = remove(path) {
                tracing::error!(error = %error, path = %path.display(), "a browser network file could not be removed");
            }
        }
    }

    async fn lease(&mut self, setting: BrowserSetting) -> BrowserOutcome {
        let span = tracing::Span::current();
        span.record("proxy_id", tracing::field::display(setting.proxy_id));
        span.record("generation", setting.generation);
        span.record("valid_for_ms", setting.valid_for_ms);
        if !setting.well_formed() {
            return BrowserOutcome::Malformed {};
        }
        let now = self.clock.now();
        let deadline = now.saturating_add(Duration::from_millis(setting.valid_for_ms));
        let renewal = self
            .held
            .as_ref()
            .is_some_and(|held| held.setting.same_lease(&setting));
        span.record("renewal", renewal);
        self.held = Some(Held { setting, deadline });
        if !renewal {
            return self.try_residential().await;
        }
        match self.mode {
            // Each renewal checks the route the browser uses.
            Mode::Residential => match self.probe(&self.config.socket.clone()).await {
                Ok(()) => BrowserOutcome::Residential {},
                Err(failure) => self.failed(failure).await,
            },
            Mode::Fallback { reason, at, .. }
                if reason == FallbackReason::Unreachable
                    || now.saturating_sub(at) >= self.timing.retry_after =>
            {
                tracing::info!("browser network: trying the residential IP again");
                self.try_residential().await
            }
            Mode::Fallback { reason, id, .. } => BrowserOutcome::Fallback {
                fallback: self.report(reason, id),
            },
            Mode::Direct | Mode::Unpublished => self.try_residential().await,
        }
    }

    async fn none(&mut self) -> BrowserOutcome {
        self.stop_forwarder().await;
        self.held = None;
        if self.mode != Mode::Direct {
            tracing::info!("browser network: direct (no residential IP)");
        }
        self.mode = Mode::Direct;
        let published = serde_json::json!({
            "mode": "direct",
            "reason": "noResidentialIp",
            "failure": null,
            "fallback": null,
        });
        match self.publish(&published) {
            Ok(()) => BrowserOutcome::Direct {},
            Err(()) => BrowserOutcome::Failed {},
        }
    }

    /// The held lease's fallback report.
    fn report(&self, reason: FallbackReason, id: Uuid) -> BrowserFallback {
        let setting = &self
            .held
            .as_ref()
            .expect("a fallback is from a held lease")
            .setting;
        BrowserFallback {
            reason,
            id,
            proxy_id: setting.proxy_id,
            generation: setting.generation,
        }
    }

    /// gost chained to the held lease on the staging socket, probed there,
    /// and only then moved to where Chromium's relay connects; residential
    /// if it answers in time, else a fallback.
    async fn try_residential(&mut self) -> BrowserOutcome {
        self.stop_forwarder().await;
        let Some(held) = &self.held else {
            return BrowserOutcome::Failed {};
        };
        if let Err(error) = write_configuration(&self.config, &held.setting) {
            tracing::error!(error = %error, "browser network: gost's configuration could not be written");
            return self
                .fall_back(FallbackReason::ForwarderExited, Failure::Config)
                .await;
        }
        if !self.unit(Forwarder::start).await {
            tracing::warn!("browser network: the forwarder's unit didn't start");
            return self
                .fall_back(FallbackReason::ForwarderExited, Failure::Config)
                .await;
        }
        let run = Uuid::new_v4();
        self.run = Some((
            run,
            self.clock.now().saturating_add(self.timing.usage_every),
        ));

        let started = tokio::time::Instant::now();
        while !self.config.staging.exists() {
            if started.elapsed() >= self.timing.start_wait {
                tracing::warn!("browser network: the forwarder never listened");
                return self
                    .fall_back(FallbackReason::ForwarderExited, Failure::Forwarder)
                    .await;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        let mut result = Err(Failure::Connect);
        for attempt in 0..self.timing.probe_attempts.max(1) {
            if attempt > 0 {
                tokio::time::sleep(self.timing.probe_retry).await;
            }
            if self.expired() {
                break;
            }
            result = self.probe(&self.config.staging.clone()).await;
            if result.is_ok() {
                break;
            }
        }
        // Its validity may have run out while it was probed: never published then.
        if self.expired() {
            return self
                .fall_back(FallbackReason::Unreachable, Failure::Expired)
                .await;
        }
        if let Err(failure) = result {
            return self.failed(failure).await;
        }
        if let Err(error) = std::fs::rename(&self.config.staging, &self.config.socket) {
            tracing::error!(error = %error, "browser network: the forwarder's socket could not be moved");
            return self
                .fall_back(FallbackReason::ForwarderExited, Failure::Forwarder)
                .await;
        }

        let setting = &self.held.as_ref().expect("held above").setting;
        let published = serde_json::json!({
            "mode": "residential",
            "country": setting.country,
            "timeZone": setting.time_zone,
            "locale": setting.locale,
            "bypass": setting.bypass,
        });
        tracing::info!(
            country = setting.country.as_str(),
            "browser network: residential, pool reachable"
        );
        self.mode = Mode::Residential;
        match self.publish(&published) {
            Ok(()) => BrowserOutcome::Residential {},
            Err(()) => BrowserOutcome::Failed {},
        }
    }

    /// A probe that failed: the forwarder is gone (nothing answers), the
    /// lease ran out meanwhile, or the route failed.
    async fn failed(&mut self, failure: Failure) -> BrowserOutcome {
        if self.expired() {
            self.fall_back(FallbackReason::Unreachable, Failure::Expired)
                .await
        } else if failure == Failure::Forwarder {
            self.fall_back(FallbackReason::ForwarderExited, Failure::Exited)
                .await
        } else {
            self.fall_back(FallbackReason::ProbeFailed, failure).await
        }
    }

    fn expired(&self) -> bool {
        self.held
            .as_ref()
            .is_none_or(|held| self.clock.now() >= held.deadline)
    }

    /// Direct for `reason`, keeping the lease; gost stops first. The same
    /// fallback (reason and lease) keeps its id, also across a restart of
    /// the daemon while the browser still runs it.
    async fn fall_back(&mut self, reason: FallbackReason, failure: Failure) -> BrowserOutcome {
        self.stop_forwarder().await;
        let Some(held) = &self.held else {
            return BrowserOutcome::Failed {};
        };
        let (proxy_id, generation) = (held.setting.proxy_id, held.setting.generation);
        let id = match self.mode {
            Mode::Fallback {
                reason: current,
                id,
                lease,
                ..
            } if current == reason && lease == (proxy_id, generation) => id,
            _ => applied_fallback(&self.config.applied, reason, proxy_id, generation)
                .unwrap_or_else(Uuid::new_v4),
        };
        self.mode = Mode::Fallback {
            reason,
            failure,
            id,
            at: self.clock.now(),
            lease: (proxy_id, generation),
        };
        let span = tracing::Span::current();
        span.record("reason", <&str>::from(reason));
        span.record("failure", <&str>::from(failure));
        tracing::info!(
            "browser network: direct fallback reason={} failure={} id={id}",
            <&str>::from(reason),
            <&str>::from(failure),
        );
        let fallback = self.report(reason, id);
        self.events.push(GuestEvent::BrowserFallback { fallback });
        let published = serde_json::json!({
            "mode": "direct",
            "reason": reason,
            "failure": <&str>::from(failure),
            "fallback": {"id": id, "proxyId": proxy_id, "generation": generation},
        });
        match self.publish(&published) {
            Ok(()) => BrowserOutcome::Fallback { fallback },
            Err(()) => BrowserOutcome::Failed {},
        }
    }

    /// Between commands: the lease's deadline, whatever the harness does; a
    /// forwarder that exited; and the usage report that is due.
    async fn watch(&mut self) {
        use tracing::Instrument as _;

        if self.mode != Mode::Residential {
            return;
        }
        let lost = if self.expired() {
            Some((FallbackReason::Unreachable, Failure::Expired))
        } else if tokio::net::UnixStream::connect(&self.config.socket)
            .await
            .is_err()
        {
            tracing::warn!("browser network: the proxy forwarder exited");
            Some((FallbackReason::ForwarderExited, Failure::Exited))
        } else {
            None
        };
        if let Some((reason, failure)) = lost {
            let span = tracing::info_span!(
                "teammates.guest.browser.fallback",
                proxy_id = tracing::field::Empty,
                generation = tracing::field::Empty,
                reason = tracing::field::Empty,
                failure = tracing::field::Empty,
            );
            if let Some(held) = &self.held {
                span.record("proxy_id", tracing::field::display(held.setting.proxy_id));
                span.record("generation", held.setting.generation);
            }
            self.fall_back(reason, failure).instrument(span).await;
            return;
        }
        if let Some((run, due)) = self.run
            && self.clock.now() >= due
        {
            self.report_usage(run).await;
            self.run = Some((
                run,
                self.clock.now().saturating_add(self.timing.usage_every),
            ));
        }
    }

    /// Stop gost (its last byte count first) and remove what it held.
    async fn stop_forwarder(&mut self) {
        if let Some((run, _)) = self.run.take() {
            self.report_usage(run).await;
            if !self.unit(Forwarder::stop).await {
                tracing::error!("browser network: the forwarder's unit didn't stop");
            }
        }
        for path in [
            &self.config.configuration,
            &self.config.staging,
            &self.config.socket,
        ] {
            if let Err(error) = remove(path) {
                tracing::error!(error = %error, path = %path.display(), "a browser network file could not be removed");
            }
        }
    }

    /// Start or stop the forwarder's unit off the runtime (`systemctl`
    /// waits for the job); whether systemd did.
    async fn unit(&self, change: fn(&dyn Forwarder) -> bool) -> bool {
        let forwarder = Arc::clone(&self.forwarder);
        tokio::task::spawn_blocking(move || change(forwarder.as_ref()))
            .await
            .unwrap_or(false)
    }

    /// gost's running total for `run`, as an event; nothing when its
    /// metrics don't answer.
    async fn report_usage(&self, run: Uuid) {
        let url = format!("http://127.0.0.1:{}/metrics", self.config.metrics_port);
        let Ok(response) = self.usage.get(url).send().await else {
            return;
        };
        let Ok(body) = response.bytes().await else {
            return;
        };
        if body.len() > MAX_METRICS_BYTES {
            return;
        }
        if let Some(total_bytes) = transferred(&String::from_utf8_lossy(&body)) {
            self.events.push(GuestEvent::BrowserUsage {
                run_id: run,
                total_bytes,
            });
        }
    }

    /// A tunnel through the forwarder at `socket` to the held lease's
    /// gateway.
    async fn probe(&self, socket: &Path) -> Result<(), Failure> {
        let Some((host, port)) = self
            .held
            .as_ref()
            .and_then(|held| held.setting.probe_target())
        else {
            return Err(Failure::Connect);
        };
        let Ok(stream) = tokio::net::UnixStream::connect(socket).await else {
            return Err(Failure::Forwarder);
        };
        tokio::time::timeout(self.timing.probe_timeout, tunnel(stream, &host, port))
            .await
            .unwrap_or(Err(Failure::Timeout))
    }

    fn publish(&self, part: &serde_json::Value) -> Result<(), ()> {
        publish(&self.config.published, part).map_err(|error| {
            tracing::error!(error = %error, "the browser network could not be published");
        })
    }
}

/// `CONNECT host:port` through `stream`: any 200 passes.
async fn tunnel(
    mut stream: impl AsyncRead + AsyncWrite + Unpin,
    host: &str,
    port: u16,
) -> Result<(), Failure> {
    let request = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .await
        .map_err(|_| Failure::Connect)?;
    let mut answer = Vec::new();
    let mut buffer = [0u8; 512];
    while !answer.contains(&b'\n') && answer.len() < MAX_ANSWER_BYTES {
        let read = stream
            .read(&mut buffer)
            .await
            .map_err(|_| Failure::Connect)?;
        if read == 0 {
            break;
        }
        answer.extend_from_slice(&buffer[..read]);
    }
    let line = String::from_utf8_lossy(&answer);
    let status = line
        .lines()
        .next()
        .filter(|line| line.starts_with("HTTP/1."))
        .and_then(|line| line.split_whitespace().nth(1));
    match status {
        Some("200") => Ok(()),
        Some("407") => Err(Failure::Auth),
        Some(_) => Err(Failure::TunnelRefused),
        None => Err(Failure::Connect),
    }
}

/// gost's bytes in both directions, summed over its services, from its
/// Prometheus metrics.
pub(crate) fn transferred(metrics: &str) -> Option<u64> {
    let mut total: Option<f64> = None;
    for line in metrics.lines() {
        let Some(rest) = line
            .strip_prefix("gost_service_transfer_input_bytes_total")
            .or_else(|| line.strip_prefix("gost_service_transfer_output_bytes_total"))
        else {
            continue;
        };
        if !(rest.starts_with(' ') || rest.starts_with('{')) {
            continue;
        }
        if let Some(value) = rest
            .split_whitespace()
            .last()
            .and_then(|value| value.parse::<f64>().ok())
            .filter(|value| value.is_finite() && *value >= 0.0)
        {
            *total.get_or_insert(0.0) += value;
        }
    }
    // Byte counts, far below 2^53.
    total.map(|total| total.round() as u64)
}

/// gost's configuration for `setting`: one HTTP service on the staging
/// socket, chained to the proxy, and its metrics on loopback. Fatal logs
/// only: its words could name the pool.
fn configuration(config: &BrowserConfig, setting: &BrowserSetting) -> Zeroizing<String> {
    let upstream = &setting.upstream;
    let (connector, dialer) = match upstream.scheme {
        ProxyScheme::Http => ("http", "tcp"),
        ProxyScheme::Https => ("http", "tls"),
        ProxyScheme::Socks5 => ("socks5", "tcp"),
    };
    let value = serde_json::json!({
        "log": {"level": "fatal"},
        "metrics": {"addr": format!("127.0.0.1:{}", config.metrics_port), "path": "/metrics"},
        "services": [{
            "name": "browser",
            "addr": config.staging,
            "handler": {"type": "http", "chain": "pool"},
            "listener": {"type": "unix"},
        }],
        "chains": [{
            "name": "pool",
            "hops": [{
                "name": "pool",
                "nodes": [{
                    "name": "pool",
                    "addr": format!("{}:{}", upstream.host, upstream.port),
                    "connector": {
                        "type": connector,
                        "auth": {"username": upstream.username, "password": upstream.password},
                    },
                    "dialer": {"type": dialer},
                }],
            }],
        }],
    });
    Zeroizing::new(value.to_string())
}

/// Write gost's configuration root-only, replacing whatever is there.
fn write_configuration(config: &BrowserConfig, setting: &BrowserSetting) -> std::io::Result<()> {
    write_replacing(
        &config.configuration,
        configuration(config, setting).as_bytes(),
        0o600,
    )
}

/// Publish what the browser starts with, world-readable, replaced whole.
fn publish(path: &Path, part: &serde_json::Value) -> std::io::Result<()> {
    write_replacing(path, format!("{part}\n").as_bytes(), 0o644)
}

/// Replace `path` with `contents` at `mode`: a staged file created anew
/// beside it (whatever was staged there is removed, never written through)
/// and renamed over it.
fn write_replacing(path: &Path, contents: &[u8], mode: u32) -> std::io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".guest-staged");
    let staged = path.with_file_name(name);
    remove(&staged)?;
    let written = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&staged)?;
        // Whatever the daemon's umask.
        file.set_permissions(std::fs::Permissions::from_mode(mode))?;
        file.write_all(contents)?;
        file.sync_all()?;
        std::fs::rename(&staged, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    written
}

fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The id of the fallback root's snapshot says the browser started on, if
/// it is this one (its reason and lease).
fn applied_fallback(
    applied: &Path,
    reason: FallbackReason,
    proxy_id: Uuid,
    generation: i64,
) -> Option<Uuid> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Applied {
        mode: String,
        reason: Option<FallbackReason>,
        fallback: Option<AppliedFallback>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct AppliedFallback {
        id: Uuid,
        proxy_id: Option<Uuid>,
        generation: Option<i64>,
    }
    let bytes = std::fs::read(applied).ok()?;
    if bytes.len() > 64 * 1024 {
        return None;
    }
    let applied: Applied = serde_json::from_slice(&bytes).ok()?;
    let fallback = applied.fallback?;
    (applied.mode == "direct"
        && applied.reason == Some(reason)
        && fallback.proxy_id == Some(proxy_id)
        && fallback.generation == Some(generation))
    .then_some(fallback.id)
}
