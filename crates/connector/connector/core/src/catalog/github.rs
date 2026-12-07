//! GitHub App installation tokens.
//!
//! A GitHub App connection holds no user secret. The service signs a short JWT
//! with the app's private key (a provider secret), and trades it for a one-hour
//! installation token. Connecting and refreshing both mint this way.
//!
//! Installing hands the browser back with `installation_id` in the query, and
//! the user can edit that. Since the app key can mint a token for any
//! installation of the app, the install flow also asks GitHub who the user is
//! (the app's "request user authorization during installation" setting adds a
//! `code`) and only accepts an installation that user can reach.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bytes::Bytes;
use http::header::{ACCEPT, AUTHORIZATION, USER_AGENT};
use rsa::RsaPrivateKey;
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs1v15::SigningKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::{SignatureEncoding, Signer};
use serde_json::{Value, json};
use sha2::Sha256;
use url::Url;

use super::call::sensitive;
use super::connect::INSTALLATION_ID;
use super::oauth::{TokenAnswer, TokenEndpoint};
use super::template::{UrlTemplate, ValueKind};
use super::{invalid, parse_utc, scalar, value};
use crate::model::{ConnectionConfig, Credential, Error, OAuthClient, ProviderId, Result, Secret};
use crate::ports::outbound::{Clock, Transport};
use crate::provider::{Refreshed, Refresher};

/// GitHub rejects requests without a User-Agent.
const UA: &str = "macro-connector";
const GITHUB_JSON: &str = "application/vnd.github+json";
/// The JWT is backdated this far for clock skew.
const JWT_BACKDATE_SECS: u64 = 60;
/// And lives this long from now (GitHub allows ten minutes).
const JWT_TTL_SECS: u64 = 540;
/// An installation token's lifetime when GitHub doesn't say.
const INSTALLATION_TOKEN_TTL_SECS: u64 = 3600;
/// GitHub's own sign-in and installation list, when a definition names none.
pub(crate) const GITHUB_USER_TOKEN_URL: &str = "https://github.com/login/oauth/access_token";
pub(crate) const GITHUB_INSTALLATIONS_URL: &str = "https://api.github.com/user/installations";

/// The app's private key, parsed when the spec is built, so a broken key
/// fails the check.
pub(crate) struct AppKey(SigningKey<Sha256>);

impl fmt::Debug for AppKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AppKey(***)")
    }
}

impl AppKey {
    /// PKCS#1 (`BEGIN RSA PRIVATE KEY`, what GitHub hands out) or PKCS#8.
    pub(crate) fn parse(pem: &str) -> std::result::Result<Self, String> {
        let key = RsaPrivateKey::from_pkcs1_pem(pem)
            .or_else(|_| RsaPrivateKey::from_pkcs8_pem(pem))
            .map_err(|_| "is not an RSA private key in PEM".to_string())?;
        Ok(AppKey(SigningKey::new(key)))
    }

    /// An RS256 JWT: issued a minute ago (clock skew), valid nine minutes.
    pub(crate) fn jwt(&self, app_id: &str, now: u64) -> String {
        let b64 = |v: &Value| URL_SAFE_NO_PAD.encode(v.to_string());
        let head = b64(&json!({ "alg": "RS256", "typ": "JWT" }));
        let claims = b64(&json!({
            "iat": now.saturating_sub(JWT_BACKDATE_SECS),
            "exp": now.saturating_add(JWT_TTL_SECS),
            "iss": app_id,
        }));
        let msg = format!("{head}.{claims}");
        let sig = self.0.sign(msg.as_bytes()).to_bytes();
        format!("{msg}.{}", URL_SAFE_NO_PAD.encode(sig))
    }
}

/// Mints installation tokens.
pub(crate) struct Minter {
    /// Named in the warning when GitHub refuses the app's own JWT.
    pub(crate) provider: ProviderId,
    pub(crate) app_id: String,
    pub(crate) key: AppKey,
    /// `.../app/installations/{installation_id}/access_tokens`.
    pub(crate) token_url: UrlTemplate,
    pub(crate) clock: Arc<dyn Clock>,
}

