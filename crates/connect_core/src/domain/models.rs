//! Small values every Connect context shares.

use chrono::{DateTime, Utc};
use url::Url;
use uuid::Uuid;
use zeroize::{Zeroize, Zeroizing};

use super::Error;

/// A customer's API key, `ck_<uuid>_<43 characters>`. Never logged.
pub struct CustomerApiKey(Zeroizing<String>);

impl CustomerApiKey {
    /// The key, if it is well formed; else `Error::InvalidKey`.
    pub fn new(value: String) -> Result<Self, Error> {
        let value = Zeroizing::new(value);
        let (id, secret) = value
            .strip_prefix("ck_")
            .and_then(|rest| rest.split_once('_'))
            .ok_or(Error::InvalidKey)?;
        if Uuid::parse_str(id).is_err()
            || secret.len() != 43
            || !secret
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        {
            return Err(Error::InvalidKey);
        }
        Ok(Self(value))
    }

    /// The key's text.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl std::fmt::Debug for CustomerApiKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("CustomerApiKey([REDACTED])")
    }
}

impl std::ops::Deref for CustomerApiKey {
    type Target = str;
    fn deref(&self) -> &Self::Target {
        self.as_str()
    }
}

/// A user's OAuth grant at a vendor, opened. Zeroized on drop, never logged.
pub struct Grant {
    /// The access token.
    pub access_token: String,
    /// The refresh token, when the vendor issued one.
    pub refresh_token: Option<String>,
    /// The token type, usually `Bearer`.
    pub token_type: String,
    /// When the access token expires, when the vendor said.
    pub expires_at: Option<DateTime<Utc>>,
    /// The scopes the vendor granted.
    pub scopes: Vec<String>,
    /// When Connect refreshes the grant even if nobody uses it, because its
    /// refresh token ends soon after (see `refresh_by` in connections). `None`: its refresh
    /// token has no lifetime Connect knows, or doesn't roll. Stored beside
    /// the ciphertext, as `grants.refresh_by`, not in it.
    pub refresh_by: Option<DateTime<Utc>>,
}

impl std::fmt::Debug for Grant {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Grant([REDACTED])")
    }
}

impl Drop for Grant {
    fn drop(&mut self) {
        self.access_token.zeroize();
        if let Some(refresh_token) = &mut self.refresh_token {
            refresh_token.zeroize();
        }
        self.token_type.zeroize();
        for scope in &mut self.scopes {
            scope.zeroize();
        }
    }
}

/// A customer's redirect origin, as an exact `https://` origin (or `http://`
/// on localhost).
pub fn validate_origin(origin: &str) -> Result<(), Error> {
    let url = Url::parse(origin).map_err(|_| Error::InvalidRequest("invalid_redirect_origin"))?;
    let allowed_scheme = url.scheme() == "https"
        || (url.scheme() == "http" && matches!(url.host_str(), Some("localhost" | "127.0.0.1")));
    if !allowed_scheme
        || url.origin().ascii_serialization() != origin
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(Error::InvalidRequest("invalid_redirect_origin"));
    }
    Ok(())
}

/// An app id as a log or trace field: ids are short lowercase words, so
/// anything else is a caller's junk and is logged as `invalid`, never raw,
/// where a newline would forge a log line.
pub fn log_app_id(app_id: &str) -> &str {
    let well_formed = !app_id.is_empty()
        && app_id.len() <= 64
        && app_id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'-'
        });
    if well_formed { app_id } else { "invalid" }
}

/// A user id as a log or trace field: its SHA-256, never the id.
pub fn hash_user(user_id: &str) -> String {
    use sha2::Digest as _;
    format!("{:x}", sha2::Sha256::digest(user_id.as_bytes()))
}
