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

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Method, RequestBuilder, StatusCode};
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;

use super::google_drive::{DriveError, with_path};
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

/// Whose token a HighLevel access token is, from its JWT payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenClass {
    /// A sub-account user's consent: good for that sub-account only.
    Location { location_id: String },
    /// An agency user's consent, through Marketplace app `app_id`.
    Company { company_id: String, app_id: String },
}

/// Reads a token's class from its payload. The signature isn't checked:
/// HighLevel checks it, and the class only picks which calls to make.
pub fn token_class(token: &str) -> Result<TokenClass, String> {
    let mut parts = token.split('.');
    let (Some(_), Some(payload), Some(_), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err("not a JWT".to_owned());
    };
    let bytes = URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .map_err(|_| "payload is not base64url".to_owned())?;
    let claims: Value =
        serde_json::from_slice(&bytes).map_err(|_| "payload is not JSON".to_owned())?;
    let text = |value: &Value| {
        value
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let id = text(&claims["authClassId"]).ok_or("no authClassId")?;
    match claims["authClass"].as_str() {
        Some("Location") => Ok(TokenClass::Location { location_id: id }),
        Some("Company") => Ok(TokenClass::Company {
            company_id: id,
            app_id: text(&claims["oauthMeta"]["client"]).ok_or("no oauthMeta.client")?,
        }),
        other => Err(format!("authClass {other:?}")),
    }
}

/// Which token a location-scoped call goes out with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved {
    /// The connection's own Location token, for its sub-account.
    Own(String),
    /// A Location token minted from the connection's Company token.
    MintFor(String),
}

impl Resolved {
    pub fn location_id(&self) -> &str {
        match self {
            Self::Own(id) | Self::MintFor(id) => id,
        }
    }
}

/// The sub-account a call is for, given the one asked for.
pub fn resolve_location(class: &TokenClass, requested: Option<&str>) -> Result<Resolved, String> {
    let requested = requested.map(str::trim).filter(|id| !id.is_empty());
    match (class, requested) {
        (TokenClass::Location { location_id }, None) => Ok(Resolved::Own(location_id.clone())),
        (TokenClass::Location { location_id }, Some(id)) if id == location_id => {
            Ok(Resolved::Own(location_id.clone()))
        }
        (TokenClass::Location { location_id }, Some(_)) => Err(format!(
            "This connection is for sub-account {location_id} only"
        )),
        (TokenClass::Company { .. }, Some(id)) => Ok(Resolved::MintFor(id.to_owned())),
        (TokenClass::Company { .. }, None) => Err(
            "location_id is required: this connection is an agency's; call list_locations"
                .to_owned(),
        ),
    }
}

/// HighLevel's `Version` header: Conversations kept the first one.
pub fn version(segments: &[&str]) -> &'static str {
    if segments.first() == Some(&"conversations") {
        "2021-04-15"
    } else {
        "2021-07-28"
    }
}

/// What a failed answer means. HighLevel answers 401 both for a token that's
/// no good and for a scope the app wasn't granted; only the first is worth a
/// refresh, so a 401 that names a scope or the token's class is a refusal.
pub fn refusal(status: u16, retry_after: Option<Duration>, body: &[u8]) -> DriveError {
    let message = message_of(body);
    let api = |message: String| DriveError::Api {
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
            _ => DriveError::Unauthorized,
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
pub struct TokenCache {
    entries: HashMap<([u8; 32], String), (String, Instant)>,
}

impl TokenCache {
    fn key(company_token: &str, location_id: &str) -> ([u8; 32], String) {
        (
            Sha256::digest(company_token.as_bytes()).into(),
            location_id.to_owned(),
        )
    }

    pub fn get(&self, company_token: &str, location_id: &str, now: Instant) -> Option<String> {
        self.entries
            .get(&Self::key(company_token, location_id))
            .filter(|(_, until)| now < *until)
            .map(|(token, _)| token.clone())
    }

    /// Keeps `token` until `expires_in` seconds from `now`, less the margin;
    /// one too short-lived for that isn't kept. Expired entries go first, then
    /// the soonest to expire while the cache is full.
    pub fn insert(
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

#[derive(Clone)]
pub struct HighLevelApi {
    http: reqwest::Client,
    base_url: Url,
    minted: Arc<Mutex<TokenCache>>,
}

impl HighLevelApi {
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
    ) -> RequestBuilder {
        let query: Vec<(&str, &str)> = query
            .iter()
            .map(|(key, value)| (*key, value.as_str()))
            .collect();
        self.http
            .request(method, with_path(&self.base_url, &[], segments, &query))
            .bearer_auth(token)
            .header(reqwest::header::ACCEPT, "application/json")
            .header("Version", version(segments))
    }

    /// A read, sent again while HighLevel fails, but not when it rate limits.
    pub async fn get(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, String)],
    ) -> Result<Value, DriveError> {
        retry_transient(
            || answer(self.request(Method::GET, token, segments, query)),
            |error| {
                error.failure().is_transient()
                    && !matches!(error, DriveError::Api { status: 429, .. })
            },
        )
        .await
        .0
    }

    /// A write with a JSON body, sent once.
    pub async fn send(
        &self,
        method: Method,
        token: &str,
        segments: &[&str],
        body: &Value,
    ) -> Result<Value, DriveError> {
        answer(self.request(method, token, segments, &[]).json(body)).await
    }

    /// A Location token for `location_id` from a Company token: the one kept
    /// from before while it lasts, else a new one from HighLevel.
    /// <https://marketplace.gohighlevel.com/docs/ghl/oauth/get-location-access-token>
    pub async fn location_token(
        &self,
        company_token: &str,
        company_id: &str,
        location_id: &str,
    ) -> Result<String, DriveError> {
        if let Some(token) = self.cache().get(company_token, location_id, Instant::now()) {
            return Ok(token);
        }
        let body = answer(
            self.request(
                Method::POST,
                company_token,
                &["oauth", "locationToken"],
                &[],
            )
            .form(&[("companyId", company_id), ("locationId", location_id)]),
        )
        .await?;
        let Some(token) = body["access_token"]
            .as_str()
            .filter(|token| !token.is_empty())
        else {
            return Err(DriveError::Transport {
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

/// Sends `request` and reads its JSON answer; an empty one reads as `{}`.
async fn answer(request: RequestBuilder) -> Result<Value, DriveError> {
    let transport = |error: reqwest::Error| DriveError::transport(SERVICE, &error);
    let response = request.send().await.map_err(transport)?;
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
    serde_json::from_slice(&body).map_err(|_| DriveError::Transport {
        service: SERVICE,
        failure: VendorFailure::Final,
    })
}

#[cfg(test)]
mod test;