impl Minter {
    /// A token, or `None` when the installation is gone (404) or suspended
    /// (403). GitHub refusing the app's JWT (401) is Macro's app key or ID
    /// being wrong, never one user's grant ending: `Unavailable`.
    pub(crate) async fn mint(
        &self,
        config: &BTreeMap<String, String>,
        http: &dyn Transport,
    ) -> Result<Option<Credential>> {
        ValueKind::Numeric.checked(INSTALLATION_ID, value(config, INSTALLATION_ID)?)?;
        let now = self.clock.now();
        let req = http::Request::post(self.token_url.fill(config)?.as_str())
            .header(
                AUTHORIZATION,
                sensitive(&format!("Bearer {}", self.key.jwt(&self.app_id, now)))?,
            )
            .header(ACCEPT, GITHUB_JSON)
            .header(USER_AGENT, UA)
            .body(Bytes::new())
            .map_err(|_| Error::Unavailable)?;
        let res = http.send(req).await?;
        match res.status().as_u16() {
            200 | 201 => {}
            403 | 404 => return Ok(None),
            401 => {
                tracing::warn!(
                    provider = %self.provider.0,
                    "the provider refused the app's JWT; nothing changed"
                );
                return Err(Error::Unavailable);
            }
            _ => return Err(Error::Unavailable),
        }
        let body: Value = serde_json::from_slice(res.body()).map_err(|_| Error::Unavailable)?;
        let token = body
            .get("token")
            .and_then(Value::as_str)
            .ok_or(Error::Unavailable)?;
        let expires_at = body
            .get("expires_at")
            .and_then(Value::as_str)
            .and_then(parse_utc)
            .unwrap_or(now.saturating_add(INSTALLATION_TOKEN_TTL_SECS));
        Ok(Some(Credential::Token {
            access: Secret(token.into()),
            refresh: None,
            expires_at: Some(expires_at),
        }))
    }
}

/// Refreshing is minting again.
pub(crate) struct AppRefresher(pub(crate) Arc<Minter>);

#[async_trait]
impl Refresher for AppRefresher {
    async fn refresh(
        &self,
        _: &Credential,
        config: &ConnectionConfig,
        http: &dyn Transport,
    ) -> Result<Refreshed> {
        Ok(match self.0.mint(&config.0, http).await? {
            Some(c) => Refreshed::Fresh(c),
            None => Refreshed::Revoked,
        })
    }
}

/// Checks that the person installing can reach the installation they came
/// back with. The user token is used for this one check and dropped.
pub(crate) struct OwnerCheck {
    /// `https://github.com/login/oauth/access_token`.
    pub(crate) user_token: TokenEndpoint,
    /// The app's OAuth client (not the app key).
    pub(crate) client: OAuthClient,
    /// `https://api.github.com/user/installations`.
    pub(crate) installations: Url,
}

impl OwnerCheck {
    pub(crate) async fn verify(
        &self,
        code: &str,
        installation_id: &str,
        http: &dyn Transport,
    ) -> Result<()> {
        let params = [("grant_type", "authorization_code"), ("code", code)];
        let token = match self
            .user_token
            .post(&BTreeMap::new(), &self.client, &params, http)
            .await?
        {
            TokenAnswer::Tokens(t) => t.access,
            TokenAnswer::Refused(e) => {
                return Err(invalid(format!("the provider refused the sign-in: {e}")));
            }
        };
        let mut url = self.installations.clone();
        url.query_pairs_mut().append_pair("per_page", "100");
        let req = http::Request::get(url.as_str())
            .header(AUTHORIZATION, sensitive(&format!("Bearer {}", token.0))?)
            .header(ACCEPT, GITHUB_JSON)
            .header(USER_AGENT, UA)
            .body(Bytes::new())
            .map_err(|_| Error::Unavailable)?;
        let res = http.send(req).await?;
        if !res.status().is_success() {
            return Err(Error::Unavailable);
        }
        let body: Value = serde_json::from_slice(res.body()).map_err(|_| Error::Unavailable)?;
        let mine = body
            .get("installations")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|i| i.get("id").and_then(scalar))
            .any(|id| id == installation_id);
        if mine {
            Ok(())
        } else {
            Err(invalid("that installation does not belong to you"))
        }
    }
}
