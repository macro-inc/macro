//! Opening Macro Connect's envelopes: a per-row KMS data key (encryption
//! context `{customer_id, connection_id}`, lowercase hyphenated UUIDs) and
//! AES-256-GCM with associated data `connect-grant-v1:{customer}:{connection}`
//! over `GrantData` JSON (`services/connect_api/src/outbound.rs` 510-721,
//! `src/domain.rs` 214-221). A DCR client's secret is sealed the same way
//! under the nil customer and a connection ID derived from its issuer and
//! redirect URI (`client_context`, `src/domain/oauth.rs`).

#[cfg(test)]
mod test;

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use connector_core::model::Secret;
use macro_kms::{
    AeadCiphertext, EncryptionContext, EnvelopeCipher, Kms, KmsKeyArn, Nonce, Purpose,
    SchemeVersion, SealedEnvelope,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::old::OldEnvelope;

/// Only used to label the context in `macro_kms`; the associated data is
/// Connect's own string, given whole.
const PURPOSE: Purpose = Purpose::new("connect-grant");
/// Connect's `encryption_version`, the only one it wrote.
const VERSION: SchemeVersion = SchemeVersion::new(1);
const CUSTOMER_KEY: &str = "customer_id";
const CONNECTION_KEY: &str = "connection_id";
const AAD_PREFIX: &str = "connect-grant-v1";

/// Connect's associated data for the envelope bound to (customer, connection).
pub fn grant_aad(customer: Uuid, connection: Uuid) -> Vec<u8> {
    format!("{AAD_PREFIX}:{customer}:{connection}").into_bytes()
}

/// Connect's KMS encryption context for the same binding.
pub fn kms_context(customer: Uuid, connection: Uuid) -> HashMap<String, String> {
    HashMap::from([
        (CUSTOMER_KEY.to_owned(), customer.to_string()),
        (CONNECTION_KEY.to_owned(), connection.to_string()),
    ])
}

/// Connect's `state_context`: the first 16 bytes of SHA-256(`s`) as a UUID,
/// the binding of everything not sealed under a real connection ID.
pub fn derived_id(s: &str) -> Uuid {
    let digest = Sha256::digest(s.as_bytes());
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    Uuid::from_bytes(bytes)
}

/// The binding of a DCR client's secret (`client_context`).
pub fn client_secret_binding(issuer: &str, redirect_uri: &str) -> (Uuid, Uuid) {
    (
        Uuid::nil(),
        derived_id(&format!("{issuer}\0{redirect_uri}")),
    )
}

/// Why an envelope didn't open. Never quotes the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OpenError {
    /// Not Connect's layout: an unknown version, a nonce that isn't 12
    /// bytes, a blank key ID, a ciphertext shorter than its tag.
    #[error("the envelope is malformed")]
    Malformed,
    /// KMS refused the data key (another context or key) or the tag didn't
    /// match (tampered, or bound to another row).
    #[error("the envelope doesn't open")]
    Refused,
    /// KMS was unavailable or throttled; a retry may succeed.
    #[error("KMS is unavailable")]
    Unavailable,
    /// It opened, but isn't `GrantData` JSON.
    #[error("the plaintext isn't GrantData")]
    BadPlaintext,
}

/// Connect's `GrantData`, opened. `Debug` never prints a token.
pub struct GrantData {
    /// The access token (an API key or a client secret rides here too).
    pub access_token: Secret,
    /// The refresh token, if the grant has one.
    pub refresh_token: Option<Secret>,
    /// `Bearer`, `api_key`, `bot` or `client_secret`.
    pub token_type: String,
    /// When the access token expires.
    pub expires_at: Option<DateTime<Utc>>,
    /// The scopes granted.
    pub scopes: Vec<String>,
}

impl std::fmt::Debug for GrantData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GrantData")
            .field("token_type", &self.token_type)
            .field("has_refresh_token", &self.refresh_token.is_some())
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct GrantJson {
    access_token: String,
    refresh_token: Option<String>,
    token_type: String,
    expires_at: Option<DateTime<Utc>>,
    #[serde(default)]
    scopes: Vec<String>,
}

/// Opens Connect's envelopes with the key each row recorded.
pub struct OldSeal<K> {
    cipher: EnvelopeCipher<K>,
}

impl<K: Kms> OldSeal<K> {
    /// Opens through `kms` (production: `AwsKms` with a key policy that lets
    /// the job decrypt under Connect's key).
    pub fn new(kms: K) -> Self {
        OldSeal {
            cipher: EnvelopeCipher::reader(kms),
        }
    }

    /// Opens a `grants` envelope bound to (`customer`, `connection`).
    pub async fn open_grant(
        &self,
        customer: Uuid,
        connection: Uuid,
        envelope: &OldEnvelope,
    ) -> Result<GrantData, OpenError> {
        self.open(customer, connection, envelope).await
    }

    /// Opens a DCR client's secret (sealed as `GrantData`, the secret in
    /// `access_token`).
    pub async fn open_client_secret(
        &self,
        issuer: &str,
        redirect_uri: &str,
        envelope: &OldEnvelope,
    ) -> Result<Secret, OpenError> {
        let (customer, binding) = client_secret_binding(issuer, redirect_uri);
        Ok(self.open(customer, binding, envelope).await?.access_token)
    }

    async fn open(
        &self,
        customer: Uuid,
        connection: Uuid,
        envelope: &OldEnvelope,
    ) -> Result<GrantData, OpenError> {
        if SchemeVersion::new(envelope.encryption_version) != VERSION {
            return Err(OpenError::Malformed);
        }
        let sealed = SealedEnvelope {
            version: VERSION,
            ciphertext: AeadCiphertext::from_stored(envelope.ciphertext.clone()),
            encrypted_data_key: envelope.encrypted_data_key.clone(),
            nonce: Nonce::from_stored(&envelope.nonce).map_err(|_| OpenError::Malformed)?,
            kms_key_id: KmsKeyArn::new(envelope.kms_key_id.clone())
                .map_err(|_| OpenError::Malformed)?,
        };
        let context = EncryptionContext::unmigrated(
            PURPOSE,
            VERSION,
            kms_context(customer, connection),
            Some(grant_aad(customer, connection)),
        )
        .map_err(|_| OpenError::Malformed)?;
        let plaintext = self
            .cipher
            .open(&context, &sealed)
            .await
            .map_err(|e| match e {
                macro_kms::CipherError::MalformedEnvelope
                | macro_kms::CipherError::UnsupportedVersion(_) => OpenError::Malformed,
                e if e.is_retryable() => OpenError::Unavailable,
                _ => OpenError::Refused,
            })?;
        let json: GrantJson =
            serde_json::from_slice(plaintext.expose()).map_err(|_| OpenError::BadPlaintext)?;
        Ok(GrantData {
            access_token: Secret(json.access_token),
            refresh_token: json.refresh_token.map(Secret),
            token_type: json.token_type,
            expires_at: json.expires_at,
            scopes: json.scopes,
        })
    }
}
