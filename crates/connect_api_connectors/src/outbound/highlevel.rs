//! HighLevel's REST API (API v2) for the `highlevel` API connector. Errors
//! read like Drive's, so `ToolError` treats them the same.
//! <https://marketplace.gohighlevel.com/docs/>
//!
//! HighLevel's access tokens are JWTs for one agency (a Company token) or one
//! sub-account (a Location token). Location-scoped endpoints take only a
//! Location token, so a Company token is traded for one per sub-account at
//! `POST /oauth/locationToken`, and the answer is kept until shortly before
//! it expires.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use reqwest::{Method, RequestBuilder, StatusCode};
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;

use tracing::field::Empty;

use super::rest::{finished, once, send, transport_error, with_path};
use crate::domain::{
    models::{HighLevelMethod, RestError},
    ports::HighLevel,
};
use connect_core::outbound::{
    vendor,
    vendor::{VendorFailure, retry_transient},
};

const SERVICE: &str = "HighLevel API";
const BASE_URL: &str = "https://services.leadconnectorhq.com";

/// A minted Location token is dropped this long before HighLevel's expiry, so
/// none goes out about to lapse.
const EXPIRY_MARGIN: Duration = Duration::from_secs(5 * 60);
/// The most minted tokens kept at once.
const CACHE_CAP: usize = 1024;

/// HighLevel's `Version` header: Conversations kept the first one.
pub(crate) fn version(segments: &[&str]) -> &'static str {
    if segments.first() == Some(&"conversations") {
        "2021-04-15"
    } else {
        "2021-07-28"
    }
}

/// What a failed answer means. HighLevel answers 401 both for a token that's
/// no good and for a scope the app wasn't granted; only the first is worth a
/// refresh, so a 401 that names a scope or the token's class is a refusal.
pub(crate) fn refusal(status: u16, retry_after: Option<Duration>, body: &[u8]) -> RestError {
    let message = message_of(body);
    let api = |message: String| RestError::Api {
        service: SERVICE,
        status,
        message,
    };
    match status {
        401 => match message {
            Some(message)
                if message.to_lowercase().contains("scope") || message.contains("authClass") =>
            {
                api(format!("{message} (reconnect HighLevel to grant it)"))
            }
            _ => RestError::Unauthorized,
        },
        429 => api(match retry_after {
            Some(wait) => format!(
                "rate limited by HighLevel; try again in {} seconds",
                wait.as_secs()
            ),
            None => "rate limited by HighLevel; try again shortly".to_owned(),
        }),
        _ => api(message.unwrap_or_else(|| "no message".to_owned())),
    }
}

/// HighLevel's `message` (a string, or a list from its validator), else its
/// `error`.
fn message_of(body: &[u8]) -> Option<String> {
    let body: Value = serde_json::from_slice(body).ok()?;
    let message = match &body["message"] {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("; "),
        _ => body["error"].as_str().unwrap_or_default().to_owned(),
    };
    Some(message).filter(|message| !message.trim().is_empty())
}

/// Minted Location tokens, by (SHA-256 of the Company token, location id).
/// The Company token itself is never kept.
#[derive(Default)]
pub(crate) struct TokenCache {
    entries: HashMap<([u8; 32], String), (String, Instant)>,
}

impl TokenCache {
    fn key(company_token: &str, location_id: &str) -> ([u8; 32], String) {
        (
            Sha256::digest(company_token.as_bytes()).into(),
            location_id.to_owned(),
        )
    }

    pub(crate) fn get(
        &self,
        company_token: &str,
        location_id: &str,
        now: Instant,
    ) -> Option<String> {
        self.entries
            .get(&Self::key(company_token, location_id))
            .filter(|(_, until)| now < *until)
            .map(|(token, _)| token.clone())
    }

    /// Keeps `token` until `expires_in` seconds from `now`, less the margin;
    /// one too short-lived for that isn't kept. Expired entries go first, then
    /// the soonest to expire while the cache is full.
    pub(crate) fn insert(
        &mut self,
        company_token: &str,
        location_id: &str,
        token: String,
        expires_in: Duration,
        now: Instant,
    ) {
        self.entries.retain(|_, (_, until)| now < *until);
        let Some(life) = expires_in
            .checked_sub(EXPIRY_MARGIN)
            .filter(|life| !life.is_zero())
        else {
            return;
        };
        while self.entries.len() >= CACHE_CAP {
            let Some(soonest) = self
                .entries
                .iter()
                .min_by_key(|(_, (_, until))| *until)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            self.entries.remove(&soonest);
        }
        self.entries
            .insert(Self::key(company_token, location_id), (token, now + life));
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }
}

/// The `highlevel` connector's client, with the Location tokens it minted.
#[derive(Clone)]
pub struct HighLevelApi {
    http: reqwest::Client,
    base_url: Url,
    minted: Arc<Mutex<TokenCache>>,
}

