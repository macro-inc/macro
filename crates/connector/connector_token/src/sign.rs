//! Minting: the JWS over a [`Signer`].

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use p256::ecdsa::{Signature, SigningKey};
use p256::pkcs8::DecodePrivateKey;
use serde::Serialize;

use crate::claims::{Claims, MAX_LIFETIME_SECS};
use crate::keys::KeyError;

/// Signs a JWS signing input (`base64url(header) "." base64url(claims)`)
/// with ECDSA P-256 over SHA-256.
///
/// [`PemSigner`] holds the key in memory (local runs and tests). A KMS
/// signer calls `Sign` with `SigningAlgorithm::EcdsaSha256` and
/// `MessageType::Raw` on the signing input; KMS answers a DER signature,
/// which [`der_signature_to_raw`] converts.
pub trait Signer: Send + Sync {
    /// The `kid` the verifier finds the public key by.
    fn kid(&self) -> &str;
    /// The JWS signature of `signing_input`: `r || s`, 32 bytes each.
    fn sign(
        &self,
        signing_input: &[u8],
    ) -> impl std::future::Future<Output = Result<[u8; 64], SignError>> + Send;
}

/// A signer that couldn't sign.
#[derive(Debug, thiserror::Error)]
pub enum SignError {
    /// The signature isn't a DER ECDSA P-256 signature.
    #[error("the signature is not a DER ECDSA P-256 signature")]
    Der,
    /// The signer itself failed (e.g. KMS was unreachable).
    #[error("the signer failed: {0:?}")]
    Internal(rootcause::Report),
}

/// A token that couldn't be minted.
#[derive(Debug, thiserror::Error)]
pub enum MintError {
    /// A lifetime of zero or over [`MAX_LIFETIME_SECS`].
    #[error("a connector token lives 1 to {MAX_LIFETIME_SECS} seconds")]
    Lifetime,
    /// A required value is empty.
    #[error("the {0} is empty")]
    Empty(&'static str),
    /// The signer failed.
    #[error(transparent)]
    Sign(#[from] SignError),
    /// The header or claims didn't serialize.
    #[error("the token did not serialize")]
    Encode,
}

/// The JOSE header of every connector token.
#[derive(Serialize)]
struct Header<'a> {
    alg: &'static str,
    typ: &'static str,
    kid: &'a str,
}

/// The compact JWS for `claims`, signed by `signer`.
pub async fn mint<S: Signer>(signer: &S, claims: &Claims) -> Result<String, MintError> {
    if claims
        .lifetime()
        .is_none_or(|life| life > MAX_LIFETIME_SECS)
    {
        return Err(MintError::Lifetime);
    }
    if signer.kid().is_empty() {
        return Err(MintError::Empty("kid"));
    }
    let header = Header {
        alg: crate::ALGORITHM,
        typ: "JWT",
        kid: signer.kid(),
    };
    let header = serde_json::to_vec(&header).map_err(|_| MintError::Encode)?;
    let claims = serde_json::to_vec(claims).map_err(|_| MintError::Encode)?;
    let input = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(header),
        URL_SAFE_NO_PAD.encode(claims)
    );
    let signature = signer.sign(input.as_bytes()).await?;
    Ok(format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature)))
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

/// A [`Signer`] over a P-256 private key in memory, from a PKCS#8 PEM. For
/// local runs and tests; hosted signers keep the key in KMS.
pub struct PemSigner {
    kid: String,
    key: SigningKey,
}

impl PemSigner {
    /// The signer for the PKCS#8 PEM `pem`, naming itself `kid`.
    pub fn from_pkcs8_pem(kid: impl Into<String>, pem: &str) -> Result<Self, KeyError> {
        let kid = kid.into();
        if kid.is_empty() {
            return Err(KeyError::EmptyKid);
        }
        let key = SigningKey::from_pkcs8_pem(pem).map_err(|_| KeyError::Private)?;
        Ok(PemSigner { kid, key })
    }
}

impl std::fmt::Debug for PemSigner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PemSigner")
            .field("kid", &self.kid)
            .finish_non_exhaustive()
    }
}

impl Signer for PemSigner {
    fn kid(&self) -> &str {
        &self.kid
    }

    async fn sign(&self, signing_input: &[u8]) -> Result<[u8; 64], SignError> {
        let signature: Signature = p256::ecdsa::signature::Signer::sign(&self.key, signing_input);
        Ok(raw(&signature))
    }
}
