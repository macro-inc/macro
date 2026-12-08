//! What signs Macro's client assertions and DPoP proofs: a [`Signer`], one
//! P-256 key per calling service. Hosted services use a KMS key (Macro's
//! connectors outbound implements it); local runs and tests use
//! [`LocalSigner`].

use p256::PublicKey;
use p256::ecdsa::{Signature, SigningKey};
use p256::pkcs8::DecodePrivateKey as _;

use crate::jose::Jwk;

/// A signer that couldn't sign.
#[derive(Debug, thiserror::Error)]
pub enum SignError {
    /// The signature isn't a DER ECDSA P-256 signature.
    #[error("the signature is not a DER ECDSA P-256 signature")]
    Der,
    /// The header or claims didn't serialize.
    #[error("the JWS did not serialize")]
    Encode,
    /// The signer itself failed (e.g. KMS was unreachable). The message
    /// names the failure, never key material.
    #[error("the signer failed: {0}")]
    Failed(String),
}

/// One ES256 key that signs this client's JWSs.
///
/// `#[async_trait]`: held as `Arc<dyn Signer>`.
#[async_trait::async_trait]
pub trait Signer: Send + Sync {
    /// The `kid` the connector's client registration pins the key under.
    fn kid(&self) -> &str;

    /// The key's public half (DPoP's `jwk` header, its thumbprint the
    /// tokens' `cnf.jkt`).
    fn public_jwk(&self) -> &Jwk;

    /// The ES256 signature of `signing_input` (SHA-256, then ECDSA): `r || s`,
    /// 32 bytes each.
    async fn sign(&self, signing_input: &[u8]) -> Result<[u8; 64], SignError>;
}

/// A DER ECDSA P-256 signature (what KMS `Sign` returns) as the JWS
/// `r || s`.
pub fn der_signature_to_raw(der: &[u8]) -> Result<[u8; 64], SignError> {
    let signature = Signature::from_der(der).map_err(|_| SignError::Der)?;
    Ok(raw(&signature))
}

fn raw(signature: &Signature) -> [u8; 64] {
    let mut out = [0u8; 64];
    out.copy_from_slice(&signature.to_bytes());
    out
}

/// A P-256 key in memory, from a PKCS#8 PEM: local runs and tests only.
pub struct LocalSigner {
    kid: String,
    key: SigningKey,
    jwk: Jwk,
}

/// A PEM that isn't a P-256 PKCS#8 private key, or an empty kid.
#[derive(Debug, thiserror::Error)]
#[error("not a P-256 PKCS#8 private key with a kid")]
pub struct KeyError;

impl LocalSigner {
    /// The signer for `pem`, naming itself `kid`.
    pub fn from_pkcs8_pem(kid: impl Into<String>, pem: &str) -> Result<Self, KeyError> {
        let key = SigningKey::from_pkcs8_pem(pem).map_err(|_| KeyError)?;
        LocalSigner::from_key(kid, key)
    }

    /// The signer for `key`, naming itself `kid`.
    pub fn from_key(kid: impl Into<String>, key: SigningKey) -> Result<Self, KeyError> {
        let kid = kid.into();
        if kid.is_empty() {
            return Err(KeyError);
        }
        let public = PublicKey::from(key.verifying_key());
        let jwk = Jwk::from_public_key(&public).with_kid(kid.clone());
        Ok(LocalSigner { kid, key, jwk })
    }

    /// A fresh random key: tests.
    pub fn generate(kid: impl Into<String>) -> Result<Self, KeyError> {
        let bytes: [u8; 32] = rand::random();
        let key = SigningKey::from_slice(&bytes).map_err(|_| KeyError)?;
        LocalSigner::from_key(kid, key)
    }
}

impl std::fmt::Debug for LocalSigner {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LocalSigner")
            .field("kid", &self.kid)
            .finish_non_exhaustive()
    }
}

#[async_trait::async_trait]
impl Signer for LocalSigner {
    fn kid(&self) -> &str {
        &self.kid
    }

    fn public_jwk(&self) -> &Jwk {
        &self.jwk
    }

    async fn sign(&self, signing_input: &[u8]) -> Result<[u8; 64], SignError> {
        let signature: Signature = p256::ecdsa::signature::Signer::sign(&self.key, signing_input);
        Ok(raw(&signature))
    }
}
