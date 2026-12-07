//! The JOSE this client needs, ES256 only, around the libraries that do the
//! work: `p256` (keys, signatures), `jsonwebtoken` (verifying SETs, in
//! [`crate::set`]), `base64` and `sha2`. One piece stays here, because no
//! JOSE crate covers it: [`sign`], a compact JWS whose signature comes from
//! an async external [`Signer`] (KMS); `jsonwebtoken` signs only with key
//! material in process, synchronously.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use p256::PublicKey;
use p256::elliptic_curve::sec1::ToEncodedPoint;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::signer::{SignError, Signer};

/// The one algorithm: ES256 (RFC 7518 §3.4).
pub const ALG: &str = "ES256";

/// A P-256 public key as a JWK (RFC 7517/7518 §6.2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Jwk {
    /// `EC`.
    pub kty: String,
    /// `P-256`.
    pub crv: String,
    /// The x coordinate, base64url.
    pub x: String,
    /// The y coordinate, base64url.
    pub y: String,
    /// Its key id, in a key set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kid: Option<String>,
}

/// A JWK set (RFC 7517 §5).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JwkSet {
    /// The keys.
    pub keys: Vec<Jwk>,
}

/// Why a key or token was refused.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum JoseError {
    /// Not a P-256 public key.
    #[error("not a P-256 public JWK")]
    Key,
}

impl Jwk {
    /// The JWK of `key`, without a `kid`.
    pub fn from_public_key(key: &PublicKey) -> Self {
        let point = key.to_encoded_point(false);
        let coordinate = |bytes: Option<&p256::FieldBytes>| {
            bytes
                .map(|bytes| URL_SAFE_NO_PAD.encode(bytes))
                .unwrap_or_default()
        };
        Jwk {
            kty: "EC".into(),
            crv: "P-256".into(),
            x: coordinate(point.x()),
            y: coordinate(point.y()),
            kid: None,
        }
    }

    /// This JWK with `kid`.
    pub fn with_kid(mut self, kid: impl Into<String>) -> Self {
        self.kid = Some(kid.into());
        self
    }

    /// The public key, if this is a P-256 one.
    pub fn public_key(&self) -> Result<PublicKey, JoseError> {
        PublicKey::from_sec1_bytes(&self.sec1()?).map_err(|_| JoseError::Key)
    }

    /// The key as an uncompressed SEC1 point (`04 ‖ x ‖ y`), if it is a
    /// P-256 one.
    pub fn sec1(&self) -> Result<Vec<u8>, JoseError> {
        if self.kty != "EC" || self.crv != "P-256" {
            return Err(JoseError::Key);
        }
        let x = URL_SAFE_NO_PAD
            .decode(&self.x)
            .map_err(|_| JoseError::Key)?;
        let y = URL_SAFE_NO_PAD
            .decode(&self.y)
            .map_err(|_| JoseError::Key)?;
        if x.len() != 32 || y.len() != 32 {
            return Err(JoseError::Key);
        }
        Ok([&[0x04][..], &x, &y].concat())
    }

    /// This key without its `kid`, as a DPoP header carries it.
    pub(crate) fn bare(&self) -> Jwk {
        Jwk {
            kid: None,
            ..self.clone()
        }
    }
}

/// base64url of SHA-256 of `value` (DPoP's `ath`, PKCE's S256).
pub fn sha256_b64(value: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(value))
}

/// `n` random bytes, base64url: ids, states, verifiers.
pub(crate) fn random_b64(n: usize) -> String {
    let bytes: Vec<u8> = (0..n).map(|_| rand::random::<u8>()).collect();
    URL_SAFE_NO_PAD.encode(bytes)
}

/// The compact JWS of `header` and `claims`, signed by `signer`.
pub async fn sign<H: Serialize, C: Serialize>(
    signer: &dyn Signer,
    header: &H,
    claims: &C,
) -> Result<String, SignError> {
    let header = serde_json::to_vec(header).map_err(|_| SignError::Encode)?;
    let claims = serde_json::to_vec(claims).map_err(|_| SignError::Encode)?;
    let input = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(header),
        URL_SAFE_NO_PAD.encode(claims)
    );
    let signature = signer.sign(input.as_bytes()).await?;
    Ok(format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature)))
}

#[cfg(test)]
mod test;
