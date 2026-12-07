//! An agent computer's browser network over its guest's socket: the replica
//! holding the socket asks the proxy pool for the computer's lease on its
//! behalf (`team_agents_core::browser_proxies`) and pushes it as
//! `browser.lease`, renewed every [`RESIDENTIAL_RENEW_EVERY`] with
//! [`LEASE_VALIDITY`] to run, or `browser.none` once while the agent waits
//! for a proxy (asking again every [`DIRECT_ASK_EVERY`]). Asking is what
//! keeps the lease and the agent's place in line, as the computer's own
//! renewals did. What the guest answers (residential, or a fallback) is
//! recorded as the pool's observation; a fallback event reports a failing
//! proxy for Macro's own check and asks again at once. The guest's usage
//! events feed the `ahs.proxy.bytes` counter.
//!
//! The lease carries the proxy's sign-in: spans carry ids, generations and
//! outcome kinds only.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use hosted_runtimes_core::guest::command::{
    GuestCommandError, GuestCommands as _, SharedGuestCommands, outcome_kind,
};
use hosted_runtimes_core::ids::ComputerId;
use opentelemetry::metrics::Counter;
use team_agents_core::browser_network::{
    AgentBrowserNetwork, FailureReason, FallbackReason as PoolFallbackReason, ProxyFailed,
    ProxyScheme as PoolScheme,
};
use team_agents_core::browser_proxies::BrowserProxyService;
use team_agents_core::browser_proxies::lease::Observation;
use team_agents_core::models::TeamAgentError;
use teammate_guest_protocol::browser::{
    BrowserCommand, BrowserFallback, BrowserOutcome, BrowserSetting, FallbackReason, ProxyScheme,
    ProxyUpstream,
};
use teammate_guest_protocol::command::{GuestCommand, GuestOutcome};
use teammate_guest_protocol::frame::{Envelope, GuestEvent};
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;
use uuid::Uuid;

#[cfg(test)]
pub(super) mod test;

/// How long a pushed lease may run unrenewed: within the pool's 15 minutes
/// (`LEASE_STALE_AFTER`), so a guest the harness lost stops using a proxy
/// before Macro gives it to another agent.
pub(crate) const LEASE_VALIDITY: Duration = Duration::from_secs(10 * 60);
/// How often a residential lease is renewed: twice within its validity.
pub(crate) const RESIDENTIAL_RENEW_EVERY: Duration = Duration::from_secs(5 * 60);
/// How often the pool is asked for an agent browsing directly.
pub(crate) const DIRECT_ASK_EVERY: Duration = Duration::from_secs(60);
/// How long `browser.lease` may take: gost's start and up to four probes.
const LEASE_DEADLINE: Duration = Duration::from_secs(90);
/// How long `browser.none` may take: stopping gost and one file.
const NONE_DEADLINE: Duration = Duration::from_secs(30);
/// A forwarder run that has not reported for this long is forgotten.
const RUN_IDLE: Duration = Duration::from_secs(60 * 60);

/// The pool, as a computer's guest socket sees it.
pub(crate) trait GuestBrowserNetwork: Send + Sync {
    /// The lease to push to `computer_id`'s guest, renewed; `None` while its
    /// agent browses directly, or when the computer runs no agent.
    fn lease(
        &self,
        computer_id: ComputerId,
    ) -> BoxFuture<'_, Result<Option<BrowserSetting>, rootcause::Report>>;

    /// What the guest answered the lease `on` (its proxy and generation):
    /// recorded as the pool's observation.
    fn answered(
        &self,
        computer_id: ComputerId,
        on: (Uuid, i64),
        outcome: BrowserOutcome,
    ) -> BoxFuture<'_, ()>;

    /// The guest fell back from its lease: recorded, and a proxy that failed
    /// is checked by Macro, which moves the agent off it if it is bad.
    fn fell_back(&self, computer_id: ComputerId, fallback: BrowserFallback) -> BoxFuture<'_, ()>;

    /// The guest's forwarder moved `total_bytes` in run `run_id` so far.
    fn used(&self, computer_id: ComputerId, run_id: Uuid, total_bytes: u64);
}

/// [`GuestBrowserNetwork`] over the proxy pool.
pub(crate) struct PoolBrowserNetwork<Pool> {
    pool: Arc<Pool>,
    usage: Usage,
}

