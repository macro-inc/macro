//! The daemon's persistent connection to the harness service and the ACP
//! process behind it. Connecting when the daemon starts lets the service probe
//! models before the first agent is created. One connection carries every
//! session of every agent bound to this harness.
//!
//! Exposes [`RuntimeDialer`] so alternative transports (such as Wave 1B's
//! HTTP/2 gRPC bidi stream with WebSocket fallback) plug in cleanly without
//! changing the supervisor, bridge, or adopted-session multiplexer.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use agent_runtime_protocol_core::connection::RuntimeChannel;
use macrod_core::ports::DialError;
use tokio::sync::{Notify, watch};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite;
use tokio_util::task::AbortOnDropHandle;

use crate::adopted::AdoptedSessionManager;
use crate::clients::acp_process::RunningAgent;
use crate::clients::link::WebSocketDialer;
use crate::computer::Computer;
use crate::config::{Harness, HarnessCredentials, MacroApi};
use crate::guard::RuntimeGuard;
use crate::harness::{self, BridgeEnd, Handoffs, LineTap};
use crate::retry_delay::RetryDelays;
use crate::turns::ActiveTurns;

#[cfg(test)]
mod test;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long one dial may take before it is retried.
const DIAL_TIMEOUT: Duration = Duration::from_secs(5);
/// A connection that lasted this long was healthy: its loss is redialed at
/// once rather than after a backoff step. A minute, so a link that keeps
/// dying soon after it connects backs off: the gateway drops a socket after
/// 6 s without a frame, and a laptop that wakes briefly from sleep connects
/// for a few seconds at a time; redialing each at once loops, and every dial
/// makes the service list and reattach this harness's sessions again.
const HEALTHY_CONNECTION: Duration = Duration::from_secs(60);
/// The first redial after a failure; later ones double up to the cap. Short:
/// a booting computer's first dial often races its network.
const FIRST_RECONNECT_DELAY: Duration = Duration::from_millis(250);
const MAX_RECONNECT_DELAY: Duration = Duration::from_secs(30);
/// How far back [`RedialHistory`] looks for connections that ended.
const FLAP_WINDOW: Duration = Duration::from_secs(10 * 60);
/// How many connections ending within [`FLAP_WINDOW`] make the link flapping:
/// even a healthy one's loss then backs off, since each dial makes the
/// service restore this harness's sessions again.
const FLAP_DISCONNECTS: usize = 3;

/// Transport-agnostic seam for opening a persistent [`RuntimeChannel`] to the
/// harness service. Wave 1A provides [`WebSocketDialer`]; Wave 1B plugs in a
/// gRPC-with-WebSocket-fallback implementation here.
pub(crate) trait RuntimeDialer: Send + Sync + 'static {
    fn transport_name(&self) -> &'static str;

    fn dial<'a>(
        &'a self,
        macro_api: &'a MacroApi,
        token: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<RuntimeChannel, DialError>> + Send + 'a>>;
}

/// The daemon's connection to its harness's sessions.
///
/// Owns one connection supervisor, independent of trigger delivery. Dropping
/// the runtime aborts the supervisor and drops its bridge, which closes the
/// socket and terminates the ACP process group.
pub struct Runtime {
    connected: watch::Receiver<bool>,
    agents_changed: Arc<Notify>,
    _task: AbortOnDropHandle<()>,
}

impl Runtime {
    /// Start connecting with the default [`WebSocketDialer`] and keep the
    /// harness available for model discovery and agent sessions until dropped.
    #[expect(clippy::too_many_arguments, reason = "the supervisor's whole input")]
    pub(crate) fn start(
        macro_api: &MacroApi,
        credentials: &HarnessCredentials,
        harness: Option<Harness>,
        cwd: &Path,
        guard: RuntimeGuard,
        tap: Option<LineTap>,
        turns: ActiveTurns,
        adopted: Option<RunningAgent>,
        handoffs: Handoffs,
        computer: Option<Arc<Computer>>,
        adopted_sessions: Arc<AdoptedSessionManager>,
    ) -> Self {
        Self::start_with_dialer(
            Arc::new(WebSocketDialer),
            macro_api,
            credentials,
            harness,
            cwd,
            guard,
            tap,
            turns,
            adopted,
            handoffs,
            computer,
            adopted_sessions,
        )
    }

