//! The two JWSs this client signs: `private_key_jwt` client assertions
//! (RFC 7523 as updated by RFC 10070) and DPoP proofs (RFC 9449), plus the
//! server nonces DPoP proofs echo.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use url::{Position, Url};

use crate::jose::{self, Jwk};
use crate::signer::{SignError, Signer};

/// `client_assertion_type` for `private_key_jwt`.
pub const ASSERTION_TYPE: &str = "urn:ietf:params:oauth:client-assertion-type:jwt-bearer";

/// How long an assertion lives: within the connector's 60 s cap.
const ASSERTION_LIFETIME_SECS: u64 = 60;

/// Who a resource request acts for, recorded in the DPoP proof for the
/// connector's audit only (RFC 9449 §4.2 allows extra claims). Never used
/// to authorize.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Actor {
    /// The agent making the call: `act.sub = agent:<id>`.
    pub agent_id: Option<String>,
    /// The agent session.
    pub session_id: Option<String>,
    /// The routine run.
    pub routine_id: Option<String>,
}

/// Seconds since the Unix epoch.
pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[derive(Serialize)]
struct AssertionHeader<'a> {
    alg: &'static str,
    typ: &'static str,
    kid: &'a str,
}

#[derive(Serialize)]
struct AssertionClaims<'a> {
    iss: &'a str,
    sub: &'a str,
    aud: &'a str,
    iat: u64,
    exp: u64,
    jti: String,
}

/// A client assertion for `client_id`, for the connector `issuer` (the
/// issuer string exactly, never an endpoint).
pub async fn client_assertion(
    signer: &dyn Signer,
    client_id: &str,
    issuer: &str,
) -> Result<String, SignError> {
    let iat = now();
    let header = AssertionHeader {
        alg: jose::ALG,
        typ: "JWT",
        kid: signer.kid(),
    };
    let claims = AssertionClaims {
        iss: client_id,
        sub: client_id,
        aud: issuer,
        iat,
        exp: iat + ASSERTION_LIFETIME_SECS,
        jti: jose::random_b64(16),
    };
    jose::sign(signer, &header, &claims).await
}

#[derive(Serialize)]
struct ProofHeader {
    typ: &'static str,
    alg: &'static str,
    jwk: Jwk,
}

#[derive(Serialize)]
struct Act {
    sub: String,
}

#[derive(Serialize)]
struct ProofClaims<'a> {
    jti: String,
    htm: &'a str,
    htu: String,
    iat: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    nonce: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ath: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    act: Option<Act>,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    routine_id: Option<&'a str>,
}

/// `url` as DPoP's `htu`: scheme, host and path, no query or fragment.
pub fn htu(url: &Url) -> String {
    url[..Position::AfterPath].to_owned()
}

/// A DPoP proof for `method` on `url`. `access_token` adds `ath` (resource
/// requests); `nonce` is the server's latest for the origin.
pub async fn dpop_proof(
    signer: &dyn Signer,
    method: &http::Method,
    url: &Url,
    access_token: Option<&str>,
    nonce: Option<&str>,
    actor: &Actor,
) -> Result<String, SignError> {
    let header = ProofHeader {
        typ: "dpop+jwt",
        alg: jose::ALG,
        jwk: signer.public_jwk().bare(),
    };
    let claims = ProofClaims {
        jti: jose::random_b64(16),
        htm: method.as_str(),
        htu: htu(url),
        iat: now(),
        nonce,
        ath: access_token.map(|token| jose::sha256_b64(token.as_bytes())),
        act: actor.agent_id.as_ref().map(|id| Act {
            sub: format!("agent:{id}"),
        }),
        session_id: actor.session_id.as_deref(),
        routine_id: actor.routine_id.as_deref(),
    };
    jose::sign(signer, &header, &claims).await
}

/// The latest DPoP nonce each origin gave (RFC 9449 §8/§9): any answer may
/// carry a fresh one, and the next proof to that origin echoes it.
#[derive(Debug, Default)]
pub struct Nonces(Mutex<HashMap<String, String>>);

/// The header a DPoP proof goes in.
pub const DPOP_HEADER: &str = "dpop";

/// The header a server nonce comes in.
pub const DPOP_NONCE: &str = "dpop-nonce";

impl Nonces {
    /// The latest nonce for `url`'s origin.
    pub fn get(&self, url: &Url) -> Option<String> {
        let nonces = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        nonces.get(&url.origin().ascii_serialization()).cloned()
    }

    /// Keeps the nonce in `headers`, if any, for `url`'s origin. Says
    /// whether there was one.
    pub fn observe(&self, url: &Url, headers: &http::HeaderMap) -> bool {
        let Some(nonce) = headers
            .get(DPOP_NONCE)
            .and_then(|value| value.to_str().ok())
            .filter(|nonce| !nonce.is_empty())
        else {
            return false;
        };
        let mut nonces = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        nonces.insert(url.origin().ascii_serialization(), nonce.to_owned());
        true
    }
}
