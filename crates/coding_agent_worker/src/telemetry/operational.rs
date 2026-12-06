//! Only typed operational events can enter this exporter. It never subscribes to tracing.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use agent_session::domain::model::AgentSessionId;
use opentelemetry::trace::{TraceContextExt as _, TraceId};
use serde::Serialize;
use tokio::sync::{mpsc, oneshot};
use tokio_util::task::AbortOnDropHandle;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

use crate::config::{HarnessCredentials, MacroApi};
use crate::retry_delay::RetryDelays;
use crate::trigger::{EventOutcome, TriggerKind};
use crate::update::{ReleaseTag, log::CheckOutcome};

mod version;
use version::BuildVersion;

macro_env_var::maybe_env_vars! {
    pub struct MacrodOperationalLogsUrl;
}

const FAILURE_CAPACITY: usize = 256;
const SUCCESS_CAPACITY: usize = 64;
const BATCH_SIZE: usize = 32;
const MAX_AUTH_REJECTIONS: u8 = 3;
const SEND_INTERVAL: Duration = Duration::from_secs(1);
const DROP_REPORT_INTERVAL: Duration = Duration::from_secs(60);

#[cfg(test)]
mod test;

#[derive(Default, Serialize)]
pub(crate) struct TriggerDetails {
    pub session_id: Option<AgentSessionId>,
    pub resumed: bool,
    pub workspace_prepare_ms: Option<u32>,
    pub create_ms: Option<u32>,
    pub ensure_connected_ms: Option<u32>,
    pub prompt_ms: Option<u32>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StreamReason {
    StartTimeout,
    Stalled,
    Disconnected,
    CredentialsRefused,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mode {
    Panel,
    Service,
}

#[derive(Clone, Copy, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OperationalApplyMethod {
    #[cfg(unix)]
    ExecveHandoff,
    #[cfg(unix)]
    FreshAgentFallback,
    #[cfg(any(windows, test))]
    NextLaunch,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum UpdateResult {
    Staged,
    FetchFailed,
    ChecksumFailed,
    StageFailed,
    SmokeTestFailed,
    Restarted,
    #[cfg(unix)]
    SwapFailed,
    #[cfg(unix)]
    RestartFailed,
    #[cfg(windows)]
    Installed,
    #[cfg(windows)]
    InstallFailed,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Record {
    Trigger {
        event_id: macro_uuid::Uuid,
        work: Option<TriggerKind>,
        outcome: EventOutcome,
        api_status: Option<u16>,
        elapsed_ms: u32,
        receipt_lag_ms: Option<u32>,
        trace_id: Option<OperationalTraceId>,
        sample_rate: u8,
        #[serde(flatten)]
        details: TriggerDetails,
    },
    Startup {
        mode: Mode,
        release_tag_present: bool,
        from_handoff: bool,
        updates_enabled: bool,
    },
    UpdateCheck {
        current: ReleaseTag,
        latest: Option<ReleaseTag>,
        outcome: CheckOutcome,
    },
    UpdateDownload {
        version: ReleaseTag,
        bytes: u32,
        checksum_ok: bool,
        result: UpdateResult,
    },
    UpdateApply {
        from: Option<ReleaseTag>,
        to: ReleaseTag,
        method: OperationalApplyMethod,
        active_prompts: u16,
        result: UpdateResult,
    },
    StreamReconnect {
        reason: StreamReason,
        attempt: u32,
        backoff_ms: u32,
    },
}

impl Record {
    fn keep(&self) -> bool {
        match self {
            Self::Trigger {
                event_id, outcome, ..
            } if !outcome.failed() => event_id.as_bytes()[15] < 16,
            _ => true,
        }
    }

    fn failure(&self) -> bool {
        match self {
            Self::Trigger { outcome, .. } => outcome.failed(),
            _ => true,
        }
    }
}

pub(crate) fn bounded_millis(value: i64) -> u32 {
    u32::try_from(value.clamp(0, 86_400_000)).unwrap_or_default()
}

pub(crate) struct OperationalTraceId(TraceId);

impl Serialize for OperationalTraceId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

pub(crate) fn trace_id(span: &tracing::Span) -> Option<OperationalTraceId> {
    let context = span.context();
    let span = context.span();
    let context = span.span_context();
    context
        .is_valid()
        .then(|| OperationalTraceId(context.trace_id()))
}

#[derive(Serialize)]
struct Entry {
    time_unix_ms: u64,
    #[serde(flatten)]
    record: Record,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum OperatingSystem {
    Linux,
    Macos,
    Windows,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Architecture {
    X86_64,
    Aarch64,
}

#[derive(Clone, Copy)]
struct Platform {
    os: OperatingSystem,
    arch: Architecture,
}

impl Platform {
    fn current() -> Option<Self> {
        let os = match std::env::consts::OS {
            "linux" => OperatingSystem::Linux,
            "macos" => OperatingSystem::Macos,
            "windows" => OperatingSystem::Windows,
            _ => return None,
        };
        let arch = match std::env::consts::ARCH {
            "x86_64" => Architecture::X86_64,
            "aarch64" => Architecture::Aarch64,
            _ => return None,
        };
        Some(Self { os, arch })
    }
}

#[derive(Serialize)]
struct Batch<'a> {
    version: BuildVersion,
    os: OperatingSystem,
    arch: Architecture,
    records: &'a [Entry],
}

#[derive(Clone, Default)]
pub(crate) struct OperationalLogs(Option<Senders>);

#[derive(Clone)]
struct Senders {
    failures: mpsc::Sender<Entry>,
    successes: mpsc::Sender<Entry>,
    drops: Arc<AtomicU64>,
    _task: Option<Arc<AbortOnDropHandle<()>>>,
    last_time_ms: Arc<AtomicU64>,
    harness_id: Option<harness_id::HarnessId>,
    flushes: mpsc::Sender<oneshot::Sender<()>>,
}

impl OperationalLogs {
    pub fn start(api: &MacroApi, credentials: &HarnessCredentials) -> Self {
        Self::start_with_endpoint(
            MacrodOperationalLogsUrl::new()
                .as_ref()
                .and_then(|value| value.value()),
            api,
            credentials,
        )
    }

    fn start_with_endpoint(
        endpoint: Option<&str>,
        api: &MacroApi,
        credentials: &HarnessCredentials,
    ) -> Self {
        let Some(endpoint) = endpoint else {
            return Self::default();
        };
        let Ok(endpoint) = reqwest::Url::parse(endpoint) else {
            tracing::warn!("invalid macrod operational logs URL");
            return Self::default();
        };
        let local = endpoint
            .host_str()
            .is_some_and(|host| matches!(host, "localhost" | "127.0.0.1" | "[::1]"));
        if !(endpoint.scheme() == "https" || (local && endpoint.scheme() == "http"))
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
        {
            tracing::warn!("invalid macrod operational logs intake");
            return Self::default();
        }
        let Some(platform) = Platform::current() else {
            return Self::default();
        };
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build();
        let Ok(client) = client else {
            tracing::warn!("could not initialize macrod operational logs client");
            return Self::default();
        };
        let (mut senders, receiver) = Self::channel();
        senders.harness_id = Some(credentials.harness_id);
        let assertion_url = format!(
            "{}/runtime/telemetry-assertion",
            api.api_url.trim_end_matches('/')
        );
        let delivery = Delivery {
            client,
            endpoint,
            assertion_url,
            harness_token: zeroize::Zeroizing::new(credentials.token.clone()),
            assertion: None,
            auth_rejections: 0,
        };
        let task = tokio::spawn(receiver.run(delivery, platform));
        senders._task = Some(Arc::new(AbortOnDropHandle::new(task)));
        Self(Some(senders))
    }

    fn channel() -> (Senders, Receiver) {
        let (failures, failed_records) = mpsc::channel(FAILURE_CAPACITY);
        let (successes, successful_records) = mpsc::channel(SUCCESS_CAPACITY);
        let (flushes, flush_requests) = mpsc::channel(1);
        let drops = Arc::new(AtomicU64::new(0));
        (
            Senders {
                failures,
                successes,
                drops: drops.clone(),
                _task: None,
                last_time_ms: Arc::new(AtomicU64::new(0)),
                harness_id: None,
                flushes,
            },
            Receiver {
                failures: failed_records,
                successes: successful_records,
                drops,
                flush_requests,
            },
        )
    }

    #[cfg(test)]
    pub(crate) fn capture() -> (Self, impl FnMut() -> Option<serde_json::Value>) {
        let (mut senders, mut receiver) = Self::channel();
        senders.harness_id = Some(harness_id::HarnessId::TEST_A);
        (Self(Some(senders)), move || {
            receiver
                .failures
                .try_recv()
                .or_else(|_| receiver.successes.try_recv())
                .ok()
                .and_then(|entry| serde_json::to_value(entry).ok())
        })
    }

    pub fn harness_id(&self) -> Option<harness_id::HarnessId> {
        self.0.as_ref()?.harness_id
    }

    /// Best-effort drain at a process transition. Request and trigger handling
    /// never call this. A deadline leaves a failed intake in the background.
    pub async fn flush(&self) {
        let Some(senders) = &self.0 else { return };
        let (reply, done) = oneshot::channel();
        let _ = tokio::time::timeout(Duration::from_secs(2), async {
            if senders.flushes.send(reply).await.is_ok() {
                let _ = done.await;
            }
        })
        .await;
    }

    pub fn enabled(&self) -> bool {
        self.0.is_some()
    }

    pub fn record(&self, mut record: Record) {
        let Some(senders) = &self.0 else {
            return;
        };
        if let Record::Trigger { details, .. } = &mut record {
            details.session_id = details.session_id.filter(|id| !id.as_uuid().is_nil());
        }
        if !record.keep() {
            return;
        }
        let sender = if record.failure() {
            &senders.failures
        } else {
            &senders.successes
        };
        let Ok(slot) = sender.try_reserve() else {
            senders.drops.fetch_add(1, Ordering::Relaxed);
            return;
        };
        let time_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| {
                u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
            });
        let time_unix_ms = next_timestamp(&senders.last_time_ms, time_unix_ms);
        slot.send(Entry {
            time_unix_ms,
            record,
        });
    }
}

// Keep related records ordered within one millisecond, but reset after a wall
// clock rollback so the Worker does not reject the new records as future-dated.
fn next_timestamp(last: &AtomicU64, now: u64) -> u64 {
    let mut previous = last.load(Ordering::Relaxed);
    loop {
        let next = if previous.saturating_sub(now) <= 1_000 {
            now.max(previous.saturating_add(1))
        } else {
            now
        };
        match last.compare_exchange_weak(previous, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return next,
            Err(current) => previous = current,
        }
    }
}

struct Receiver {
    failures: mpsc::Receiver<Entry>,
    successes: mpsc::Receiver<Entry>,
    drops: Arc<AtomicU64>,
    flush_requests: mpsc::Receiver<oneshot::Sender<()>>,
}

impl Receiver {
    fn fill(&mut self, pending: &mut Vec<Entry>) {
        // Once a POST was attempted, retries keep its body unchanged.
        if !pending.is_empty() {
            return;
        }
        while pending.len() < BATCH_SIZE {
            match self
                .failures
                .try_recv()
                .or_else(|_| self.successes.try_recv())
            {
                Ok(entry) => pending.push(entry),
                Err(_) => break,
            }
        }
    }

    async fn run(mut self, mut delivery: Delivery, platform: Platform) {
        let mut reports = tokio::time::interval(DROP_REPORT_INTERVAL);
        reports.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut pending = Vec::with_capacity(BATCH_SIZE);
        let mut delays = RetryDelays::new(SEND_INTERVAL, Duration::from_secs(24));
        let mut delay = SEND_INTERVAL;
        let mut total_reported = 0;
        let mut flush = None::<oneshot::Sender<()>>;

        loop {
            if flush.as_ref().is_some_and(oneshot::Sender::is_closed) {
                flush = None;
                delay = delay.max(SEND_INTERVAL);
            }
            let send_at = tokio::time::sleep(delay);
            tokio::pin!(send_at);
            loop {
                let can_replace_flush = flush.as_ref().is_none_or(oneshot::Sender::is_closed);
                tokio::select! {
                    () = &mut send_at => break,
                    Some(request) = self.flush_requests.recv(), if can_replace_flush => {
                        if !request.is_closed() {
                            flush = Some(request);
                            break;
                        }
                    },
                    () = async {
                        if let Some(reply) = &mut flush {
                            reply.closed().await;
                        }
                    }, if !can_replace_flush => {
                        // A select guard is evaluated when the wait starts.
                        // Wake when the caller times out so a new flush can interrupt backoff.
                        flush = None;
                    },
                    _ = reports.tick() => {
                        let dropped_total = self.drops.load(Ordering::Relaxed);
                        if dropped_total != total_reported {
                            tracing::warn!(
                                dropped = dropped_total - total_reported,
                                dropped_total,
                                "macrod operational logs dropped"
                            );
                            total_reported = dropped_total;
                            reports.reset();
                        }
                    }
                }
            }
            if pending.is_empty() && self.failures.is_empty() && self.successes.is_empty() {
                if let Some(reply) = flush.take() {
                    let _ = reply.send(());
                }
                if self.failures.is_closed() && self.successes.is_closed() {
                    return;
                }
                continue;
            }

            // Leave both queues intact during an issuer outage so a failure
            // arriving in backoff can lead the first batch once auth recovers.
            let assertion = delivery.prepare_assertion().await;
            if assertion != Err(DeliveryOutcome::Retry) {
                self.fill(&mut pending);
            }
            let outcome = match assertion {
                Ok(()) => {
                    delivery
                        .send(&Batch {
                            version: BuildVersion::running(),
                            os: platform.os,
                            arch: platform.arch,
                            records: &pending,
                        })
                        .await
                }
                Err(outcome) => outcome,
            };
            if outcome == DeliveryOutcome::Retry {
                delay = delays.next_delay().max(SEND_INTERVAL);
                continue;
            }
            if outcome == DeliveryOutcome::Rejected {
                self.drops
                    .fetch_add(pending.len() as u64, Ordering::Relaxed);
            }
            pending.clear();
            delays.reset();
            if self.failures.is_empty()
                && self.successes.is_empty()
                && let Some(reply) = flush.take()
            {
                let _ = reply.send(());
            }
            delay = if flush.is_some() {
                Duration::ZERO
            } else {
                SEND_INTERVAL
            };
        }
    }
}

struct Delivery {
    client: reqwest::Client,
    endpoint: reqwest::Url,
    assertion_url: String,
    harness_token: zeroize::Zeroizing<String>,
    assertion: Option<CachedAssertion>,
    auth_rejections: u8,
}

struct CachedAssertion {
    token: zeroize::Zeroizing<String>,
    refresh_at: tokio::time::Instant,
    wall_refresh_at: SystemTime,
}

#[derive(serde::Deserialize)]
struct Assertion {
    token: zeroize::Zeroizing<String>,
    expires_in: u64,
}

#[derive(Debug, PartialEq, Eq)]
enum DeliveryOutcome {
    Accepted,
    Rejected,
    Retry,
}

impl Delivery {
    fn rejected_auth(&mut self) -> DeliveryOutcome {
        self.assertion = None;
        self.auth_rejections += 1;
        if self.auth_rejections == MAX_AUTH_REJECTIONS {
            self.auth_rejections = 0;
            DeliveryOutcome::Rejected
        } else {
            DeliveryOutcome::Retry
        }
    }

    async fn prepare_assertion(&mut self) -> Result<(), DeliveryOutcome> {
        let now = tokio::time::Instant::now();
        let wall_now = SystemTime::now();
        if self
            .assertion
            .as_ref()
            .is_some_and(|cached| now < cached.refresh_at && wall_now < cached.wall_refresh_at)
        {
            return Ok(());
        }
        let mut token = reqwest::header::HeaderValue::from_str(self.harness_token.as_str())
            .map_err(|_| DeliveryOutcome::Rejected)?;
        token.set_sensitive(true);
        let response = self
            .client
            .post(&self.assertion_url)
            .header(crate::config::HARNESS_TOKEN_HEADER, token)
            .send()
            .await
            .map_err(|_| DeliveryOutcome::Retry)?;
        match response.status().as_u16() {
            401 | 403 => return Err(self.rejected_auth()),
            200..=299 => {}
            _ => return Err(DeliveryOutcome::Retry),
        }
        let Assertion { token, expires_in } =
            response.json().await.map_err(|_| DeliveryOutcome::Retry)?;
        if !(30..=900).contains(&expires_in) || token.is_empty() {
            return Err(DeliveryOutcome::Retry);
        }
        let refresh_after = Duration::from_secs(expires_in - 30);
        self.assertion = Some(CachedAssertion {
            token,
            refresh_at: now + refresh_after,
            wall_refresh_at: wall_now + refresh_after,
        });
        Ok(())
    }

    async fn send(&mut self, batch: &Batch<'_>) -> DeliveryOutcome {
        let Some(assertion) = &self.assertion else {
            return DeliveryOutcome::Retry;
        };
        let Ok(response) = self
            .client
            .post(self.endpoint.clone())
            .json(batch)
            .bearer_auth(assertion.token.as_str())
            .send()
            .await
        else {
            return DeliveryOutcome::Retry;
        };
        let status = response.status().as_u16();
        if matches!(status, 401 | 403) {
            return self.rejected_auth();
        }
        self.auth_rejections = 0;
        match status {
            200..=299 => DeliveryOutcome::Accepted,
            408 | 429 | 500..=599 => DeliveryOutcome::Retry,
            _ => DeliveryOutcome::Rejected,
        }
    }
}