    /// Start connecting with an explicit [`RuntimeDialer`] implementation.
    #[expect(clippy::too_many_arguments, reason = "the supervisor's whole input")]
    pub(crate) fn start_with_dialer(
        dialer: Arc<dyn RuntimeDialer>,
        macro_api: &MacroApi,
        credentials: &HarnessCredentials,
        harness: Option<Harness>,
        cwd: &Path,
        guard: RuntimeGuard,
        tap: Option<LineTap>,
        turns: ActiveTurns,
        adopted: Option<RunningAgent>,
        handoffs: Handoffs,
        computer: Option<Arc<Computer>>,
        adopted_sessions: Arc<AdoptedSessionManager>,
    ) -> Self {
        let (connected_tx, connected) = watch::channel(false);
        let agents_changed = Arc::new(Notify::new());
        let task = tokio::spawn(serve(
            dialer,
            macro_api.clone(),
            credentials.token.clone(),
            harness,
            cwd.to_owned(),
            guard,
            tap,
            turns,
            connected_tx,
            Arc::clone(&agents_changed),
            adopted,
            handoffs,
            computer,
            adopted_sessions,
        ));
        Self {
            connected,
            agents_changed,
            _task: AbortOnDropHandle::new(task),
        }
    }

    /// Follows whether the runtime connection is currently up.
    pub fn connection_state(&self) -> watch::Receiver<bool> {
        self.connected.clone()
    }

    /// Raised when the service says the agents bound to this harness may have
    /// changed. A raise while nobody waits is kept for the next waiter.
    pub fn agents_changed(&self) -> Arc<Notify> {
        Arc::clone(&self.agents_changed)
    }

    /// Wait briefly for the supervisor to connect before dispatching a prompt.
    /// Callers never open a second connection while it is reconnecting.
    pub async fn ensure_connected(&self) -> Result<(), tungstenite::Error> {
        let mut connected = self.connected.clone();
        match tokio::time::timeout(CONNECT_TIMEOUT, connected.wait_for(|ready| *ready)).await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(_)) => Err(tungstenite::Error::ConnectionClosed),
            Err(_) => Err(tungstenite::Error::Io(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "the runtime gateway did not connect in time",
            ))),
        }
    }
}

/// Reconnect even after a clean close or a long outage: model discovery must
/// recover without requiring an agent mention. Authentication failures stop
/// the supervisor until the user re-pairs or restarts the daemon.
#[expect(clippy::too_many_arguments, reason = "the supervisor's whole input")]
async fn serve(
    dialer: Arc<dyn RuntimeDialer>,
    macro_api: MacroApi,
    token: String,
    harness: Option<Harness>,
    cwd: PathBuf,
    guard: RuntimeGuard,
    tap: Option<LineTap>,
    turns: ActiveTurns,
    connected: watch::Sender<bool>,
    agents_changed: Arc<Notify>,
    mut adopted: Option<RunningAgent>,
    mut handoffs: Handoffs,
    computer: Option<Arc<Computer>>,
    adopted_sessions: Arc<AdoptedSessionManager>,
) {
    let mut backoff = reconnect_strategy();
    let mut history = RedialHistory::default();
    let transport = dialer.transport_name();
    let client_version = crate::update::VERSION;
    loop {
        let mut lasted = None;
        let mut retry_after = None;
        if adopted.is_none()
            && let Some(harness) = harness.as_ref()
        {
            adopted = start_ahead(harness, &cwd);
        }
        let dial_started = Instant::now();
        let dialed = tokio::select! {
            dialed = tokio::time::timeout(DIAL_TIMEOUT, dialer.dial(&macro_api, &token)) => dialed,
            request = handoffs.next() => {
                answer_between_bridges(request, adopted.take(), &turns);
                return;
            }
        };
        let dial_ms = dial_started.elapsed().as_millis() as u64;
        match dialed {
            Ok(Ok(channel)) => {
                connected.send_replace(true);
                tracing::info!(
                    transport,
                    client_version,
                    dial_ms,
                    adopted = adopted.is_some(),
                    primary_harness = harness.is_some(),
                    "harness bridge starting"
                );
                let started = Instant::now();
                match harness::bridge(
                    harness.as_ref(),
                    &cwd,
                    &guard,
                    channel,
                    tap.clone(),
                    &turns,
                    adopted.take(),
                    &mut handoffs,
                    computer.clone(),
                    &agents_changed,
                    Arc::clone(&adopted_sessions),
                )
                .await
                {
                    Ok(BridgeEnd::Closed) => {
                        tracing::info!(
                            transport,
                            session_ms = started.elapsed().as_millis() as u64,
                            "harness bridge ended; reconnecting"
                        );
                    }
                    #[cfg(unix)]
                    Ok(BridgeEnd::HandedOff) => {
                        tracing::info!(
                            transport,
                            session_ms = started.elapsed().as_millis() as u64,
                            "harness bridge handed its agent off"
                        );
                        connected.send_replace(false);
                        return;
                    }
                    Err(error) => {
                        tracing::warn!(
                            transport,
                            session_ms = started.elapsed().as_millis() as u64,
                            error = ?error,
                            "harness bridge ended; reconnecting"
                        );
                    }
                }
                connected.send_replace(false);
                lasted = Some(started.elapsed());
            }
            Ok(Err(error)) => {
                if !error.retryable {
                    tracing::error!(
                        transport,
                        client_version,
                        dial_ms,
                        retryable = false,
                        error = %error,
                        "runtime connection refused; check configuration or re-pair"
                    );
                    return;
                }
                retry_after = error.retry_after;
                tracing::warn!(
                    transport,
                    client_version,
                    dial_ms,
                    retryable = true,
                    retry_after_secs = retry_after.map(|d| d.as_secs()),
                    error = %error,
                    "runtime connection failed; reconnecting"
                );
            }
            Err(_) => {
                tracing::warn!(
                    transport,
                    client_version,
                    dial_ms,
                    "runtime connection timed out; reconnecting"
                );
            }
        }
        let delay = retry_after
            .unwrap_or_else(|| redial_delay(lasted, Instant::now(), &mut history, &mut backoff))
            .min(MAX_RECONNECT_DELAY);
        tokio::select! {
            () = tokio::time::sleep(delay) => {}
            request = handoffs.next() => {
                answer_between_bridges(request, adopted.take(), &turns);
                return;
            }
        }
    }
}

