//! Grant encryption: each grant sealed with its own data key, wrapped by KMS
//! (or, locally, by a key from config), bound to its customer and connection.

use std::{collections::HashMap, sync::Arc};

use aes_gcm::{
    Aes256Gcm, Nonce,
    aead::{Aead, AeadCore, KeyInit, OsRng, Payload},
};
use aws_sdk_kms::{primitives::Blob, types::DataKeySpec};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use connect_core::domain::{Error, Grant};
use rand::RngCore as _;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::domain::{Envelope, GrantCipher, GrantData};

/// A fresh data key: its plaintext to seal with, and itself wrapped, to
/// store beside what it sealed.
pub struct DataKey {
    plaintext: Zeroizing<Vec<u8>>,
    encrypted: Vec<u8>,
    key_id: String,
}

/// Makes and unwraps data keys, bound to their customer and connection.
// `async_trait`, not a native async trait: services hold this port as
// `Arc<dyn ..>`, which needs an object-safe trait.
#[async_trait::async_trait]
pub trait KeyWrapper: Send + Sync {
    /// A new data key for one grant.
    async fn generate(&self, customer_id: Uuid, connection_id: Uuid) -> Result<DataKey, Error>;
    /// The plaintext of a data key [`Self::generate`] wrapped with `key_id`
    /// for the same customer and connection.
    async fn unwrap(
        &self,
        customer_id: Uuid,
        connection_id: Uuid,
        key_id: &str,
        encrypted: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, Error>;
}

fn context(customer_id: Uuid, connection_id: Uuid) -> HashMap<String, String> {
    HashMap::from([
        ("customer_id".into(), customer_id.to_string()),
        ("connection_id".into(), connection_id.to_string()),
    ])
}

fn aad(customer_id: Uuid, connection_id: Uuid) -> Vec<u8> {
    format!("connect-grant-v1:{customer_id}:{connection_id}").into_bytes()
}

/// Data keys from AWS KMS, with the customer and connection as the
/// encryption context.
pub struct KmsKeyWrapper {
    client: aws_sdk_kms::Client,
    key_id: String,
}
impl KmsKeyWrapper {
    /// Wraps with the KMS key `key_id`.
    pub fn new(client: aws_sdk_kms::Client, key_id: String) -> Self {
        Self { client, key_id }
    }
}

#[async_trait::async_trait]
impl KeyWrapper for KmsKeyWrapper {
    async fn generate(&self, customer_id: Uuid, connection_id: Uuid) -> Result<DataKey, Error> {
        let output = self
            .client
            .generate_data_key()
            .key_id(&self.key_id)
            .key_spec(DataKeySpec::Aes256)
            .set_encryption_context(Some(context(customer_id, connection_id)))
            .send()
            .await
            .map_err(|_| Error::Cipher)?;
        Ok(DataKey {
            plaintext: Zeroizing::new(output.plaintext().ok_or(Error::Cipher)?.as_ref().to_vec()),
            encrypted: output
                .ciphertext_blob()
                .ok_or(Error::Cipher)?
                .as_ref()
                .to_vec(),
            key_id: output.key_id().ok_or(Error::Cipher)?.to_owned(),
        })
    }
    async fn unwrap(
        &self,
        customer_id: Uuid,
        connection_id: Uuid,
        key_id: &str,
        encrypted: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, Error> {
        let output = self
            .client
            .decrypt()
            .key_id(key_id)
            .ciphertext_blob(Blob::new(encrypted))
            .set_encryption_context(Some(context(customer_id, connection_id)))
            .send()
            .await
            .map_err(|_| Error::Cipher)?;
        Ok(Zeroizing::new(
            output.plaintext().ok_or(Error::Cipher)?.as_ref().to_vec(),
        ))
    }
}

/// Data keys wrapped by a key from config, for local runs and tests.
pub struct LocalKeyWrapper {
    key: Zeroizing<[u8; 32]>,
}
impl LocalKeyWrapper {
    /// Wraps with a 32-byte key in base64; `Cipher` for anything else.
    pub fn from_base64(value: &str) -> Result<Self, Error> {
        let bytes = Zeroizing::new(STANDARD.decode(value).map_err(|_| Error::Cipher)?);
        let key: [u8; 32] = bytes.as_slice().try_into().map_err(|_| Error::Cipher)?;
        Ok(Self {
            key: Zeroizing::new(key),
        })
    }
}

#[async_trait::async_trait]
impl KeyWrapper for LocalKeyWrapper {
    async fn generate(&self, customer_id: Uuid, connection_id: Uuid) -> Result<DataKey, Error> {
        let mut plaintext = Zeroizing::new(vec![0_u8; 32]);
        rand::rng().fill_bytes(&mut plaintext);
        let cipher = Aes256Gcm::new_from_slice(&*self.key).map_err(|_| Error::Cipher)?;
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let ciphertext = cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: &plaintext,
                    aad: &aad(customer_id, connection_id),
                },
            )
            .map_err(|_| Error::Cipher)?;
        let mut encrypted = nonce.to_vec();
        encrypted.extend(ciphertext);
        Ok(DataKey {
            plaintext,
            encrypted,
            key_id: "local".into(),
        })
    }
    async fn unwrap(
        &self,
        customer_id: Uuid,
        connection_id: Uuid,
        key_id: &str,
        encrypted: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, Error> {
        if key_id != "local" || encrypted.len() < 28 {
            return Err(Error::Cipher);
        }
        let nonce: [u8; 12] = encrypted[..12].try_into().map_err(|_| Error::Cipher)?;
        let cipher = Aes256Gcm::new_from_slice(&*self.key).map_err(|_| Error::Cipher)?;
        let plaintext = cipher
            .decrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: &encrypted[12..],
                    aad: &aad(customer_id, connection_id),
                },
            )
            .map_err(|_| Error::Cipher)?;
        Ok(Zeroizing::new(plaintext))
    }
}

