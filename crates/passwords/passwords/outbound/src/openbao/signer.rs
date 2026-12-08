//! ES256 signing of every OpenBao login JWT: the team, lifecycle and
//! provisioner roles all trust one key and issuer. The private key never leaves
//! its signer: deployed and local services sign through KMS, and only tests
//! hold a key in memory.
use async_trait::async_trait;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::Utc;
use p256::pkcs8::{DecodePublicKey, EncodePublicKey, LineEnding};
use passwords_core::models::TeamId;
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::OnceCell;

mod kms;
mod local;

pub use kms::{KmsJwtSigner, KmsKeyId, KmsKeyIdError};
pub use local::LocalJwtSigner;

/// A signing failure. Carries no key material or provider message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SignError {
    /// The signer could not be reached or refused the request.
    #[error("JWT signer unavailable")]
    Unavailable,
    /// The signer answered with something that is not a P-256 ECDSA signature.
    #[error("JWT signer returned an invalid signature")]
    InvalidSignature,
    /// The key could not be parsed, or is not a P-256 key.
    #[error("invalid JWT signing key")]
    InvalidKey,
}

/// Signs the JWS signing input of an ES256 JWT. `#[async_trait]` because the
/// provider holds it as `Arc<dyn JwtSigner>`.
#[async_trait]
pub trait JwtSigner: Send + Sync {
    /// Short fixed name recorded on spans (`kms`, `local`).
    fn kind(&self) -> &'static str;

    /// ES256 signature over `signing_input`, as the 64-byte `r || s` a JWS carries.
    async fn sign(&self, signing_input: &[u8]) -> Result<[u8; 64], SignError>;

    /// The key's public half as DER `SubjectPublicKeyInfo`.
    async fn public_key_der(&self) -> Result<Vec<u8>, SignError>;
}

/// The only algorithm the JWT mounts accept from this signer.
pub(crate) const ALGORITHM: &str = "ES256";

/// Lifetime of every login JWT. The roles disable clock leeway.
const LIFETIME_SECONDS: i64 = 60;

#[derive(Serialize)]
struct Claims<'a> {
    iss: &'a str,
    sub: &'a str,
    aud: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    team_id: Option<String>,
    iat: i64,
    exp: i64,
    audit_id: &'a str,
}

/// The login JWTs DSS presents to OpenBao's JWT mounts. The provider and the
/// in-DSS provisioner share one instance, so there is one key and issuer.
pub struct LoginSigner {
    issuer: String,
    key: Arc<dyn JwtSigner>,
    public_key: OnceCell<String>,
}

impl LoginSigner {
    /// `issuer` is the `iss` every JWT mount binds; `key` signs.
    pub fn new(issuer: String, key: Arc<dyn JwtSigner>) -> Self {
        Self {
            issuer,
            key,
            public_key: OnceCell::new(),
        }
    }

    pub(crate) fn issuer(&self) -> &str {
        &self.issuer
    }

    /// `team` binds the token to one team's roles; the provisioner's has none.
    pub(crate) async fn sign(
        &self,
        subject: &str,
        audience: &str,
        team: Option<TeamId>,
        audit_id: &str,
    ) -> Result<openbao_client::SecretString, SignError> {
        let now = Utc::now().timestamp();
        let claims = Claims {
            iss: &self.issuer,
            sub: subject,
            aud: audience,
            team_id: team.map(|team| team.0.to_string()),
            iat: now,
            exp: now + LIFETIME_SECONDS,
            audit_id,
        };
        let jwt = es256_jwt(self.key.as_ref(), &claims).await?;
        Ok(openbao_client::SecretString::new(jwt))
    }

    /// The SPKI public key PEM that each team's JWT config pins, as `openssl
    /// pkey -pubout` writes it, without the trailing newline OpenBao strips
    /// from stored keys. Read from the signer once, on first use.
    pub(crate) async fn public_key_pem(&self) -> Result<&str, SignError> {
        let pem = self
            .public_key
            .get_or_try_init(|| async {
                let der = self.key.public_key_der().await?;
                let key = p256::PublicKey::from_public_key_der(&der)
                    .map_err(|_| SignError::InvalidKey)?;
                let pem = key
                    .to_public_key_pem(LineEnding::LF)
                    .map_err(|_| SignError::InvalidKey)?;
                Ok::<_, SignError>(pem.trim().to_owned())
            })
            .await?;
        Ok(pem)
    }
}

/// Converts a DER `ECDSA-Sig-Value` (what KMS returns) into JWS `r || s`, each
/// left-padded to 32 bytes, with `s` normalized to the low half of the order.
pub(crate) fn der_to_raw(der: &[u8]) -> Result<[u8; 64], SignError> {
    let signature =
        p256::ecdsa::Signature::from_der(der).map_err(|_| SignError::InvalidSignature)?;
    let signature = signature.normalize_s().unwrap_or(signature);
    let mut raw = [0u8; 64];
    raw.copy_from_slice(&signature.to_bytes());
    Ok(raw)
}

/// Builds `header.claims.signature` with header `{"alg":"ES256","typ":"JWT"}`.
#[tracing::instrument(
    skip_all,
    err,
    name = "passwords.jwt.sign",
    fields(signer = signer.kind(), outcome = tracing::field::Empty)
)]
pub(crate) async fn es256_jwt<Claims: Serialize>(
    signer: &dyn JwtSigner,
    claims: &Claims,
) -> Result<String, SignError> {
    let span = tracing::Span::current();
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"ES256","typ":"JWT"}"#);
    let claims = serde_json::to_vec(claims).map_err(|_| SignError::Unavailable)?;
    let signing_input = format!("{header}.{}", URL_SAFE_NO_PAD.encode(claims));

    match signer.sign(signing_input.as_bytes()).await {
        Ok(signature) => {
            span.record("outcome", "signed");
            Ok(format!(
                "{signing_input}.{}",
                URL_SAFE_NO_PAD.encode(signature)
            ))
        }
        Err(error) => {
            span.record("outcome", "failed");
            Err(error)
        }
    }
}

#[cfg(test)]
mod test;
