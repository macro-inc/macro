//! Verifying: the connector service's side.

use std::collections::HashMap;

use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use serde::Deserialize;
use uuid::Uuid;

use crate::claims::{Claims, MAX_LIFETIME_SECS};
use crate::keys::{KeyError, PublicKey};

/// How far the minter's clock may be ahead of the verifier's (`iat` in the
/// future), and how long past `exp` a token still passes.
pub const CLOCK_SKEW_SECS: u64 = 30;

/// Why a token was refused. Never quotes the token or a claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum VerifyError {
    /// Not a compact JWS with a JSON header and the claims of a connector
    /// token (missing or mistyped `iat`, `exp` or `jti`, `exp` not after
    /// `iat`).
    #[error("the token is malformed")]
    Malformed,
    /// Any `alg` but ES256 (including `none` and HMAC).
    #[error("the token's algorithm is not ES256")]
    Algorithm,
    /// No `kid` header.
    #[error("the token has no key ID")]
    MissingKid,
    /// A `kid` the verifier has no key for.
    #[error("the token's key ID is unknown")]
    UnknownKid,
    /// The signature doesn't verify with the `kid`'s key.
    #[error("the token's signature is invalid")]
    Signature,
    /// `aud` missing or not this deployment's.
    #[error("the token is for another audience")]
    Audience,
    /// `iss` missing or not the configured issuer.
    #[error("the token is from another issuer")]
    Issuer,
    /// `sub` missing or not a Macro user ID.
    #[error("the token names no valid Macro user")]
    Subject,
    /// Past `exp` (plus [`CLOCK_SKEW_SECS`]).
    #[error("the token is expired")]
    Expired,
    /// `iat` more than [`CLOCK_SKEW_SECS`] in the future.
    #[error("the token is issued in the future")]
    IssuedInFuture,
    /// `exp - iat` over [`MAX_LIFETIME_SECS`].
    #[error("the token lives longer than {MAX_LIFETIME_SECS} seconds")]
    Lifetime,
}

/// Which subjects (the lowercased `macro|<email>`) a restricted key may
/// verify tokens for ([`Verifier::restrict_kids`]).
pub type SubjectRule = fn(&str) -> bool;

/// Verifies connector tokens: ES256 only, against its keys by `kid`, its
/// issuer and audience, and the lifetime rules.
#[derive(Clone)]
pub struct Verifier {
    issuer: String,
    audience: String,
    keys: HashMap<String, DecodingKey>,
    /// Kids starting with `.0` verify only subjects `.1` accepts.
    restricted: Vec<(String, SubjectRule)>,
}

impl std::fmt::Debug for Verifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut kids: Vec<&str> = self.kids().collect();
        kids.sort_unstable();
        f.debug_struct("Verifier")
            .field("issuer", &self.issuer)
            .field("audience", &self.audience)
            .field("kids", &kids)
            .field(
                "restricted_kid_prefixes",
                &self.restricted.iter().map(|(p, _)| p).collect::<Vec<_>>(),
            )
            .finish()
    }
}

/// The claims as they arrive: every field optional, so a missing one is
/// named by the check that needs it, not by serde.
#[derive(Deserialize)]
struct RawClaims {
    iss: Option<String>,
    sub: Option<String>,
    /// A string or (refused below) an array.
    aud: Option<serde_json::Value>,
    iat: Option<u64>,
    exp: Option<u64>,
    jti: Option<Uuid>,
    #[serde(default)]
    agent_id: Option<Uuid>,
    #[serde(default)]
    agent_session_id: Option<Uuid>,
    #[serde(default)]
    routine_id: Option<Uuid>,
}

impl Verifier {
    /// A verifier for tokens from `issuer` to `audience`, signed by any of
    /// `keys`. Refuses an empty issuer or audience, no keys, an empty or
    /// repeated `kid`, and a key that isn't a P-256 SPKI PEM.
    pub fn new(
        issuer: impl Into<String>,
        audience: impl Into<String>,
        keys: &[PublicKey],
    ) -> Result<Self, KeyError> {
        let (issuer, audience) = (issuer.into(), audience.into());
        if issuer.is_empty() {
            return Err(KeyError::Empty("issuer"));
        }
        if audience.is_empty() {
            return Err(KeyError::Empty("audience"));
        }
        if keys.is_empty() {
            return Err(KeyError::NoKeys);
        }
        let mut by_kid = HashMap::with_capacity(keys.len());
        for key in keys {
            if key.kid.is_empty() {
                return Err(KeyError::EmptyKid);
            }
            // Parse with p256 first: jsonwebtoken accepts any EC PEM here
            // and would fail only at verification.
            <p256::PublicKey as p256::pkcs8::DecodePublicKey>::from_public_key_pem(&key.pem)
                .map_err(|_| KeyError::Public {
                    kid: key.kid.clone(),
                })?;
            let decoding =
                DecodingKey::from_ec_pem(key.pem.as_bytes()).map_err(|_| KeyError::Public {
                    kid: key.kid.clone(),
                })?;
            if by_kid.insert(key.kid.clone(), decoding).is_some() {
                return Err(KeyError::DuplicateKid(key.kid.clone()));
            }
        }
        Ok(Verifier {
            issuer,
            audience,
            keys: by_kid,
            restricted: Vec::new(),
        })
    }

