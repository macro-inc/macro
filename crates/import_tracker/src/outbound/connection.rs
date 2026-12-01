//! Shared pacing and retry transport for fixed provider reads through a
//! user's connected app.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use connectors::{ApiConnectionsService, ApiHandle, ApiRequest, ConnectorId, ConnectorsError};
use http::{HeaderMap, Method, StatusCode};
use macro_user_id::user_id::MacroUserIdStr;
use tokio::time::Instant;

use crate::domain::model::{ForbiddenReason, TrackerError};

/// One account's request budget, retained across clients and retry delays.
#[derive(Debug)]
pub struct RequestPacer {
    next: tokio::sync::Mutex<Instant>,
    interval: Duration,
}

impl RequestPacer {
    /// Space requests by `interval`.
    pub fn new(interval: Duration) -> Self {
        Self {
            next: tokio::sync::Mutex::new(Instant::now()),
            interval,
        }
    }

    /// Wait while holding the scheduling lock so a rate-limit hold affects
    /// requests already queued, too.
    pub async fn wait(&self) {
        let mut next = self.next.lock().await;
        tokio::time::sleep_until(*next).await;
        *next = Instant::now() + self.interval;
    }

    /// Delay every request on this account.
    pub async fn hold(&self, delay: Duration) {
        let mut next = self.next.lock().await;
        *next = (*next).max(Instant::now() + delay);
    }
}

/// How a provider's answers are handled beyond the shared retries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Provider {
    /// Keep a bounded upstream explanation; exponential holds.
    Default,
    /// Google: keep none of Google's text (it names files and ids) and add
    /// jitter to the exponential holds, as Google's backoff guide asks.
    Google,
}

