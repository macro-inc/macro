//! Shared pacing and retry transport for fixed provider reads through a
//! user's connected app.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use http::{HeaderMap, Method, StatusCode};
use macro_user_id::user_id::MacroUserIdStr;
use tokio::time::Instant;
use {
    connectors_core::models::ApiHandle, connectors_core::models::ApiRequest,
    connectors_core::models::ConnectorId, connectors_core::models::ConnectorsError,
    connectors_core::service::ApiConnectionsService,
};

use import_tracker_core::model::{ForbiddenReason, TrackerError, UpstreamReason};

/// The longest a provider's rate-limit answer may hold an account unless
/// the provider says otherwise: Linear's request and complexity windows
/// last an hour.
pub const DEFAULT_MAX_HOLD: Duration = Duration::from_secs(60 * 60);

/// One account's request budget, retained across clients and retry delays.
#[derive(Debug)]
pub struct RequestPacer {
    next: tokio::sync::Mutex<Instant>,
    interval: Duration,
    max_hold: Duration,
}

impl RequestPacer {
    /// Space requests by `interval`, and let a rate-limit answer hold the
    /// account for at most `max_hold`.
    pub fn new(interval: Duration, max_hold: Duration) -> Self {
        Self {
            next: tokio::sync::Mutex::new(Instant::now()),
            interval,
            max_hold,
        }
    }

    /// Wait for this account's next slot and take it. A waiter sleeps
    /// without the lock and checks the slot again when it wakes, so a
    /// rate-limit hold installed while it slept (by another request's
    /// answer) delays it too, and of waiters woken together only one takes
    /// the slot.
    pub async fn wait(&self) {
        loop {
            let slot = *self.next.lock().await;
            tokio::time::sleep_until(slot).await;
            let mut next = self.next.lock().await;
            let now = Instant::now();
            if *next <= now {
                *next = now + self.interval;
                return;
            }
        }
    }

    /// Delay every request on this account, for at most its `max_hold`:
    /// the delay comes from a provider's headers and is not trusted.
    pub async fn hold(&self, delay: Duration) {
        let mut next = self.next.lock().await;
        *next = (*next).max(Instant::now() + delay.min(self.max_hold));
    }
}

/// How a provider reports when its rate-limit window resets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateLimitHeaders {
    /// Linear's millisecond epoch resets for its request and complexity
    /// budgets (`X-RateLimit-Requests-Reset`, `X-RateLimit-Complexity-Reset`),
    /// read on a rate-limited answer.
    LinearMillis,
    /// `X-RateLimit-Remaining` and a Unix-seconds `X-RateLimit-Reset`
    /// (ClickUp). Read on every answer: a window with nothing remaining holds
    /// the account until it resets, before the next request is refused.
    UnixSeconds,
    /// No reset headers: only `Retry-After`, then the backoff (Asana).
    RetryAfterOnly,
}

impl RateLimitHeaders {
    /// How long to wait for the window in `headers` to reset, if it says.
    fn reset(self, headers: &HeaderMap) -> Option<Duration> {
        let header = |name: &str| headers.get(name)?.to_str().ok()?.parse::<u64>().ok();
        let until = |reset: Duration| {
            std::time::UNIX_EPOCH
                .checked_add(reset)?
                .duration_since(std::time::SystemTime::now())
                .ok()
        };
        match self {
            Self::LinearMillis => ["x-ratelimit-requests-reset", "x-ratelimit-complexity-reset"]
                .iter()
                .filter_map(|name| header(name))
                .filter_map(|millis| until(Duration::from_millis(millis)))
                .max(),
            Self::UnixSeconds => {
                header("x-ratelimit-reset").and_then(|seconds| until(Duration::from_secs(seconds)))
            }
            Self::RetryAfterOnly => None,
        }
    }

    /// How long to hold a successful answer's account: until the window
    /// resets when it has no requests left.
    fn exhausted(self, headers: &HeaderMap) -> Option<Duration> {
        match self {
            Self::LinearMillis | Self::RetryAfterOnly => None,
            Self::UnixSeconds => {
                let remaining = headers
                    .get("x-ratelimit-remaining")?
                    .to_str()
                    .ok()?
                    .parse::<u64>()
                    .ok()?;
                if remaining == 0 {
                    self.reset(headers)
                } else {
                    None
                }
            }
        }
    }
}

/// Why a provider refused a read, from the refusal's body. The body itself
/// is never kept.
pub type ForbiddenClassifier = fn(&str) -> ForbiddenReason;