    /// Restricts the keys whose `kid` starts with `prefix` to the subjects
    /// `allowed` accepts (given the lowercased `macro|<email>`): a token they
    /// sign for any other `sub` is refused as [`VerifyError::Subject`]. Other
    /// keys are unaffected.
    #[must_use]
    pub fn restrict_kids(mut self, prefix: impl Into<String>, allowed: SubjectRule) -> Self {
        self.restricted.push((prefix.into(), allowed));
        self
    }

    /// The `kid`s it trusts.
    pub fn kids(&self) -> impl Iterator<Item = &str> {
        self.keys.keys().map(String::as_str)
    }

    /// The token's claims, if it passes every check at `now` (seconds since
    /// the Unix epoch).
    pub fn verify(&self, token: &str, now: u64) -> Result<Claims, VerifyError> {
        let header = jsonwebtoken::decode_header(token).map_err(|_| header_refusal(token))?;
        if header.alg != Algorithm::ES256 {
            return Err(VerifyError::Algorithm);
        }
        let kid = header.kid.ok_or(VerifyError::MissingKid)?;
        let key = self.keys.get(&kid).ok_or(VerifyError::UnknownKid)?;

        let mut validation = Validation::new(Algorithm::ES256);
        // Times are checked below against `now`, not the system clock.
        validation.validate_exp = false;
        validation.validate_nbf = false;
        validation.leeway = 0;
        validation.set_required_spec_claims(&["iss", "sub", "aud", "exp"]);
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(&[&self.audience]);

        let raw = jsonwebtoken::decode::<RawClaims>(token, key, &validation)
            .map_err(|e| refusal(e.kind()))?
            .claims;
        self.check(&kid, raw, now)
    }

    fn check(&self, kid: &str, raw: RawClaims, now: u64) -> Result<Claims, VerifyError> {
        // jsonwebtoken checked these; only a string `aud` (one audience)
        // and `iss` equal to ours pass here.
        let iss = raw.iss.filter(|iss| *iss == self.issuer);
        let iss = iss.ok_or(VerifyError::Issuer)?;
        let aud = match raw.aud {
            Some(serde_json::Value::String(aud)) if aud == self.audience => aud,
            _ => return Err(VerifyError::Audience),
        };
        let sub = raw.sub.ok_or(VerifyError::Subject)?;
        let sub = MacroUserIdStr::parse_from_str(&sub)
            .map(CowLike::into_owned)
            .map_err(|_| VerifyError::Subject)?;
        let subject = sub.to_string();
        let refused = self
            .restricted
            .iter()
            .any(|(prefix, allowed)| kid.starts_with(prefix.as_str()) && !allowed(&subject));
        if refused {
            return Err(VerifyError::Subject);
        }
        let (Some(iat), Some(exp), Some(jti)) = (raw.iat, raw.exp, raw.jti) else {
            return Err(VerifyError::Malformed);
        };
        let lifetime = exp.checked_sub(iat).filter(|life| *life > 0);
        let lifetime = lifetime.ok_or(VerifyError::Malformed)?;
        if lifetime > MAX_LIFETIME_SECS {
            return Err(VerifyError::Lifetime);
        }
        if iat > now.saturating_add(CLOCK_SKEW_SECS) {
            return Err(VerifyError::IssuedInFuture);
        }
        if now >= exp.saturating_add(CLOCK_SKEW_SECS) {
            return Err(VerifyError::Expired);
        }
        Ok(Claims {
            iss,
            sub,
            aud,
            iat,
            exp,
            jti,
            agent_id: raw.agent_id,
            agent_session_id: raw.agent_session_id,
            routine_id: raw.routine_id,
        })
    }
}

/// Why a header jsonwebtoken couldn't read was refused: `Algorithm` when it
/// names an `alg` jsonwebtoken doesn't know (e.g. `none`), else `Malformed`.
fn header_refusal(token: &str) -> VerifyError {
    use base64::Engine;
    let names_alg = token
        .split('.')
        .next()
        .and_then(|header| {
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(header)
                .ok()
        })
        .and_then(|json| serde_json::from_slice::<serde_json::Value>(&json).ok())
        .is_some_and(|header| header.get("alg").is_some_and(serde_json::Value::is_string));
    if names_alg {
        VerifyError::Algorithm
    } else {
        VerifyError::Malformed
    }
}

fn refusal(kind: &jsonwebtoken::errors::ErrorKind) -> VerifyError {
    use jsonwebtoken::errors::ErrorKind as K;
    match kind {
        K::InvalidSignature | K::InvalidEcdsaKey => VerifyError::Signature,
        K::InvalidAlgorithm | K::MissingAlgorithm | K::InvalidAlgorithmName => {
            VerifyError::Algorithm
        }
        K::InvalidAudience => VerifyError::Audience,
        K::InvalidIssuer => VerifyError::Issuer,
        K::InvalidSubject => VerifyError::Subject,
        K::MissingRequiredClaim(claim) => match claim.as_str() {
            "aud" => VerifyError::Audience,
            "iss" => VerifyError::Issuer,
            "sub" => VerifyError::Subject,
            _ => VerifyError::Malformed,
        },
        _ => VerifyError::Malformed,
    }
}
