//! PKCE (RFC 7636) and requests to an authorization server's token and
//! revocation endpoints, with the client's authentication.

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use bytes::Bytes;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use url::Url;

use super::challenge::split_scopes;
use crate::model::{ClientAuth, Credential, Error, OAuthClient, Result, Scope, Secret};
use crate::ports::outbound::Transport;

const FORM: &str = "application/x-www-form-urlencoded";

/// A credential header value, marked sensitive so `http` and anything that
/// prints headers keep it out of logs. (`catalog::call` has the same
/// helper; its module is private to the catalog.)
pub(crate) fn sensitive(value: &str) -> Result<http::HeaderValue> {
    let mut value = http::HeaderValue::from_str(value).map_err(|_| Error::Unavailable)?;
    value.set_sensitive(true);
    Ok(value)
}

/// `BASE64URL(SHA256(verifier))`, the S256 code challenge.
pub(crate) fn s256(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

#[derive(Deserialize)]
pub(crate) struct TokenResponse {
    access_token: String,
    token_type: String,
    expires_in: Option<Seconds>,
    refresh_token: Option<String>,
    scope: Option<String>,
    /// An OpenID Connect ID token, when the server sends one.
    id_token: Option<String>,
}

/// `expires_in` as servers send it: a number, or (some) a numeric string.
#[derive(Deserialize)]
#[serde(untagged)]
enum Seconds {
    Number(u64),
    Text(String),
}

impl Seconds {
    /// The seconds; `None` for text that isn't a number (no known expiry).
    fn get(&self) -> Option<u64> {
        match self {
            Seconds::Number(n) => Some(*n),
            Seconds::Text(t) => t.trim().parse().ok(),
        }
    }
}

impl TokenResponse {
    /// The OpenID Connect ID token, if any.
    pub(crate) fn id_token(&self) -> Option<&str> {
        self.id_token.as_deref()
    }

    /// The scopes granted, when the server says (RFC 6749 section 5.1).
    pub(crate) fn scopes(&self) -> Option<Vec<Scope>> {
        self.scope.as_deref().map(split_scopes)
    }

    /// The credential, keeping `old_refresh` when no new refresh token came.
    pub(crate) fn credential(self, old_refresh: Option<Secret>, now: u64) -> Credential {
        Credential::Token {
            access: Secret(self.access_token),
            refresh: self.refresh_token.map(Secret).or(old_refresh),
            expires_at: self
                .expires_in
                .and_then(|s| s.get())
                .map(|s| now.saturating_add(s)),
        }
    }
}

pub(crate) enum TokenOutcome {
    Issued(TokenResponse),
    /// The server said no: OAuth `error` and `error_description`.
    Refused(String, String),
}

#[derive(Deserialize)]
struct OAuthError {
    error: Option<String>,
    error_description: Option<String>,
}

/// A form POST to `url`, authenticated as `client`: Basic, or the secret in
/// the body, or just `client_id` for a public client.
pub(crate) fn form_request(
    url: &Url,
    client: &OAuthClient,
    pairs: &[(&str, &str)],
) -> Result<http::Request<Bytes>> {
    let mut form = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        form.append_pair(k, v);
    }
    let mut req = http::Request::post(url.as_str())
        .header(http::header::CONTENT_TYPE, FORM)
        .header(http::header::ACCEPT, "application/json");

    match (client.auth, &client.secret) {
        (ClientAuth::Basic, Some(secret)) => {
            // RFC 6749 section 2.3.1: each part form-encoded first.
            let enc =
                |x: &str| url::form_urlencoded::byte_serialize(x.as_bytes()).collect::<String>();
            let basic = STANDARD.encode(format!("{}:{}", enc(&client.id.0), enc(&secret.0)));
            req = req.header(
                http::header::AUTHORIZATION,
                sensitive(&format!("Basic {basic}"))?,
            );
        }
        (ClientAuth::Post, Some(secret)) => {
            form.append_pair("client_id", &client.id.0);
            form.append_pair("client_secret", &secret.0);
        }
        _ => {
            form.append_pair("client_id", &client.id.0);
        }
    }
    req.body(Bytes::from(form.finish()))
        .map_err(|_| Error::Unavailable)
}

/// A token request. 5xx and 429 are `Unavailable`, and so is a 2xx that
/// isn't a token response (the server's fault, not the caller's input); an
/// OAuth refusal is `Refused`; a 2xx must be a Bearer token.
#[tracing::instrument(skip_all, fields(host = url.host_str().unwrap_or_default()))]
pub(crate) async fn token_request(
    http: &dyn Transport,
    url: &Url,
    client: &OAuthClient,
    pairs: &[(&str, &str)],
) -> Result<TokenOutcome> {
    let res = http.send(form_request(url, client, pairs)?).await?;
    let status = res.status().as_u16();
    if status == 429 || status >= 500 {
        return Err(Error::Unavailable);
    }

    if (200..300).contains(&status) {
        let token: TokenResponse = serde_json::from_slice(res.body())
            .inspect_err(|_| tracing::warn!(error_kind = "token_answer_unreadable"))
            .map_err(|_| Error::Unavailable)?;
        if !token.token_type.eq_ignore_ascii_case("bearer") {
            return Err(Error::Invalid(format!(
                "unsupported token type {}",
                token.token_type
            )));
        }
        return Ok(TokenOutcome::Issued(token));
    }

    let refused: Option<OAuthError> = serde_json::from_slice(res.body()).ok();
    let (error, description) = refused
        .map(|r| (r.error, r.error_description))
        .unwrap_or_default();
    Ok(TokenOutcome::Refused(
        error.unwrap_or_else(|| status.to_string()),
        description.unwrap_or_default(),
    ))
}

#[cfg(test)]
mod test;