impl<Pool> PoolBrowserNetwork<Pool> {
    pub(crate) fn new(pool: Arc<Pool>) -> Self {
        Self {
            pool,
            usage: Usage::new(),
        }
    }
}

impl<Pool: BrowserProxyService> GuestBrowserNetwork for PoolBrowserNetwork<Pool> {
    fn lease(
        &self,
        computer_id: ComputerId,
    ) -> BoxFuture<'_, Result<Option<BrowserSetting>, rootcause::Report>> {
        Box::pin(async move {
            let caller = match self.pool.caller_of(computer_id).await {
                Ok(caller) => caller,
                Err(TeamAgentError::NotFound) => return Ok(None),
                Err(error) => return Err(rootcause::Report::new(error).into_dynamic()),
            };
            match self.pool.own_network(caller).await {
                Ok(network) => Ok(setting(network)),
                // Its computer was released, or its agent removed.
                Err(TeamAgentError::NotFound) => Ok(None),
                Err(error) => Err(rootcause::Report::new(error).into_dynamic()),
            }
        })
    }

    fn answered(
        &self,
        computer_id: ComputerId,
        on: (Uuid, i64),
        outcome: BrowserOutcome,
    ) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            let (on, observation) = match outcome {
                BrowserOutcome::Residential {} => (on, Observation::Residential),
                BrowserOutcome::Fallback { fallback } => (
                    (fallback.proxy_id, fallback.generation),
                    Observation::Fallback {
                        reason: pool_reason(fallback.reason),
                        id: fallback.id,
                    },
                ),
                BrowserOutcome::Direct {}
                | BrowserOutcome::Malformed {}
                | BrowserOutcome::Failed {} => {
                    return;
                }
            };
            self.observe(computer_id, on, observation).await;
        })
    }

    fn fell_back(&self, computer_id: ComputerId, fallback: BrowserFallback) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            let failure = match fallback.reason {
                FallbackReason::ProbeFailed => FailureReason::ProbeFailed,
                FallbackReason::ForwarderExited => FailureReason::ForwarderExited,
                FallbackReason::Unreachable => {
                    let observation = Observation::Fallback {
                        reason: PoolFallbackReason::Unreachable,
                        id: fallback.id,
                    };
                    self.observe(
                        computer_id,
                        (fallback.proxy_id, fallback.generation),
                        observation,
                    )
                    .await;
                    return;
                }
            };
            let reported = async {
                let caller = self.pool.caller_of(computer_id).await?;
                self.pool
                    .report_failed(
                        caller,
                        ProxyFailed {
                            proxy_id: fallback.proxy_id,
                            generation: fallback.generation,
                            reason: failure,
                            fallback_id: fallback.id,
                        },
                    )
                    .await
            };
            if let Err(error) = reported.await {
                tracing::warn!(%computer_id, error = ?error, "could not report a guest's failing proxy");
            }
        })
    }

    fn used(&self, computer_id: ComputerId, run_id: Uuid, total_bytes: u64) {
        let new_bytes = self
            .usage
            .advance(computer_id, run_id, total_bytes, Instant::now());
        tracing::info!(
            %computer_id,
            proxy.session_id = %run_id,
            proxy.reported_bytes = total_bytes,
            proxy.new_bytes = new_bytes,
            "agent browser proxy usage"
        );
        if new_bytes > 0 {
            self.usage.bytes.add(new_bytes, &[]);
        }
    }
}

impl<Pool: BrowserProxyService> PoolBrowserNetwork<Pool> {
    async fn observe(&self, computer_id: ComputerId, on: (Uuid, i64), observation: Observation) {
        let observed = async {
            let caller = self.pool.caller_of(computer_id).await?;
            self.pool.observed(caller, on, observation).await
        };
        if let Err(error) = observed.await {
            tracing::warn!(%computer_id, error = ?error, "could not record how a guest's browser runs");
        }
    }
}

fn pool_reason(reason: FallbackReason) -> PoolFallbackReason {
    match reason {
        FallbackReason::Unreachable => PoolFallbackReason::Unreachable,
        FallbackReason::ProbeFailed => PoolFallbackReason::ProbeFailed,
        FallbackReason::ForwarderExited => PoolFallbackReason::ForwarderExited,
    }
}