impl HighLevelApi {
    /// HighLevel's own host.
    pub fn new() -> Result<Self, reqwest::Error> {
        Self::with_base_url(Url::parse(BASE_URL).expect("static URL"))
    }

    /// HighLevel on another host: what a test mocks.
    pub fn with_base_url(base_url: Url) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(60))
            .user_agent(connect_core::outbound::USER_AGENT)
            .build()?;
        Ok(Self {
            http,
            base_url,
            minted: Arc::default(),
        })
    }

    fn request(
        &self,
        method: Method,
        token: &str,
        segments: &[&str],
        query: &[(&str, String)],
    ) -> Result<RequestBuilder, RestError> {
        let query: Vec<(&str, &str)> = query
            .iter()
            .map(|(key, value)| (*key, value.as_str()))
            .collect();
        let url = with_path(&self.base_url, &[], segments, &query, SERVICE)?;
        Ok(self
            .http
            .request(method, url)
            .bearer_auth(token)
            .header(reqwest::header::ACCEPT, "application/json")
            .header("Version", version(segments)))
    }

    async fn mint(
        &self,
        company_token: &str,
        company_id: &str,
        location_id: &str,
    ) -> Result<String, RestError> {
        let body = answer(
            self.request(
                Method::POST,
                company_token,
                &["oauth", "locationToken"],
                &[],
            )?
            .form(&[("companyId", company_id), ("locationId", location_id)]),
        )
        .await?;
        let Some(token) = body["access_token"]
            .as_str()
            .filter(|token| !token.is_empty())
        else {
            return Err(RestError::Transport {
                service: SERVICE,
                failure: VendorFailure::Final,
            });
        };
        let expires_in = Duration::from_secs(body["expires_in"].as_u64().unwrap_or(0));
        self.cache().insert(
            company_token,
            location_id,
            token.to_owned(),
            expires_in,
            Instant::now(),
        );
        Ok(token.to_owned())
    }

    fn cache(&self) -> std::sync::MutexGuard<'_, TokenCache> {
        self.minted
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[async_trait::async_trait]
impl HighLevel for HighLevelApi {
    /// A read, sent again while HighLevel fails, but not when it rate limits.
    #[tracing::instrument(name = "connect.vendor.rest", skip_all, fields(service = SERVICE, method = "GET", attempts = Empty, outcome = Empty))]
    async fn get(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, String)],
    ) -> Result<Value, RestError> {
        finished(
            retry_transient(
                || async { answer(self.request(Method::GET, token, segments, query)?).await },
                |error| {
                    error.failure().is_transient()
                        && !matches!(error, RestError::Api { status: 429, .. })
                },
            )
            .await,
        )
    }

    /// A write with a JSON body, sent once.
    #[tracing::instrument(name = "connect.vendor.rest", skip_all, fields(service = SERVICE, method = ?method, attempts = Empty, outcome = Empty))]
    async fn send(
        &self,
        method: HighLevelMethod,
        token: &str,
        segments: &[&str],
        body: &Value,
    ) -> Result<Value, RestError> {
        let method = match method {
            HighLevelMethod::Get => Method::GET,
            HighLevelMethod::Post => Method::POST,
            HighLevelMethod::Put => Method::PUT,
        };
        finished(once(
            async { answer(self.request(method, token, segments, &[])?.json(body)).await }.await,
        ))
    }

    /// A Location token for `location_id` from a Company token: the one kept
    /// from before while it lasts, else a new one from HighLevel.
    /// <https://marketplace.gohighlevel.com/docs/ghl/oauth/get-location-access-token>
    #[tracing::instrument(name = "connect.vendor.rest", skip_all, fields(service = SERVICE, method = "POST", attempts = Empty, outcome = Empty))]
    async fn location_token(
        &self,
        company_token: &str,
        company_id: &str,
        location_id: &str,
    ) -> Result<String, RestError> {
        // A kept token takes no attempt.
        if let Some(token) = self.cache().get(company_token, location_id, Instant::now()) {
            return finished((Ok(token), 0));
        }
        finished(once(
            self.mint(company_token, company_id, location_id).await,
        ))
    }
}

/// Sends `request` and reads its JSON answer; an empty one reads as `{}`.
async fn answer(request: RequestBuilder) -> Result<Value, RestError> {
    let transport = |error: reqwest::Error| transport_error(SERVICE, &error);
    let response = send(request).await.map_err(transport)?;
    let status = response.status();
    let failed = vendor::of_response(&response).is_some();
    let retry_after = vendor::retry_after(&response);
    let body = response.bytes().await.map_err(transport)?;
    if failed {
        return Err(refusal(status.as_u16(), retry_after, &body));
    }
    if body.is_empty() || status == StatusCode::NO_CONTENT {
        return Ok(Value::Object(Default::default()));
    }
    serde_json::from_slice(&body).map_err(|_| RestError::Transport {
        service: SERVICE,
        failure: VendorFailure::Final,
    })
}

#[cfg(test)]
mod test;