/// HubSpot's missing-scope refusal; anything else is [`ForbiddenReason::Other`].
fn missing_scopes(body: &str) -> ForbiddenReason {
    if body.contains("MISSING_SCOPES") {
        ForbiddenReason::MissingScopes
    } else {
        ForbiddenReason::Other
    }
}

/// How a provider's answers are handled beyond the shared retries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Provider {
    /// Retry 429 and 5xx; keep a bounded upstream explanation for
    /// classifying; exponential holds.
    Default,
    /// Google: also retry its 403 rate limits, classify refusals from its
    /// structured reasons and keep none of its text (it names files and
    /// ids), and jitter the exponential holds as Google's backoff guide asks.
    Google,
}

/// Opens a user's API access to one app and shares one request budget per
/// user and app across every client.
pub struct Connections<S> {
    service: Arc<S>,
    pacers: Mutex<HashMap<MacroUserIdStr<'static>, Arc<RequestPacer>>>,
    app: &'static str,
    interval: Duration,
    max_hold: Duration,
    limits: RateLimitHeaders,
    forbidden: ForbiddenClassifier,
    provider: Provider,
}

impl<S: ApiConnectionsService> Connections<S> {
    /// Configure one app's connection lookup and request budget. `app` is
    /// the app's catalog slug, e.g. `linear`.
    pub fn new(service: Arc<S>, app: &'static str, interval: Duration) -> Self {
        Self {
            service,
            pacers: Mutex::new(HashMap::new()),
            app,
            interval,
            max_hold: DEFAULT_MAX_HOLD,
            limits: RateLimitHeaders::LinearMillis,
            forbidden: missing_scopes,
            provider: Provider::Default,
        }
    }

    /// [`new`](Self::new) for a Google API: Google's structured reasons
    /// classify its refusals, its 403 rate limits are retried, none of its
    /// text is kept in an error, and holds without `Retry-After` are
    /// jittered.
    pub fn google(service: Arc<S>, app: &'static str, interval: Duration) -> Self {
        Self {
            forbidden: google_forbidden,
            provider: Provider::Google,
            ..Self::new(service, app, interval)
        }
    }

    /// Read the provider's rate-limit window from `limits` instead of
    /// Linear's headers.
    pub fn with_rate_limit_headers(mut self, limits: RateLimitHeaders) -> Self {
        self.limits = limits;
        self
    }

    /// Let a rate-limit answer hold an account for at most `max_hold`, the
    /// provider's longest documented window.
    pub fn with_max_hold(mut self, max_hold: Duration) -> Self {
        self.max_hold = max_hold;
        self
    }

    /// Classify the provider's 401/403 bodies with `forbidden`.
    pub fn with_forbidden_classifier(mut self, forbidden: ForbiddenClassifier) -> Self {
        self.forbidden = forbidden;
        self
    }

    /// Open the user's API access to the app. A user whose connection gives
    /// no API access (or who has none) is not connected.
    pub async fn open(&self, user: &MacroUserIdStr<'static>) -> Result<Session<S>, TrackerError> {
        let app = ConnectorId::parse(self.app).map_err(|error| {
            TrackerError::Transport(rootcause::Report::new(error).into_dynamic())
        })?;
        let handle = self
            .service
            .connection(user, &app)
            .await
            .map_err(|error| TrackerError::Transport(rootcause::Report::new(error).into_dynamic()))?
            .ok_or(TrackerError::NotConnected)?;
        let pacer = self
            .pacers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(user.clone())
            .or_insert_with(|| Arc::new(RequestPacer::new(self.interval, self.max_hold)))
            .clone();
        Ok(Session {
            service: self.service.clone(),
            handle,
            pacer,
            limits: self.limits,
            forbidden: self.forbidden,
            provider: self.provider,
        })
    }
}

/// A provider request through one user's connection. Provider clients keep
/// this private and expose only a closed enum of read requests.
pub struct Session<S> {
    service: Arc<S>,
    handle: ApiHandle,
    /// Shared account budget, including GraphQL complexity exhaustion.
    pub pacer: Arc<RequestPacer>,
    limits: RateLimitHeaders,
    forbidden: ForbiddenClassifier,
    provider: Provider,
}

impl<S: ApiConnectionsService> Session<S> {
    /// Whether `other` (a later resolution of the same user's app) still
    /// reads through this session's vendor credential: a client checks it
    /// after a long read before handing what it read on.
    pub fn uses_same_credential(&self, other: &Session<S>) -> bool {
        self.handle.uses_same_credential(&other.handle)
    }