/// The lease to push for `network`, valid for at most [`LEASE_VALIDITY`] and
/// never past its provider's expiry; `None` for direct, or for a proxy whose
/// provider validity is over.
pub(crate) fn setting(network: AgentBrowserNetwork) -> Option<BrowserSetting> {
    let AgentBrowserNetwork::Residential {
        proxy_id,
        generation,
        country,
        time_zone,
        locale,
        upstream,
        bypass,
        gateway,
        valid_for_seconds,
    } = network
    else {
        return None;
    };
    let validity = valid_for_seconds
        .map(|seconds| Duration::from_secs(u64::from(seconds)).min(LEASE_VALIDITY))
        .unwrap_or(LEASE_VALIDITY);
    if validity.is_zero() {
        return None;
    }
    Some(BrowserSetting {
        proxy_id,
        generation,
        country: country.to_string(),
        time_zone: time_zone.name().to_owned(),
        locale,
        bypass,
        upstream: ProxyUpstream {
            scheme: match upstream.scheme {
                PoolScheme::Http => ProxyScheme::Http,
                PoolScheme::Https => ProxyScheme::Https,
                PoolScheme::Socks5 => ProxyScheme::Socks5,
            },
            host: upstream.host.as_str().to_owned(),
            port: upstream.port.get(),
            username: upstream.username.expose().to_owned(),
            password: upstream.password.expose().to_owned(),
        },
        probe: gateway,
        valid_for_ms: u64::try_from(validity.as_millis()).unwrap_or(u64::MAX),
    })
}

/// The bytes each forwarder run has reported, so a repeated total counts
/// once. Held in memory: after a restart, or on another replica, a run's
/// bytes can be counted again; the exact figure is the largest
/// `proxy.reported_bytes` per run in the logs.
struct Usage {
    runs: Mutex<HashMap<(ComputerId, Uuid), (u64, Instant)>>,
    bytes: Counter<u64>,
}

impl Usage {
    fn new() -> Self {
        Self {
            runs: Mutex::default(),
            bytes: opentelemetry::global::meter("agent_harness_service")
                .u64_counter("ahs.proxy.bytes")
                .with_description("Bytes agent browsers moved through their proxy pool")
                .with_unit("By")
                .build(),
        }
    }

    /// Takes `total` for the run and answers the bytes beyond the largest
    /// total it reported before.
    fn advance(&self, computer_id: ComputerId, run: Uuid, total: u64, now: Instant) -> u64 {
        let mut runs = self
            .runs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        runs.retain(|_, (_, at)| now.duration_since(*at) < RUN_IDLE);
        let (reported, at) = runs.entry((computer_id, run)).or_insert((0, now));
        *at = now;
        let new_bytes = total.saturating_sub(*reported);
        *reported = (*reported).max(total);
        new_bytes
    }
}

/// What the harness last pushed to a socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pushed {
    Nothing,
    Lease,
    None,
}

/// The browser network's rhythm: the protocol's, or a test's shorter one.
/// Each wait is longer by up to `jitter` of itself, so a replica's sockets
/// (all admitted together after a restart) don't ask the pool in step.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BrowserRhythm {
    pub residential: Duration,
    pub direct: Duration,
    pub jitter: f64,
}

impl Default for BrowserRhythm {
    fn default() -> Self {
        Self {
            residential: RESIDENTIAL_RENEW_EVERY,
            direct: DIRECT_ASK_EVERY,
            jitter: 0.2,
        }
    }
}

impl BrowserRhythm {
    fn jittered(&self, wait: Duration) -> Duration {
        // A random fraction from a v4 id's random bits.
        let fraction = (Uuid::new_v4().as_u64_pair().1 >> 11) as f64 / (1u64 << 53) as f64;
        wait + wait.mul_f64(self.jitter.clamp(0.0, 1.0) * fraction)
    }
}

