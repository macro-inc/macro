//! The connector's own public keys, which sign the events it pushes (SETs),
//! fetched from its `GET /jwks.json` instead of pinned, by the same rules
//! the connector applies to Macro's client keys:
//!
//! - a fetched set is used for its `Cache-Control: max-age`, clamped to
//!   [`KeysOptions::min_ttl`]..[`KeysOptions::max_ttl`], else
//!   [`KeysOptions::default_ttl`] (10 minutes);
//! - an unknown `kid` refetches early, at most once per
//!   [`KeysOptions::refetch_interval`] (a rotation shows at once, a flood of
//!   unknown kids costs one fetch a minute);
//! - a fetch that fails keeps serving the last good set for up to
//!   [`KeysOptions::stale_for`] (24 hours); with no good set at all it fails
//!   closed ([`KeysError::Unavailable`]): the event is refused and the
//!   connector delivers it again;
//! - every fetch: [`KeysOptions::timeout`] (5 s), at most
//!   [`KeysOptions::max_bytes`] (64 KiB), no redirects, `200` only;
//! - only EC P-256 public keys with a `kid` are kept; a set carrying any
//!   private member is refused whole.

use crate::jose::{Jwk, JwkSet};
use headers::{CacheControl, HeaderMapExt as _};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tracing::field::Empty;
use url::Url;

#[cfg(test)]
mod test;

/// JWK members that only a private key has (RFC 7518 §6.2.2, §6.3.2,
/// §6.4.1).
const PRIVATE_MEMBERS: [&str; 8] = ["d", "p", "q", "dp", "dq", "qi", "oth", "k"];

/// How the key set is fetched and kept.
#[derive(Clone, Debug)]
pub struct KeysOptions {
    /// How long a set is used when its answer names no usable `max-age`.
    pub default_ttl: Duration,
    /// The shortest `max-age` honoured.
    pub min_ttl: Duration,
    /// The longest `max-age` honoured.
    pub max_ttl: Duration,
    /// The least time between two fetches an unknown `kid` starts.
    pub refetch_interval: Duration,
    /// How long the last good set is served while fetches fail.
    pub stale_for: Duration,
    /// One fetch, answer read.
    pub timeout: Duration,
    /// The largest answer read.
    pub max_bytes: usize,
}

impl Default for KeysOptions {
    fn default() -> Self {
        KeysOptions {
            default_ttl: Duration::from_secs(10 * 60),
            min_ttl: Duration::from_secs(60),
            max_ttl: Duration::from_secs(60 * 60),
            refetch_interval: Duration::from_secs(60),
            stale_for: Duration::from_secs(24 * 60 * 60),
            timeout: Duration::from_secs(5),
            max_bytes: 64 * 1024,
        }
    }
}

/// Why no key set can be offered.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum KeysError {
    /// No set was ever fetched, or the last good one is too old, and a
    /// fetch failed now.
    #[error("the connector's keys are unavailable: {0}")]
    Unavailable(String),
}

/// What a fetch found wrong.
#[derive(Debug, thiserror::Error)]
enum FetchError {
    #[error("the request failed: {0}")]
    Request(String),
    #[error("answered {0}")]
    Status(u16),
    #[error("the answer is over {0} bytes")]
    TooLarge(usize),
    #[error("not a JWK set")]
    NotASet,
    #[error("the set carries a private key member")]
    PrivateMember,
    #[error("the set has no EC P-256 key with a kid")]
    NoUsableKey,
}

/// Reads the current time; a test drives its own.
pub type Clock = Arc<dyn Fn() -> Instant + Send + Sync>;

struct Held {
    keys: JwkSet,
    fetched_at: Instant,
    fresh_until: Instant,
}

#[derive(Default)]
struct State {
    held: Option<Held>,
    last_fetch: Option<Instant>,
}

/// The connector's key set at `url`, fetched and kept by the rules above.
pub struct ConnectorKeys {
    url: Url,
    http: reqwest::Client,
    options: KeysOptions,
    clock: Clock,
    state: Mutex<State>,
}

impl ConnectorKeys {
    /// The set at `url` (the connector's `{api origin}/jwks.json`).
    pub fn new(url: Url, options: KeysOptions) -> Result<Self, reqwest::Error> {
        Self::with_clock(url, options, Arc::new(Instant::now))
    }

