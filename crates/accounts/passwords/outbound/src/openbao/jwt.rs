//! The short-lived JWTs DSS presents to OpenBao's JWT mounts: one RS256 key and
//! issuer for the team, lifecycle and provisioner roles.
use chrono::Utc;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use passwords_core::models::{Error, TeamId};
use rsa::pkcs8::{DecodePrivateKey, EncodePublicKey, LineEnding};
use serde::Serialize;

/// Lifetime of every login JWT. The roles disable clock leeway.
const LIFETIME_SECONDS: i64 = 60;

pub(crate) struct JwtSigner {
    issuer: String,
    key: EncodingKey,
}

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

impl JwtSigner {
    /// An RSA private key PEM (PKCS#1 or PKCS#8).
    pub(crate) fn new(issuer: String, signing_key: &str) -> Result<Self, Error> {
        let key = EncodingKey::from_rsa_pem(signing_key.as_bytes()).map_err(|_| Error::Invalid)?;
        Ok(Self { issuer, key })
    }

    pub(crate) fn issuer(&self) -> &str {
        &self.issuer
    }

    /// `team` binds the token to one team's roles; the provisioner's has none.
    pub(crate) fn sign(
        &self,
        subject: &str,
        audience: &str,
        team: Option<TeamId>,
        audit_id: &str,
    ) -> Result<openbao_client::SecretString, Error> {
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
        let jwt = jsonwebtoken::encode(&Header::new(Algorithm::RS256), &claims, &self.key)
            .map_err(|_| Error::Unavailable)?;
        Ok(openbao_client::SecretString::new(jwt))
    }
}

/// The SPKI public key PEM of an RSA private key PEM, as `openssl pkey -pubout`
/// writes it, without the trailing newline OpenBao strips from stored keys.
pub(crate) fn public_key_pem(signing_key: &str) -> Result<String, Error> {
    let private = rsa::RsaPrivateKey::from_pkcs8_pem(signing_key)
        .or_else(|_| {
            use rsa::pkcs1::DecodeRsaPrivateKey;
            rsa::RsaPrivateKey::from_pkcs1_pem(signing_key)
        })
        .map_err(|_| Error::Invalid)?;
    let public = rsa::RsaPublicKey::from(&private)
        .to_public_key_pem(LineEnding::LF)
        .map_err(|_| Error::Invalid)?;
    Ok(public.trim().to_owned())
}