    /// Whether the source names this session's vendor credential, so
    /// [`Self::still_current`] can tell an unchanged connection from another
    /// account.
    pub fn can_revalidate(&self) -> bool {
        self.handle.has_credential_identity()
    }

    /// Whether this session's connection downloads file contents byte for
    /// byte ([`Self::read_bytes`]).
    pub fn downloads_bytes(&self) -> bool {
        self.handle.downloads_bytes()
    }

    /// Resolve the user's connection to the app again and say whether it
    /// still reads through this session's credential: `NotConnected` when it
    /// is gone or turned off, `Ok(false)` when it is another account.
    pub async fn still_current(&self) -> Result<bool, TrackerError> {
        let current = self
            .service
            .connection(self.handle.user(), self.handle.app())
            .await
            .map_err(|error| TrackerError::Transport(rootcause::Report::new(error).into_dynamic()))?
            .ok_or(TrackerError::NotConnected)?;
        Ok(self.handle.uses_same_credential(&current))
    }

    /// Send a fixed provider read, retrying transient and rate-limit failures.
    #[tracing::instrument(skip_all, fields(attempts, status), err)]
    pub async fn read(
        &self,
        method: Method,
        url: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<serde_json::Value, TrackerError> {
        for attempt in 0..5_u32 {
            self.pacer.wait().await;
            let response = self
                .service
                .call(
                    &self.handle,
                    ApiRequest {
                        method: method.clone(),
                        url: url.to_owned(),
                        headers: HeaderMap::from_iter([
                            (
                                http::header::CONTENT_TYPE,
                                http::HeaderValue::from_static("application/json"),
                            ),
                            (
                                http::header::ACCEPT,
                                http::HeaderValue::from_static("application/json"),
                            ),
                        ]),
                        body: body.cloned(),
                    },
                )
                .await;
            tracing::Span::current().record("attempts", attempt + 1);
            let response = match response {
                Ok(response) => response,
                // A grant that stopped working is not retried: the user must
                // connect again.
                Err(ConnectorsError::NeedsReauth(_)) => return Err(TrackerError::NotConnected),
                // The grant lacks a scope the read needs: not retried either.
                Err(ConnectorsError::MissingScope { .. }) => {
                    return Err(TrackerError::Forbidden {
                        status: http::StatusCode::FORBIDDEN.as_u16(),
                        reason: ForbiddenReason::MissingScopes,
                    });
                }
                Err(error) if attempt == 4 => {
                    return Err(TrackerError::Transport(
                        rootcause::Report::new(error).into_dynamic(),
                    ));
                }
                Err(_) => {
                    self.pacer.hold(backoff(attempt, self.provider)).await;
                    continue;
                }
            };
            tracing::Span::current().record("status", response.status.as_u16());
            let value: serde_json::Value = serde_json::from_str(&response.body).unwrap_or_default();
            let graphql_limited = value
                .get("errors")
                .and_then(serde_json::Value::as_array)
                .is_some_and(|errors| {
                    errors.iter().any(|error| {
                        error
                            .pointer("/extensions/code")
                            .and_then(serde_json::Value::as_str)
                            == Some("RATELIMITED")
                    })
                });
            if rate_limited(response.status, response.body.as_bytes(), self.provider)
                || graphql_limited
            {
                // Never immediately retry a rate error, including Linear's
                // 200 rate error. Out of retries, a quota's window still
                // applies to every other request on this account, with the
                // same fallback.
                if attempt < 4
                    || graphql_limited
                    || quota_limited(response.status, response.body.as_bytes(), self.provider)
                {
                    self.pacer
                        .hold(
                            response
                                .retry_after()
                                .or_else(|| self.limits.reset(&response.headers))
                                .unwrap_or_else(|| backoff(attempt, self.provider)),
                        )
                        .await;
                }
                if attempt < 4 {
                    continue;
                }
            } else if response.status.is_success() {
                if let Some(reset) = self.limits.exhausted(&response.headers) {
                    self.pacer.hold(reset).await;
                }
                return serde_json::from_str(&response.body)
                    .map_err(|_| TrackerError::Decode("a response that is not JSON"));
            }
            return Err(self.refusal(response.status, response.body.as_bytes()));
        }
        Err(TrackerError::Decode("request retry budget exhausted"))
    }

    /// Download a fixed provider resource (a file's contents or an export)
    /// byte for byte, with the same pacing and retries as [`read`](Self::read).
    /// `accept` is the media type asked for. A body longer than `limit` bytes
    /// is not read to the end: the download is [`Download::over_limit`].
    #[tracing::instrument(skip_all, fields(attempts, status, bytes), err)]
    pub async fn read_bytes(
        &self,
        url: &str,
        accept: &'static str,
        limit: u64,
    ) -> Result<Download, TrackerError> {
        for attempt in 0..5_u32 {
            self.pacer.wait().await;
            let response = self
                .service
                .call_bytes(
                    &self.handle,
                    ApiRequest {
                        method: Method::GET,
                        url: url.to_owned(),
                        headers: HeaderMap::from_iter([(
                            http::header::ACCEPT,
                            http::HeaderValue::from_static(accept),
                        )]),
                        body: None,
                    },
                    limit,
                )
                .await;
            tracing::Span::current().record("attempts", attempt + 1);
            let response = match response {
                Ok(response) => response,
                Err(ConnectorsError::NeedsReauth(_)) => return Err(TrackerError::NotConnected),
                // The grant lacks a scope the read needs: not retried either.
                Err(ConnectorsError::MissingScope { .. }) => {
                    return Err(TrackerError::Forbidden {
                        status: http::StatusCode::FORBIDDEN.as_u16(),
                        reason: ForbiddenReason::MissingScopes,
                    });
                }
                Err(error) if attempt == 4 => {
                    return Err(TrackerError::Transport(
                        rootcause::Report::new(error).into_dynamic(),
                    ));
                }
                Err(_) => {
                    self.pacer.hold(backoff(attempt, self.provider)).await;
                    continue;
                }
            };
            tracing::Span::current().record("status", response.status.as_u16());
            if response.status.is_success() && response.over_limit {
                return Ok(Download {
                    bytes: Vec::new(),
                    over_limit: true,
                });
            }
            if rate_limited(response.status, &response.body, self.provider) {
                // As in `read`: out of retries, a quota's window still holds
                // the account.
                if attempt < 4 || quota_limited(response.status, &response.body, self.provider) {
                    self.pacer
                        .hold(
                            response
                                .retry_after()
                                .or_else(|| self.limits.reset(&response.headers))
                                .unwrap_or_else(|| backoff(attempt, self.provider)),
                        )
                        .await;
                }
                if attempt < 4 {
                    continue;
                }
            } else if response.status.is_success() {
                tracing::Span::current().record("bytes", response.body.len());
                return Ok(Download {
                    bytes: response.body,
                    over_limit: false,
                });
            }
            return Err(self.refusal(response.status, &response.body));
        }
        Err(TrackerError::Decode("request retry budget exhausted"))
    }

    /// The error for a final non-success answer, classified here so no
    /// caller ever holds the provider's text, which can name people or
    /// projects. Google's is read only for its structured reasons.
    fn refusal(&self, status: StatusCode, body: &[u8]) -> TrackerError {
        if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
            return TrackerError::Forbidden {
                status: status.as_u16(),
                reason: (self.forbidden)(&String::from_utf8_lossy(body)),
            };
        }
        match self.provider {
            Provider::Default => TrackerError::Upstream {
                status: status.as_u16(),
                reason: graphql_reason(
                    &serde_json::from_slice(body).unwrap_or(serde_json::Value::Null),
                ),
            },
            Provider::Google => {
                let facts = GoogleFacts::read(body);
                if status == StatusCode::BAD_REQUEST
                    && (facts.invalid || facts.page_token == Some(true))
                {
                    TrackerError::InvalidValue {
                        status: status.as_u16(),
                        page_token: facts.page_token,
                    }
                } else {
                    TrackerError::Upstream {
                        status: status.as_u16(),
                        reason: UpstreamReason::Other,
                    }
                }
            }
        }
    }
}