/// Opens a user's API access to one app and shares one request budget per
/// user and app across every client.
pub struct Connections<S> {
    service: Arc<S>,
    pacers: Mutex<HashMap<MacroUserIdStr<'static>, Arc<RequestPacer>>>,
    app: &'static str,
    interval: Duration,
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
            provider: Provider::Default,
        }
    }

    /// [`new`](Self::new) for a Google API: no provider text is kept in any
    /// error, and holds without `Retry-After` are jittered.
    pub fn google(service: Arc<S>, app: &'static str, interval: Duration) -> Self {
        Self {
            provider: Provider::Google,
            ..Self::new(service, app, interval)
        }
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
            .or_insert_with(|| Arc::new(RequestPacer::new(self.interval)))
            .clone();
        Ok(Session {
            service: self.service.clone(),
            handle,
            pacer,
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
    provider: Provider,
}

impl<S: ApiConnectionsService> Session<S> {
    /// Send a fixed provider read, retrying transient and rate-limit failures.
    #[tracing::instrument(skip_all, fields(attempts, status), err)]
    pub async fn read(
        &self,
        method: Method,
        url: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<serde_json::Value, TrackerError> {
        for attempt in 0..ATTEMPTS {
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
            let response = match self.answered(response, attempt).await? {
                Some(response) => response,
                None => continue,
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
                if attempt < ATTEMPTS - 1 {
                    self.pacer
                        .hold(retry_delay(&response.headers, attempt, self.provider))
                        .await;
                    continue;
                }
            } else if response.status.is_success() {
                return serde_json::from_str(&response.body).map_err(|error| {
                    TrackerError::Decode(match self.provider {
                        Provider::Default => error.to_string(),
                        // serde quotes the input it could not read.
                        Provider::Google => "the response is not the expected JSON".into(),
                    })
                });
            }
            return Err(refusal(
                response.status,
                response.body.as_bytes(),
                self.provider,
            ));
        }
        Err(TrackerError::Decode(
            "request retry budget exhausted".into(),
        ))
    }

    /// Download a fixed provider resource (a file's contents or an export)
    /// byte for byte, with the same pacing and retries as [`read`](Self::read).
    /// `accept` is the media type asked for. A body longer than `limit` bytes is
    /// not read to the end: the download is [`Download::over_limit`].
    #[tracing::instrument(skip_all, fields(attempts, status, bytes), err)]
    pub async fn read_bytes(
        &self,
        url: &str,
        accept: &'static str,
        limit: u64,
    ) -> Result<Download, TrackerError> {
        for attempt in 0..ATTEMPTS {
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
            let response = match self.answered(response, attempt).await? {
                Some(response) => response,
                None => continue,
            };
            tracing::Span::current().record("status", response.status.as_u16());
            if response.status.is_success() && response.over_limit {
                return Ok(Download {
                    bytes: Vec::new(),
                    over_limit: true,
                });
            }
            if rate_limited(response.status, &response.body, self.provider) {
                if attempt < ATTEMPTS - 1 {
                    self.pacer
                        .hold(retry_delay(&response.headers, attempt, self.provider))
                        .await;
                    continue;
                }
            } else if response.status.is_success() {
                tracing::Span::current().record("bytes", response.body.len());
                return Ok(Download {
                    bytes: response.body,
                    over_limit: false,
                });
            }
            return Err(refusal(response.status, &response.body, self.provider));
        }
        Err(TrackerError::Decode(
            "request retry budget exhausted".into(),
        ))
    }

    /// The call's response, or `None` after holding the account for a
    /// transport failure worth retrying. A grant that stopped working is not
    /// retried: the user must connect again.
    async fn answered<Response>(
        &self,
        response: Result<Response, ConnectorsError>,
        attempt: u32,
    ) -> Result<Option<Response>, TrackerError> {
        match response {
            Ok(response) => Ok(Some(response)),
            Err(ConnectorsError::NeedsReauth(_)) => Err(TrackerError::NotConnected),
            Err(error) if attempt == ATTEMPTS - 1 => Err(TrackerError::Transport(
                rootcause::Report::new(error).into_dynamic(),
            )),
            Err(_) => {
                self.pacer.hold(backoff(attempt, self.provider)).await;
                Ok(None)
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

/// Requests per read before giving up.
const ATTEMPTS: u32 = 5;

/// Whether an answer asks the caller to slow down: 429, a 5xx, or a 403
/// rate limit (Drive answers `userRateLimitExceeded` and `rateLimitExceeded`
/// with 403 as well as 429). Google's are read from its structured reasons;
/// a daily project quota (`dailyLimitExceeded`) is not retried.
fn rate_limited(status: StatusCode, body: &[u8], provider: Provider) -> bool {
    status == StatusCode::TOO_MANY_REQUESTS
        || status.is_server_error()
        || (status == StatusCode::FORBIDDEN
            && match provider {
                Provider::Default => {
                    contains(body, b"\"userRateLimitExceeded\"")
                        || contains(body, b"\"rateLimitExceeded\"")
                }
                Provider::Google => GoogleFacts::read(body).reasons.iter().any(|reason| {
                    matches!(
                        reason,
                        GoogleReason::UserRateLimit | GoogleReason::RateLimit
                    )
                }),
            })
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

/// How long to hold the account before retrying: `Retry-After`, else the
/// latest Linear reset, else exponential (jittered by up to a second for
/// Google).
fn retry_delay(headers: &HeaderMap, attempt: u32, provider: Provider) -> Duration {
    let retry_after = headers
        .get(http::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse().ok())
        .map(Duration::from_secs);
    // Linear returns millisecond epoch resets for both request and
    // complexity budgets; never immediately retry a 200 rate error.
    let reset = ["x-ratelimit-requests-reset", "x-ratelimit-complexity-reset"]
        .iter()
        .filter_map(|header| headers.get(*header)?.to_str().ok()?.parse::<u64>().ok())
        .filter_map(|millis| {
            std::time::UNIX_EPOCH
                .checked_add(Duration::from_millis(millis))?
                .duration_since(std::time::SystemTime::now())
                .ok()
        })
        .max();
    retry_after
        .or(reset)
        .unwrap_or_else(|| backoff(attempt, provider))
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

/// The error for a final non-success answer. The provider's text is kept
/// only for an upstream failure, bounded, and never for Google, whose
/// structured reasons are read instead; refusals are classified here so no
/// caller ever holds text that can name people or projects.
fn refusal(status: StatusCode, body: &[u8], provider: Provider) -> TrackerError {
    match provider {
        Provider::Default => default_refusal(status, body),
        Provider::Google => google_refusal(status, body),
    }
}

fn default_refusal(status: StatusCode, body: &[u8]) -> TrackerError {
    if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
        return TrackerError::Forbidden {
            status: status.as_u16(),
            // HubSpot says MISSING_SCOPES.
            reason: if rate_limited(status, body, Provider::Default) {
                // Still limited after every retry.
                ForbiddenReason::RateLimited
            } else if contains(body, b"MISSING_SCOPES")
                || contains(body, b"ACCESS_TOKEN_SCOPE_INSUFFICIENT")
                || contains(body, b"\"insufficientPermissions\"")
            {
                ForbiddenReason::MissingScopes
            } else if contains(body, b"\"exportSizeLimitExceeded\"") {
                ForbiddenReason::TooLarge
            } else {
                ForbiddenReason::Other
            },
        };
    }
    TrackerError::Upstream {
        status: status.as_u16(),
        message: String::from_utf8_lossy(body).chars().take(500).collect(),
    }
}

fn google_refusal(status: StatusCode, body: &[u8]) -> TrackerError {
    let facts = GoogleFacts::read(body);
    let has = |wanted: &[GoogleReason]| facts.reasons.iter().any(|reason| wanted.contains(reason));
    if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
        return TrackerError::Forbidden {
            status: status.as_u16(),
            reason: if has(&[GoogleReason::DailyLimit]) {
                ForbiddenReason::ProjectQuota
            } else if has(&[GoogleReason::UserRateLimit, GoogleReason::RateLimit]) {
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
            },
        };
    }
    if status == StatusCode::BAD_REQUEST && (facts.invalid || facts.page_token == Some(true)) {
        return TrackerError::InvalidValue {
            status: status.as_u16(),
            page_token: facts.page_token,
        };
    }
    TrackerError::Upstream {
        status: status.as_u16(),
        message: String::new(),
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[cfg(test)]
mod test;
