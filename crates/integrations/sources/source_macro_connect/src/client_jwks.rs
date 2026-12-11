//! The public keys Macro publishes as the connector service's OAuth client
//! (`GET /connectors/jwks.json`, the client's `jwks_uri`, served by
//! [`routes`](crate::routes)), and the startup
//! check that the connector takes Macro's signed login.
//!
//! The connector reads Macro's client keys from that URL instead of pinning
//! them, so a key is added or rotated by publishing it here and deploying
//! (see `crates/integrations/connector_client/AGENTS.md`). Every published
//! key is a KMS key (ECC_NIST_P256, SIGN_VERIFY) whose public half is read
//! once at startup; its `kid` is the bare key id, exactly as
//! [`KmsSigner`](super::signing::KmsSigner) names it.

use super::ConnectorAccess;
use connector_client::jose::Jwk;
use macro_kms::{AwsKms, KmsError, KmsKeyId};
use p256::pkcs8::DecodePublicKey as _;
use rootcause::Report;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// One public key Macro signs with as the connector's client: a P-256
/// key's public members only.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct ClientJwk {
    /// `EC`.
    pub kty: String,
    /// `P-256`.
    pub crv: String,
    /// The x coordinate, base64url.
    pub x: String,
    /// The y coordinate, base64url.
    pub y: String,
    /// The bare KMS key id, exactly as the signer names it in its tokens.
    pub kid: String,
    /// `sig`.
    #[serde(rename = "use")]
    pub key_use: String,
    /// `ES256`.
    pub alg: String,
}

/// Every key Macro may sign with as the connector's client, current and
/// rotating, which the connector reads from its `jwks_uri`.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct ClientJwks {
    /// The keys.
    pub keys: Vec<ClientJwk>,
}

/// Where a key's public half is read: KMS (`kms:GetPublicKey`).
#[async_trait::async_trait]
pub trait PublicKeys: Send + Sync {
    /// The key's SubjectPublicKeyInfo DER and its bare id.
    async fn public_key(&self, key: &KmsKeyId) -> Result<(Vec<u8>, String), KmsError>;
}

#[async_trait::async_trait]
impl PublicKeys for AwsKms {
    async fn public_key(&self, key: &KmsKeyId) -> Result<(Vec<u8>, String), KmsError> {
        AwsKms::public_key(self, key).await
    }
}

/// The published set for `key_ids` (ids or ARNs), each read from `kms`.
/// Any key that can't be read, or isn't P-256, fails the whole set: a
/// partial set would let the connector refuse a key Macro signs with.
#[tracing::instrument(name = "connector.client_jwks", skip_all, fields(keys = key_ids.len()), err)]
pub async fn client_jwks(kms: &dyn PublicKeys, key_ids: &[String]) -> Result<ClientJwks, Report> {
    let mut keys = Vec::with_capacity(key_ids.len());
    for key_id in key_ids {
        let key = KmsKeyId::new(key_id.clone())
            .map_err(|error| rootcause::report!("`{key_id}` is not a KMS key id: {error}"))?;
        let (der, kid) = kms.public_key(&key).await.map_err(|error| {
            rootcause::report!("could not read the public half of client key `{key_id}`: {error}")
        })?;
        let public = p256::PublicKey::from_public_key_der(&der)
            .map_err(|_| rootcause::report!("client key `{key_id}` is not a P-256 key"))?;
        let jwk = Jwk::from_public_key(&public);
        keys.push(ClientJwk {
            kty: jwk.kty,
            crv: jwk.crv,
            x: jwk.x,
            y: jwk.y,
            kid,
            key_use: "sig".to_owned(),
            alg: "ES256".to_owned(),
        });
    }
    Ok(ClientJwks { keys })
}

/// [`client_jwks`] read from this process's KMS.
pub async fn client_jwks_from_kms(key_ids: &[String]) -> Result<ClientJwks, Report> {
    let kms = AwsKms::new(&macro_aws_config::get_macro_aws_config().await);
    client_jwks(&kms, key_ids).await
}

/// The startup check that the connector takes Macro's signed login.
#[derive(Clone)]
pub struct ConnectorLoginCheck {
    access: Arc<ConnectorAccess>,
}

impl ConnectorLoginCheck {
    /// The check over Macro's access to the connector.
    pub fn new(access: Arc<ConnectorAccess>) -> Self {
        Self { access }
    }

    /// One real signed login (a client-credentials catalog token). A refusal
    /// is logged as an error naming the signing key's `kid` and the
    /// connector's answer, so a key or JWKS mistake shows at deploy, not on
    /// a user's first connect. Never fails the caller, and turns nothing on.
    #[tracing::instrument(name = "connector.login_check", skip_all, fields(kid = %self.access.config().signer.kid(), outcome = tracing::field::Empty))]
    pub async fn run(&self) -> bool {
        let kid = self.access.config().signer.kid().to_owned();
        match self.access.check_login().await {
            Ok(()) => {
                tracing::Span::current().record("outcome", "ok");
                tracing::info!(kid, "the connector took Macro's signed client login");
                true
            }
            Err(error) => {
                tracing::Span::current().record("outcome", "refused");
                tracing::error!(
                    kid,
                    error = ?error,
                    "the connector refused Macro's signed client login: check that this key id is published at /connectors/jwks.json and the connector reads it"
                );
                false
            }
        }
    }
}