/// A downloaded resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    /// The body, byte for byte.
    pub bytes: Vec<u8>,
    /// The body was longer than the caller's limit; `bytes` is empty.
    pub over_limit: bool,
}

/// Whether an answer asks the caller to slow down: 429 or a 5xx, and for
/// Google its 403 rate limits (`userRateLimitExceeded`,
/// `rateLimitExceeded`), read from its structured reasons. A daily project
/// quota (`dailyLimitExceeded`) is not retried.
fn rate_limited(status: StatusCode, body: &[u8], provider: Provider) -> bool {
    status == StatusCode::TOO_MANY_REQUESTS
        || status.is_server_error()
        || (provider == Provider::Google
            && status == StatusCode::FORBIDDEN
            && GoogleFacts::read(body).reasons.iter().any(|reason| {
                matches!(
                    reason,
                    GoogleReason::UserRateLimit | GoogleReason::RateLimit
                )
            }))
}

/// Whether a rate-limited answer is a quota (429, Google's 403 rate
/// limits), whose wait binds the account even after the last retry; a 5xx
/// is an outage, not a quota.
fn quota_limited(status: StatusCode, body: &[u8], provider: Provider) -> bool {
    rate_limited(status, body, provider) && !status.is_server_error()
}

/// Exponential backoff, jittered by up to a second for Google as its backoff
/// guide asks.
fn backoff(attempt: u32, provider: Provider) -> Duration {
    let exponential = Duration::from_secs(1 << attempt);
    match provider {
        Provider::Default => exponential,
        Provider::Google => exponential + Duration::from_millis(rand::random_range(0..1000)),
    }
}

