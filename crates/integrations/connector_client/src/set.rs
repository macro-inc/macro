//! The connector's Security Event Tokens (RFC 8417), pushed per RFC 8935:
//! [`SetVerifier`] checks one against the connector's JWKS (fetched by `keys`) and reads
//! the grant event it carries. Dedupe (`jti`) and ordering (`seq` per
//! grant) are the receiver's.

use serde::Deserialize;

use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};

use crate::wire::{GrantId, VendorRevoke};
use jsonwebtoken::jwk::JwkSet;

/// The content type a SET is pushed with.
pub const CONTENT_TYPE: &str = "application/secevent+jwt";

/// The event type URIs (the same in every environment).
pub const NEEDS_REAUTH: &str = "https://connect.macro.com/secevent/grant/needs-reauth";
/// The grant works again.
pub const ACTIVE: &str = "https://connect.macro.com/secevent/grant/active";
/// The grant is gone.
pub const REVOKED: &str = "https://connect.macro.com/secevent/grant/revoked";

/// What happened to a grant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrantEvent {
    /// The vendor credential stopped working.
    NeedsReauth,
    /// It works again.
    Active,
    /// The grant was deleted at the connector.
    Revoked {
        /// What happened at the vendor.
        vendor_revoke: VendorRevoke,
    },
}

/// A verified SET.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecurityEvent {
    /// Its id, unique per event; deliveries repeat it.
    pub jti: String,
    /// The grant's event sequence: later events have larger numbers.
    pub seq: u64,
    /// When the connector issued it (seconds since the epoch).
    pub iat: u64,
    /// The grant.
    pub grant_id: GrantId,
    /// What happened.
    pub event: GrantEvent,
}

/// Why a SET was refused, with its RFC 8935 §2.3 `err` code.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SetError {
    /// Not a SET this receiver reads.
    #[error("the SET is malformed")]
    InvalidRequest,
    /// No pinned key verifies it.
    #[error("no pinned key verifies the SET")]
    InvalidKey,
    /// Another issuer.
    #[error("the SET's issuer is not the connector")]
    InvalidIssuer,
    /// For another client.
    #[error("the SET is for another audience")]
    InvalidAudience,
}

impl SetError {
    /// The RFC 8935 `err` value.
    pub fn code(&self) -> &'static str {
        match self {
            SetError::InvalidRequest => "invalid_request",
            SetError::InvalidKey => "invalid_key",
            SetError::InvalidIssuer => "invalid_issuer",
            SetError::InvalidAudience => "invalid_audience",
        }
    }
}

/// A SET's claims (RFC 8417 §2.2) with the connector's per-grant sequence.
#[derive(Deserialize, serde::Serialize)]
struct SetClaims {
    #[serde(default)]
    iss: Option<String>,
    #[serde(default)]
    aud: Option<serde_json::Value>,
    #[serde(default)]
    jti: Option<String>,
    #[serde(default)]
    iat: Option<u64>,
    seq: u64,
    events: serde_json::Map<String, serde_json::Value>,
}

#[derive(Deserialize)]
struct GrantPayload {
    grant_id: GrantId,
}

#[derive(Deserialize)]
struct RevokedPayload {
    grant_id: GrantId,
    vendor_revoke: VendorRevoke,
}

/// Checks SETs for one client against the connector's key set, with
/// `jsonwebtoken` (the key by `kid`, the signature, ES256 only), then `typ`,
/// `iss`, `aud` and `iat`.
#[derive(Clone, Debug)]
pub struct SetVerifier {
    issuer: String,
    client_id: String,
}

impl SetVerifier {
    /// A verifier for SETs from `issuer` (the connector's issuer string) to
    /// `client_id`.
    pub fn new(issuer: impl Into<String>, client_id: impl Into<String>) -> Self {
        SetVerifier {
            issuer: issuer.into(),
            client_id: client_id.into(),
        }
    }

    /// The `kid` the SET `body` names, read to fetch the key set that has
    /// it. Nothing is verified.
    pub fn kid_of(body: &[u8]) -> Result<String, SetError> {
        let token = std::str::from_utf8(body).map_err(|_| SetError::InvalidRequest)?;
        let header = decode_header(token.trim()).map_err(|_| SetError::InvalidRequest)?;
        header.kid.ok_or(SetError::InvalidKey)
    }

    /// The event `body` (a compact JWS) carries, if a key in `keys` (the
    /// connector's published set) verifies it.
    pub fn verify(&self, keys: &JwkSet, body: &[u8]) -> Result<SecurityEvent, SetError> {
        let token = std::str::from_utf8(body)
            .map_err(|_| SetError::InvalidRequest)?
            .trim();
        let header = decode_header(token).map_err(|_| SetError::InvalidRequest)?;
        if header.typ.as_deref() != Some("secevent+jwt") {
            return Err(SetError::InvalidRequest);
        }
        let kid = header.kid.ok_or(SetError::InvalidKey)?;
        let jwk = keys.find(&kid).ok_or(SetError::InvalidKey)?;
        let key = DecodingKey::from_jwk(jwk).map_err(|_| SetError::InvalidKey)?;

        // Signature and key first, so a forged token says nothing about its
        // claims; then the issuer and audience, each with its own error. A
        // SET carries no `exp`.
        let mut validation = Validation::new(Algorithm::ES256);
        validation.validate_exp = false;
        validation.validate_aud = false;
        validation.required_spec_claims.clear();
        let claims = decode::<SetClaims>(token, &key, &validation)
            .map_err(|_| SetError::InvalidKey)?
            .claims;
        if claims.iss.as_deref() != Some(self.issuer.as_str()) {
            return Err(SetError::InvalidIssuer);
        }
        let for_us = match &claims.aud {
            Some(serde_json::Value::String(aud)) => *aud == self.client_id,
            Some(serde_json::Value::Array(auds)) => auds
                .iter()
                .any(|aud| aud.as_str() == Some(self.client_id.as_str())),
            _ => false,
        };
        if !for_us {
            return Err(SetError::InvalidAudience);
        }
        let (Some(jti), Some(iat)) = (claims.jti, claims.iat) else {
            return Err(SetError::InvalidRequest);
        };
        let SetClaims { seq, events, .. } = claims;
        if jti.is_empty() || events.len() != 1 {
            return Err(SetError::InvalidRequest);
        }
        let Some((uri, payload)) = events.into_iter().next() else {
            return Err(SetError::InvalidRequest);
        };
        let read = |payload: serde_json::Value| {
            serde_json::from_value::<GrantPayload>(payload)
                .map(|payload| payload.grant_id)
                .map_err(|_| SetError::InvalidRequest)
        };
        let (grant_id, event) = match uri.as_str() {
            NEEDS_REAUTH => (read(payload)?, GrantEvent::NeedsReauth),
            ACTIVE => (read(payload)?, GrantEvent::Active),
            REVOKED => {
                let revoked: RevokedPayload =
                    serde_json::from_value(payload).map_err(|_| SetError::InvalidRequest)?;
                (
                    revoked.grant_id,
                    GrantEvent::Revoked {
                        vendor_revoke: revoked.vendor_revoke,
                    },
                )
            }
            _ => return Err(SetError::InvalidRequest),
        };
        Ok(SecurityEvent {
            jti,
            seq,
            iat,
            grant_id,
            event,
        })
    }
}

#[cfg(test)]
mod test;