    /// As [`Self::new`], reading time from `clock`.
    pub fn with_clock(
        url: Url,
        options: KeysOptions,
        clock: Clock,
    ) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(options.timeout)
            .no_gzip()
            .no_brotli()
            .no_deflate()
            .no_zstd()
            .build()?;
        Ok(ConnectorKeys {
            url,
            http,
            options,
            clock,
            state: Mutex::default(),
        })
    }

    /// A set to verify a token signed under `kid` with: the held one while
    /// fresh and naming `kid`, else a fresh fetch (an unknown `kid` at most
    /// once per [`KeysOptions::refetch_interval`]), else the last good set
    /// while not older than [`KeysOptions::stale_for`].
    #[tracing::instrument(name = "connector_client.keys", skip_all, fields(fetched = Empty, outcome = Empty))]
    pub async fn for_kid(&self, kid: &str) -> Result<JwkSet, KeysError> {
        let mut state = self.state.lock().await;
        let now = (self.clock)();
        let span = tracing::Span::current();
        if let Some(held) = &state.held {
            let fresh = now < held.fresh_until;
            let knows = held
                .keys
                .keys
                .iter()
                .any(|key| key.kid.as_deref() == Some(kid));
            let refetched_lately = state.last_fetch.is_some_and(|at| {
                now.saturating_duration_since(at) < self.options.refetch_interval
            });
            if fresh && (knows || refetched_lately) {
                span.record("fetched", false);
                span.record("outcome", "held");
                return Ok(held.keys.clone());
            }
        }

        span.record("fetched", true);
        state.last_fetch = Some(now);
        match self.fetch().await {
            Ok((keys, ttl)) => {
                span.record("outcome", "fetched");
                state.held = Some(Held {
                    keys: keys.clone(),
                    fetched_at: now,
                    fresh_until: now + ttl,
                });
                Ok(keys)
            }
            Err(error) => {
                let stale = state.held.as_ref().filter(|held| {
                    now.saturating_duration_since(held.fetched_at) <= self.options.stale_for
                });
                match stale {
                    Some(held) => {
                        span.record("outcome", "stale");
                        tracing::warn!(error = %error, "could not fetch the connector's keys; using the last good set");
                        Ok(held.keys.clone())
                    }
                    None => {
                        span.record("outcome", "unavailable");
                        tracing::error!(error = %error, "could not fetch the connector's keys and hold no usable set");
                        Err(KeysError::Unavailable(error.to_string()))
                    }
                }
            }
        }
    }

    /// One fetch: the usable keys and how long to keep them.
    async fn fetch(&self) -> Result<(JwkSet, Duration), FetchError> {
        let mut response = self
            .http
            .get(self.url.clone())
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|error| FetchError::Request(error.without_url().to_string()))?;
        if response.status() != reqwest::StatusCode::OK {
            return Err(FetchError::Status(response.status().as_u16()));
        }
        let ttl = response
            .headers()
            .typed_get::<CacheControl>()
            .and_then(|control| control.max_age())
            .map_or(self.options.default_ttl, |max_age| {
                max_age.clamp(self.options.min_ttl, self.options.max_ttl)
            });
        if response
            .content_length()
            .is_some_and(|length| length > self.options.max_bytes as u64)
        {
            return Err(FetchError::TooLarge(self.options.max_bytes));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| FetchError::Request(error.without_url().to_string()))?
        {
            if body.len() + chunk.len() > self.options.max_bytes {
                return Err(FetchError::TooLarge(self.options.max_bytes));
            }
            body.extend_from_slice(&chunk);
        }
        Ok((usable_keys(&body)?, ttl))
    }
}

/// The EC P-256 public keys with a `kid` in the set `body`; a private
/// member anywhere refuses the whole set.
fn usable_keys(body: &[u8]) -> Result<JwkSet, FetchError> {
    let set: serde_json::Value = serde_json::from_slice(body).map_err(|_| FetchError::NotASet)?;
    let listed = set
        .get("keys")
        .and_then(serde_json::Value::as_array)
        .ok_or(FetchError::NotASet)?;
    let mut keys = Vec::new();
    for key in listed {
        let Some(members) = key.as_object() else {
            return Err(FetchError::NotASet);
        };
        if PRIVATE_MEMBERS
            .iter()
            .any(|member| members.contains_key(*member))
        {
            return Err(FetchError::PrivateMember);
        }
        let Ok(jwk) = serde_json::from_value::<Jwk>(key.clone()) else {
            continue;
        };
        if jwk.kid.as_deref().is_none_or(str::is_empty) || jwk.public_key().is_err() {
            continue;
        }
        keys.push(jwk);
    }
    if keys.is_empty() {
        return Err(FetchError::NoUsableKey);
    }
    Ok(JwkSet { keys })
}