/// Google's 401/403 refusals, from their structured reasons only.
fn google_forbidden(body: &str) -> ForbiddenReason {
    let facts = GoogleFacts::read(body.as_bytes());
    let has = |wanted: &[GoogleReason]| facts.reasons.iter().any(|reason| wanted.contains(reason));
    if has(&[GoogleReason::DailyLimit]) {
        ForbiddenReason::ProjectQuota
    } else if has(&[GoogleReason::UserRateLimit, GoogleReason::RateLimit]) {
        // Still limited after every retry.
        ForbiddenReason::RateLimited
    } else if has(&[
        GoogleReason::InsufficientPermissions,
        GoogleReason::ScopeInsufficient,
    ]) {
        ForbiddenReason::MissingScopes
    } else if has(&[GoogleReason::ExportSizeLimit]) {
        ForbiddenReason::TooLarge
    } else {
        ForbiddenReason::Other
    }
}

/// A reason Google gives in `error.errors[].reason` or an `ErrorInfo` detail,
/// among those the importers act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GoogleReason {
    UserRateLimit,
    RateLimit,
    DailyLimit,
    InsufficientPermissions,
    ScopeInsufficient,
    ExportSizeLimit,
}

/// What a Google error envelope says, as known reasons only; the rest of the
/// envelope (messages, which can name files) is dropped.
#[derive(Debug, Default)]
struct GoogleFacts {
    reasons: Vec<GoogleReason>,
    /// A refused request value (`reason: invalid`).
    invalid: bool,
    /// Where Google located an error: `Some(true)` at `pageToken`,
    /// `Some(false)` elsewhere, `None` when it gave no location.
    page_token: Option<bool>,
}

impl GoogleFacts {
    fn read(body: &[u8]) -> Self {
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) else {
            return Self::default();
        };
        let error = &value["error"];
        let mut facts = Self::default();
        let items = error["errors"]
            .as_array()
            .into_iter()
            .chain(error["details"].as_array())
            .flatten();
        for item in items {
            if let Some(location) = item["location"].as_str() {
                facts.page_token = Some(facts.page_token == Some(true) || location == "pageToken");
            }
            if item["reason"].as_str() == Some("invalid") {
                facts.invalid = true;
            }
            let reason = match item["reason"].as_str() {
                Some("userRateLimitExceeded") => GoogleReason::UserRateLimit,
                Some("rateLimitExceeded") => GoogleReason::RateLimit,
                Some("dailyLimitExceeded" | "quotaExceeded") => GoogleReason::DailyLimit,
                Some("insufficientPermissions") => GoogleReason::InsufficientPermissions,
                Some("ACCESS_TOKEN_SCOPE_INSUFFICIENT") => GoogleReason::ScopeInsufficient,
                Some("exportSizeLimitExceeded") => GoogleReason::ExportSizeLimit,
                _ => continue,
            };
            facts.reasons.push(reason);
        }
        facts
    }
}

/// What a GraphQL error envelope says, as a typed category: a field or
/// feature the workspace lacks, or anything else. Only the category leaves
/// here, never the provider's text. Linear answers such errors with a 200 or
/// a 400; both are read the same way.
pub fn graphql_reason(body: &serde_json::Value) -> UpstreamReason {
    let unavailable = body
        .get("errors")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|errors| {
            errors
                .iter()
                .filter_map(|error| error.get("message").and_then(serde_json::Value::as_str))
                .any(|message| {
                    message.contains("Cannot query field")
                        || message.contains("not enabled")
                        || message.contains("permission")
                })
        });
    if unavailable {
        UpstreamReason::FeatureUnavailable
    } else {
        UpstreamReason::Other
    }
}

#[cfg(test)]
mod test;
