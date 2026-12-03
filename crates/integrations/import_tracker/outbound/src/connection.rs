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
    /// account. Macro Connect names none.
    pub fn can_revalidate(&self) -> bool {
        self.handle.has_credential_identity()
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
                Err(error) if attempt == 4 => {
                    return Err(TrackerError::Transport(
                        rootcause::Report::new(error).into_dynamic(),
                    ));
                }
                Err(_) => {
                    self.pacer.hold(Duration::from_secs(1 << attempt)).await;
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
            if response.status == StatusCode::TOO_MANY_REQUESTS
                || response.status.is_server_error()
                || graphql_limited
            {
                if attempt == 4 && response.status == StatusCode::TOO_MANY_REQUESTS {
                    // Out of retries: the window still applies to every other
                    // request on this account, with the same fallback.
                    self.pacer
                        .hold(
                            response
                                .retry_after()
                                .or_else(|| self.limits.reset(&response.headers))
                                .unwrap_or(Duration::from_secs(1 << attempt)),
                        )
                        .await;
                }
                if attempt < 4 {
                    // Never immediately retry a rate error, including
                    // Linear's 200 rate error.
                    self.pacer
                        .hold(
                            response
                                .retry_after()
                                .or_else(|| self.limits.reset(&response.headers))
                                .unwrap_or(Duration::from_secs(1 << attempt)),
                        )
                        .await;
                    continue;
                }
            } else if response.status.is_success() {
                if let Some(reset) = self.limits.exhausted(&response.headers) {
                    self.pacer.hold(reset).await;
                }
                return serde_json::from_str(&response.body)
                    .map_err(|_| TrackerError::Decode("a response that is not JSON"));
            }
            if matches!(
                response.status,
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
            ) {
                return Err(TrackerError::Forbidden {
                    status: response.status.as_u16(),
                    // Classified here so no caller ever holds the provider's
                    // text, which can name people or projects.
                    reason: (self.forbidden)(&response.body),
                });
            }
            return Err(TrackerError::Upstream {
                status: response.status.as_u16(),
                reason: graphql_reason(&value),
            });
        }
        Err(TrackerError::Decode("request retry budget exhausted"))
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
