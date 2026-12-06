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

use super::{
    google_drive::{DriveError, with_path},
    vendor::{self, VendorFailure, retry_transient},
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
            .user_agent(super::USER_AGENT)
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
mod test {
    use std::time::{Duration, Instant};

    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use serde_json::{Value, json};

    use super::{
        CACHE_CAP, DriveError, Resolved, TokenCache, TokenClass, refusal, resolve_location,
        token_class, version,
    };

    /// A token shaped like HighLevel's, with `claims` as its payload.
    fn jwt(claims: &Value) -> String {
        format!(
            "eyJhbGciOiJSUzI1NiJ9.{}.c2lnbmF0dXJl",
            URL_SAFE_NO_PAD.encode(claims.to_string())
        )
    }

    fn location() -> TokenClass {
        TokenClass::Location {
            location_id: "loc1".into(),
        }
    }

    fn company() -> TokenClass {
        TokenClass::Company {
            company_id: "co1".into(),
            app_id: "app1".into(),
        }
    }

    #[test]
    fn a_tokens_class_comes_from_its_payload() {
        assert_eq!(
            token_class(&jwt(
                &json!({"authClass": "Location", "authClassId": "loc1", "oauthMeta": {"client": "app1"}})
            )),
            Ok(location())
        );
        assert_eq!(
            token_class(&jwt(
                &json!({"authClass": "Company", "authClassId": "co1", "oauthMeta": {"client": "app1"}})
            )),
            Ok(company())
        );
    }

    #[test]
    fn a_token_connect_cant_read_is_an_error() {
        for token in [
            "not-a-jwt".to_owned(),
            "a.b".to_owned(),
            "a.b.c.d".to_owned(),
            "a.!!!.c".to_owned(),
            format!("a.{}.c", URL_SAFE_NO_PAD.encode("not json")),
            jwt(&json!({"authClass": "User", "authClassId": "u1"})),
            jwt(&json!({"authClass": "Location"})),
            jwt(&json!({"authClass": "Location", "authClassId": ""})),
            jwt(&json!({"authClass": "Company", "authClassId": "co1"})),
            jwt(&json!({"authClassId": "co1", "oauthMeta": {"client": "app1"}})),
        ] {
            assert!(token_class(&token).is_err(), "{token}");
        }
    }

    #[test]
    fn a_location_token_serves_its_own_sub_account_only() {
        assert_eq!(
            resolve_location(&location(), None),
            Ok(Resolved::Own("loc1".into()))
        );
        assert_eq!(
            resolve_location(&location(), Some("loc1")),
            Ok(Resolved::Own("loc1".into()))
        );
        assert_eq!(
            resolve_location(&location(), Some(" ")),
            Ok(Resolved::Own("loc1".into()))
        );
        assert_eq!(
            resolve_location(&location(), Some("loc2")),
            Err("This connection is for sub-account loc1 only".into())
        );
    }

    #[test]
    fn a_company_token_mints_for_the_sub_account_asked_for() {
        assert_eq!(
            resolve_location(&company(), Some("loc2")),
            Ok(Resolved::MintFor("loc2".into()))
        );
        assert_eq!(
            resolve_location(&company(), None),
            Err(
                "location_id is required: this connection is an agency's; call list_locations"
                    .into()
            )
        );
    }

    #[test]
    fn conversations_keep_the_first_version() {
        assert_eq!(version(&["conversations", "search"]), "2021-04-15");
        assert_eq!(version(&["conversations", "messages"]), "2021-04-15");
        assert_eq!(version(&["contacts", "search"]), "2021-07-28");
        assert_eq!(version(&["oauth", "locationToken"]), "2021-07-28");
    }

    #[test]
    fn a_401_naming_a_scope_is_a_refusal_and_any_other_asks_for_a_refresh() {
        let scope = br#"{"statusCode":401,"message":"This authClass type is not allowed to access this scope. Please reach out to the Platform team to get it added."}"#;
        match refusal(401, None, scope) {
            DriveError::Api {
                status: 401,
                message,
                ..
            } => {
                assert!(message.starts_with("This authClass type is not allowed"));
                assert!(message.ends_with("(reconnect HighLevel to grant it)"));
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            refusal(
                401,
                None,
                br#"{"message":"The token is not authorized for this scope."}"#
            ),
            DriveError::Api { status: 401, .. }
        ));
        for body in [
            br#"{"statusCode":401,"message":"Invalid JWT"}"#.as_slice(),
            br#"{"message":"Unauthorized"}"#,
            b"<html>401</html>",
            b"",
        ] {
            assert!(matches!(refusal(401, None, body), DriveError::Unauthorized));
        }
    }

    #[test]
    fn other_failures_read_as_highlevel_put_them() {
        let message = |error| match error {
            DriveError::Api {
                service, message, ..
            } => format!("{service}: {message}"),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            message(refusal(403, None, br#"{"message":"Forbidden resource"}"#)),
            "HighLevel API: Forbidden resource"
        );
        assert_eq!(
            message(refusal(
                422,
                None,
                br#"{"message":["email must be an email","phone must be a string"]}"#
            )),
            "HighLevel API: email must be an email; phone must be a string"
        );
        assert_eq!(
            message(refusal(400, None, br#"{"error":"Bad Request"}"#)),
            "HighLevel API: Bad Request"
        );
        assert_eq!(
            message(refusal(500, None, b"oops")),
            "HighLevel API: no message"
        );
        assert_eq!(
            message(refusal(429, Some(Duration::from_secs(7)), b"")),
            "HighLevel API: rate limited by HighLevel; try again in 7 seconds"
        );
        assert_eq!(
            message(refusal(429, None, b"")),
            "HighLevel API: rate limited by HighLevel; try again shortly"
        );
    }

    #[test]
    fn a_minted_token_lasts_until_five_minutes_before_it_expires() {
        let start = Instant::now();
        let mut cache = TokenCache::default();
        cache.insert(
            "company",
            "loc1",
            "minted".into(),
            Duration::from_secs(3600),
            start,
        );
        let at = |seconds| start + Duration::from_secs(seconds);
        assert_eq!(
            cache.get("company", "loc1", at(0)).as_deref(),
            Some("minted")
        );
        assert_eq!(
            cache.get("company", "loc1", at(3299)).as_deref(),
            Some("minted")
        );
        assert_eq!(cache.get("company", "loc1", at(3300)), None);
        assert_eq!(cache.get("company", "loc2", at(0)), None);
        assert_eq!(cache.get("other-company", "loc1", at(0)), None);
    }

    #[test]
    fn a_token_too_short_lived_is_not_kept_and_expired_ones_are_pruned() {
        let start = Instant::now();
        let mut cache = TokenCache::default();
        cache.insert(
            "company",
            "loc1",
            "a".into(),
            Duration::from_secs(300),
            start,
        );
        assert_eq!(cache.len(), 0);
        cache.insert(
            "company",
            "loc1",
            "a".into(),
            Duration::from_secs(400),
            start,
        );
        assert_eq!(cache.len(), 1);
        cache.insert(
            "company",
            "loc2",
            "b".into(),
            Duration::from_secs(3600),
            start + Duration::from_secs(200),
        );
        assert_eq!(cache.len(), 1);
        assert_eq!(
            cache
                .get("company", "loc2", start + Duration::from_secs(200))
                .as_deref(),
            Some("b")
        );
    }

    #[test]
    fn a_full_cache_drops_the_soonest_to_expire() {
        let start = Instant::now();
        let mut cache = TokenCache::default();
        for index in 0..CACHE_CAP {
            cache.insert(
                "company",
                &format!("loc{index}"),
                "t".into(),
                Duration::from_secs(1000 + index as u64),
                start,
            );
        }
        assert_eq!(cache.len(), CACHE_CAP);
        cache.insert(
            "company",
            "new",
            "n".into(),
            Duration::from_secs(5000),
            start,
        );
        assert_eq!(cache.len(), CACHE_CAP);
        assert_eq!(cache.get("company", "loc0", start), None);
        assert_eq!(cache.get("company", "loc1", start).as_deref(), Some("t"));
        assert_eq!(cache.get("company", "new", start).as_deref(), Some("n"));
    }
}