/// Keep `computer_id`'s browser network while its socket on this replica
/// lives (until `cancel`): push its lease at once, renew it, and act on the
/// guest's browser events.
pub(crate) async fn keep_browser_network(
    commands: SharedGuestCommands,
    network: Arc<dyn GuestBrowserNetwork>,
    computer_id: ComputerId,
    mut events: mpsc::UnboundedReceiver<GuestEvent>,
    rhythm: BrowserRhythm,
    cancel: CancellationToken,
) {
    let mut pushed = Pushed::Nothing;
    let mut next = Instant::now();
    loop {
        tokio::select! {
            () = cancel.cancelled() => return,
            Some(event) = events.recv() => match event {
                GuestEvent::BrowserFallback { fallback } => {
                    let span = tracing::info_span!(
                        "teammates.guest.browser_fallback",
                        %computer_id,
                        proxy_id = %fallback.proxy_id,
                        generation = fallback.generation,
                        reason = <&str>::from(fallback.reason),
                    );
                    network.fell_back(computer_id, fallback).instrument(span).await;
                    // Macro may have moved the agent off a bad proxy.
                    next = Instant::now();
                }
                GuestEvent::BrowserUsage { run_id, total_bytes } => {
                    network.used(computer_id, run_id, total_bytes);
                }
                GuestEvent::Home { .. } => {}
            },
            () = tokio::time::sleep_until(next) => {
                let wait = push(&commands, network.as_ref(), computer_id, &mut pushed, rhythm).await;
                next = Instant::now() + rhythm.jittered(wait);
            }
        }
    }
}

/// One round: ask the pool, push what it says (`none` only when it
/// changed), record the answer; the wait before the next.
async fn push(
    commands: &SharedGuestCommands,
    network: &dyn GuestBrowserNetwork,
    computer_id: ComputerId,
    pushed: &mut Pushed,
    rhythm: BrowserRhythm,
) -> Duration {
    let span = tracing::info_span!(
        "teammates.guest.browser_lease",
        %computer_id,
        network = tracing::field::Empty,
        proxy_id = tracing::field::Empty,
        generation = tracing::field::Empty,
        valid_for_ms = tracing::field::Empty,
        sent = tracing::field::Empty,
        outcome = tracing::field::Empty,
    );
    async {
        let span = tracing::Span::current();
        let setting = match network.lease(computer_id).await {
            Ok(setting) => setting,
            Err(error) => {
                span.record("outcome", "pool_unavailable");
                tracing::warn!(%computer_id, error = ?error, "could not read a guest's browser network");
                return rhythm.direct;
            }
        };
        let on = setting
            .as_ref()
            .map(|setting| (setting.proxy_id, setting.generation));
        let (command, deadline) = match setting {
            Some(setting) => {
                span.record("network", "residential");
                span.record("proxy_id", tracing::field::display(setting.proxy_id));
                span.record("generation", setting.generation);
                span.record("valid_for_ms", setting.valid_for_ms);
                (
                    BrowserCommand::Lease {
                        setting: Box::new(setting),
                    },
                    LEASE_DEADLINE,
                )
            }
            None => {
                span.record("network", "direct");
                if *pushed == Pushed::None {
                    span.record("sent", false);
                    return rhythm.direct;
                }
                (BrowserCommand::None {}, NONE_DEADLINE)
            }
        };
        let envelope = Envelope {
            id: Uuid::now_v7(),
            traceparent: None,
            deadline_ms: u64::try_from(deadline.as_millis()).unwrap_or(u64::MAX),
            command: GuestCommand::Browser(command),
        };
        span.record("sent", true);
        let (progress, _) = mpsc::unbounded_channel();
        match commands.send(computer_id, envelope, progress).await {
            Ok(outcome) => {
                span.record("outcome", outcome_kind(&outcome));
                if let GuestOutcome::Browser(outcome) = outcome {
                    *pushed = match (&outcome, on) {
                        (BrowserOutcome::Malformed {} | BrowserOutcome::Failed {}, _) => {
                            Pushed::Nothing
                        }
                        (_, Some(_)) => Pushed::Lease,
                        (_, None) => Pushed::None,
                    };
                    if let Some(on) = on {
                        network.answered(computer_id, on, outcome).await;
                    }
                }
            }
            // Expired, timed out or undelivered alike: whether the guest
            // applied it is unknown, so `none` is not assumed sent, and the
            // next push comes on the shorter rhythm, well within the
            // lease it renews.
            Err(error) => {
                let kind = match error {
                    GuestCommandError::Expired => "expired",
                    GuestCommandError::TimedOut => "timed_out",
                    _ => "not_sent",
                };
                span.record("outcome", kind);
                tracing::warn!(%computer_id, error = ?error, "could not push a guest its browser network");
                *pushed = Pushed::Nothing;
                return rhythm.direct;
            }
        }
        if on.is_some() {
            rhythm.residential
        } else {
            rhythm.direct
        }
    }
    .instrument(span)
    .await
}