/// The [`GrantCipher`]: AES-256-GCM under a data key per grant.
pub struct EnvelopeCipher {
    wrapper: Arc<dyn KeyWrapper>,
}
impl EnvelopeCipher {
    /// Seals with data keys from `wrapper`.
    pub fn new(wrapper: Arc<dyn KeyWrapper>) -> Self {
        Self { wrapper }
    }
}

#[async_trait::async_trait]
impl GrantCipher for EnvelopeCipher {
    async fn seal(
        &self,
        customer_id: Uuid,
        connection_id: Uuid,
        grant: &Grant,
    ) -> Result<Envelope, Error> {
        let key = self.wrapper.generate(customer_id, connection_id).await?;
        let cipher = Aes256Gcm::new_from_slice(&key.plaintext).map_err(|_| Error::Cipher)?;
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let plaintext =
            Zeroizing::new(serde_json::to_vec(&GrantData::from(grant)).map_err(|_| Error::Cipher)?);
        let ciphertext = cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: &plaintext,
                    aad: &aad(customer_id, connection_id),
                },
            )
            .map_err(|_| Error::Cipher)?;
        Ok(Envelope {
            ciphertext,
            nonce: nonce.to_vec(),
            encrypted_data_key: key.encrypted,
            kms_key_id: key.key_id,
            encryption_version: 1,
            access_token_expires_at: grant.expires_at,
            refresh_by: grant.refresh_by,
        })
    }
    async fn open(
        &self,
        customer_id: Uuid,
        connection_id: Uuid,
        envelope: &Envelope,
    ) -> Result<Grant, Error> {
        if envelope.encryption_version != 1
            || envelope.nonce.len() != 12
            || envelope.ciphertext.len() < 16
        {
            return Err(Error::Cipher);
        }
        let key = self
            .wrapper
            .unwrap(
                customer_id,
                connection_id,
                &envelope.kms_key_id,
                &envelope.encrypted_data_key,
            )
            .await?;
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| Error::Cipher)?;
        let nonce: [u8; 12] = envelope
            .nonce
            .as_slice()
            .try_into()
            .map_err(|_| Error::Cipher)?;
        let plaintext = Zeroizing::new(
            cipher
                .decrypt(
                    &Nonce::from(nonce),
                    Payload {
                        msg: &envelope.ciphertext,
                        aad: &aad(customer_id, connection_id),
                    },
                )
                .map_err(|_| Error::Cipher)?,
        );
        let data: GrantData = serde_json::from_slice(&plaintext).map_err(|_| Error::Cipher)?;
        let mut grant = Grant::from(data);
        grant.refresh_by = envelope.refresh_by;
        Ok(grant)
    }
}
