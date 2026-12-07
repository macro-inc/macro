//! KMS encryption with context binding and zeroized plaintext buffers.
use imap_engine_core::{models::*, ports::CredentialCipher};
use macro_kms::{
    CipherError, ContextError, DirectCipher, EmptyKmsKeyId, EncryptionContext, Kms, KmsCiphertext,
    KmsKeyArn, KmsKeyId, Plaintext, Purpose, SchemeVersion, SealedDirect,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
};
mod health;
use uuid::Uuid;
use zeroize::Zeroizing;

/// The purpose IMAP credential documents have always been bound to.
const IMAP_CREDENTIALS: Purpose = Purpose::new("imap-credentials-v1");
/// The one scheme `credential_ciphertext` has been written with.
const VERSION: SchemeVersion = SchemeVersion::new(1);

#[derive(strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
enum DecryptOutcome {
    Available,
    Unreadable,
    Unavailable,
}

/// Direct KMS encryption for the small endpoint/credential document.
pub struct KmsCipher<K> {
    cipher: DirectCipher<K>,
    /// Rows record no key: every blob is opened with the configured key, which
    /// this names in the sealed value `macro_kms` opens.
    key: KmsKeyArn,
    health: Mutex<health::Health>,
}
impl<K> KmsCipher<K> {
    /// Bind all operations to one service-owned KMS key.
    pub fn new(kms: K, key_id: KmsKeyId) -> Result<Self, EmptyKmsKeyId> {
        Ok(Self {
            key: KmsKeyArn::new(key_id.as_str().to_owned())?,
            cipher: DirectCipher::pinned(kms, key_id),
            health: Mutex::default(),
        })
    }
}
/// KMS logs the encryption context in plaintext, and a Macro user id contains an
/// email address, so the owner is bound by its SHA-256 digest. Rows predate
/// `macro_kms`'s standard layout, so the exact unprefixed map they were
/// written with stays.
fn context(id: Uuid, owner: &str) -> Result<EncryptionContext, ContextError> {
    let owner_digest: String = Sha256::digest(owner.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    EncryptionContext::unmigrated(
        IMAP_CREDENTIALS,
        VERSION,
        HashMap::from([
            ("purpose".into(), "imap-credentials-v1".into()),
            ("object_id".into(), id.to_string()),
            ("owner_sha256".into(), owner_digest),
        ]),
        None,
    )
}
#[async_trait::async_trait]
impl<K: Kms> CredentialCipher for KmsCipher<K> {
    async fn encrypt(&self, id: Uuid, owner: &str, value: &Credentials) -> Result<Vec<u8>, Error> {
        let bytes = Zeroizing::new(serde_json::to_vec(value).map_err(|_| Error::Invalid)?);
        if bytes.len() > 4096 {
            return Err(Error::Invalid);
        }
        let context = context(id, owner).map_err(|_| Error::Invalid)?;
        let sealed = self
            .cipher
            .seal(&context, &Plaintext::new(bytes.to_vec()))
            .await
            .map_err(|_| Error::CredentialsUnavailable)?;
        Ok(sealed.ciphertext.as_bytes().to_vec())
    }
    #[tracing::instrument(name = "imap.credentials.decrypt", skip_all, fields(credentials.outcome = tracing::field::Empty), err)]
    async fn decrypt(
        &self,
        id: Uuid,
        owner: &str,
        ciphertext: &[u8],
    ) -> Result<Credentials, Error> {
        let result = async {
            let context = context(id, owner).map_err(|_| Error::CredentialsUnavailable)?;
            let map = context.kms_map();
            let ordered = BTreeMap::from_iter(map.iter());
            let fingerprint: [u8; 32] = Sha256::digest(
                serde_json::to_vec(&ordered).map_err(|_| Error::CredentialsUnavailable)?,
            )
            .into();
            match self.decrypt_document(&context, ciphertext).await {
                Ok(credentials) => {
                    // Verification documents have no permanent binding. They
                    // must not inflate the distinct-account fleet sample.
                    if credentials
                        .binding
                        .is_some_and(|binding| binding.link_id == id)
                        && credentials.user_id == owner
                    {
                        self.health
                            .lock()
                            .map_err(|_| Error::CredentialsUnavailable)?
                            .success(id, fingerprint, ciphertext);
                    }
                    Ok(credentials)
                }
                Err(DecryptFailure::Unavailable) => Err(Error::CredentialsUnavailable),
                Err(DecryptFailure::InvalidCiphertext) => {
                    let canary = self
                        .health
                        .lock()
                        .map_err(|_| Error::CredentialsUnavailable)?
                        .canary(id, fingerprint, ciphertext)
                        .ok_or(Error::CredentialsUnavailable)?;
                    // A previously readable ciphertext must STILL work through the
                    // current alias and identical context. Key/context/policy drift
                    // cannot be diagnosed as one user's damaged saved credential.
                    let decoded = self
                        .decrypt_document(&context, &canary.ciphertext)
                        .await
                        .map_err(|_| Error::CredentialsUnavailable)?;
                    drop(decoded);
                    if self
                        .health
                        .lock()
                        .map_err(|_| Error::CredentialsUnavailable)?
                        .unreadable(id)
                    {
                        Err(Error::CredentialsUnreadable)
                    } else {
                        Err(Error::CredentialsUnavailable)
                    }
                }
            }
        }
        .await;
        let outcome = match &result {
            Ok(_) => DecryptOutcome::Available,
            Err(Error::CredentialsUnreadable) => DecryptOutcome::Unreadable,
            Err(_) => DecryptOutcome::Unavailable,
        };
        tracing::Span::current().record("credentials.outcome", outcome.as_ref());
        result
    }
}

#[cfg(test)]
mod test;

enum DecryptFailure {
    InvalidCiphertext,
    Unavailable,
}

impl<K: Kms> KmsCipher<K> {
    /// Opens one stored document with the configured key. KMS refusing it
    /// (a wrong key or context, a damaged blob) is told apart from KMS being
    /// unreachable; a refusal is only proven to be this row's by a canary.
    async fn decrypt_document(
        &self,
        context: &EncryptionContext,
        ciphertext: &[u8],
    ) -> Result<Credentials, DecryptFailure> {
        let sealed = SealedDirect {
            ciphertext: KmsCiphertext::from_stored(ciphertext.to_vec()),
            kms_key_id: self.key.clone(),
            version: VERSION,
        };
        let plaintext = self
            .cipher
            .open(context, &sealed)
            .await
            .map_err(|error| match error {
                CipherError::Kms(error) if !error.is_retryable() => {
                    DecryptFailure::InvalidCiphertext
                }
                _ => DecryptFailure::Unavailable,
            })?;
        // A valid decrypt with a newer document schema may be an ordinary rollback.
        serde_json::from_slice(plaintext.expose()).map_err(|_| DecryptFailure::Unavailable)
    }
}