fn start_ahead(harness: &Harness, cwd: &Path) -> Option<RunningAgent> {
    let _span = tracing::info_span!("macrod.agent.start_ahead").entered();
    harness::agent_process(harness, cwd)
        .start()
        .inspect_err(
            |error| tracing::warn!(error = ?error, "could not start the agent ahead of the dial"),
        )
        .ok()
}

#[cfg(unix)]
fn answer_between_bridges(
    reply: harness::HandoffRequest,
    adopted: Option<RunningAgent>,
    turns: &ActiveTurns,
) {
    let handed = adopted.and_then(|agent| {
        agent
            .hand_off(turns.snapshot())
            .inspect_err(|error| tracing::warn!(error = ?error, "could not hand the agent off"))
            .ok()
    });
    let _ = reply.send(handed);
}

#[cfg(not(unix))]
fn answer_between_bridges(
    request: std::convert::Infallible,
    _adopted: Option<RunningAgent>,
    _turns: &ActiveTurns,
) {
    match request {}
}

/// When this daemon's recent connections ended, to tell a link that keeps
/// dropping after a minute or two from one that dropped once.
#[derive(Debug, Default)]
struct RedialHistory {
    ended: std::collections::VecDeque<Instant>,
}

impl RedialHistory {
    /// Record a connection ending at `now`, and say whether the link is
    /// flapping: [`FLAP_DISCONNECTS`] connections ended within
    /// [`FLAP_WINDOW`].
    fn ended(&mut self, now: Instant) -> bool {
        self.ended
            .retain(|at| now.saturating_duration_since(*at) < FLAP_WINDOW);
        if self.ended.len() >= FLAP_DISCONNECTS {
            self.ended.pop_front();
        }
        self.ended.push_back(now);
        self.ended.len() >= FLAP_DISCONNECTS
    }

    /// Forget every earlier loss: a connection outlived the window.
    fn clear(&mut self) {
        self.ended.clear();
    }
}

/// How long to wait before the next dial, given how long the last
/// connection lasted (`None` when the dial itself failed) and when earlier
/// ones ended. A healthy connection's loss is redialed at once, unless
/// connections keep ending: then it backs off like a failure, until one
/// outlives [`FLAP_WINDOW`].
fn redial_delay(
    lasted: Option<Duration>,
    now: Instant,
    history: &mut RedialHistory,
    backoff: &mut RetryDelays,
) -> Duration {
    let Some(lasted) = lasted else {
        return backoff.next_delay();
    };
    if lasted >= FLAP_WINDOW {
        history.clear();
    }
    let flapping = history.ended(now);
    if lasted >= HEALTHY_CONNECTION && !flapping {
        backoff.reset();
        return Duration::ZERO;
    }
    backoff.next_delay()
}

fn reconnect_strategy() -> RetryDelays {
    RetryDelays::new(FIRST_RECONNECT_DELAY, MAX_RECONNECT_DELAY)
}
