//! An in-memory stand-in for KMS, for tests.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit};

use crate::context::EncryptionContext;
use crate::data_key::{DATA_KEY_LENGTH, DataKey};
use crate::error::KmsError;
use crate::kms::{GeneratedDataKey, Kms};
use crate::secret::Plaintext;
use crate::types::{KmsCiphertext, KmsKeyArn, KmsKeyId, NONCE_LENGTH};

/// The fake's wrapping key. Fixed, so the fake is deterministic; it protects
/// nothing.
const WRAPPING_KEY: [u8; 32] = [0x4b; 32];

/// Which KMS operation a [`KmsCall`] was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KmsOperation {
    /// `kms:Encrypt`.
    Encrypt,
    /// `kms:Decrypt`.
    Decrypt,
    /// `kms:GenerateDataKey`.
    GenerateDataKey,
}

/// A call the fake received, with the exact parameters KMS would have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KmsCall {
    /// The operation.
    pub operation: KmsOperation,
    /// The `KeyId` named.
    pub key_id: String,
    /// The encryption context sent.
    pub encryption_context: HashMap<String, String>,
}

/// Behaves like KMS for tests: wraps under a fixed in-memory key with the key
/// id and encryption context as associated data, so it refuses to decrypt
/// under any other key or context. As KMS does, it answers a blob it sealed
/// under another key with a refusal (`IncorrectKeyException`) and a damaged
/// blob or a different context with an invalid-ciphertext error. Deterministic: nonces
/// and data keys come from a counter. Records every call, and fails the next
/// calls with errors queued by [`FakeKms::fail_next`].
///
/// The ARN it reports is the key id it was asked to use.
pub struct FakeKms {
    wrapping_key: Aes256Gcm,
    counter: AtomicU64,
    state: Mutex<FakeState>,
}

#[derive(Default)]
struct FakeState {
    calls: Vec<KmsCall>,
    failures: VecDeque<KmsError>,
    /// The key each blob this fake produced was sealed under.
    sealed_under: HashMap<Vec<u8>, String>,
}

impl Default for FakeKms {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeKms {
    /// A fake with no calls recorded and no failures queued.
    #[must_use]
    pub fn new() -> Self {
        Self {
            wrapping_key: Aes256Gcm::new(&WRAPPING_KEY.into()),
            counter: AtomicU64::new(0),
            state: Mutex::new(FakeState::default()),
        }
    }

    /// Every call so far, in order.
    #[must_use]
    pub fn calls(&self) -> Vec<KmsCall> {
        self.state().calls.clone()
    }

    /// Fails the next call not already claimed by an earlier queued failure
    /// with `error` (use [`KmsError::refused`] or [`KmsError::unavailable`]).
    pub fn fail_next(&self, error: KmsError) {
        self.state().failures.push_back(error);
    }

    fn state(&self) -> std::sync::MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Records the call and returns the queued failure, if any.
    fn begin(
        &self,
        operation: KmsOperation,
        key: &KmsKeyId,
        context: &EncryptionContext,
    ) -> Result<(), KmsError> {
        let mut state = self.state();
        state.calls.push(KmsCall {
            operation,
            key_id: key.as_str().to_owned(),
            encryption_context: context.kms_map(),
        });
        match state.failures.pop_front() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn next_count(&self) -> u64 {
        self.counter.fetch_add(1, Ordering::SeqCst)
    }

    /// The key id and the context, sorted, each part length-prefixed.
    fn associated_data(key: &KmsKeyId, context: &EncryptionContext) -> Vec<u8> {
        let sorted: BTreeMap<String, String> = context.kms_map().into_iter().collect();
        let parts = std::iter::once(key.as_str().to_owned())
            .chain(sorted.into_iter().flat_map(|(name, value)| [name, value]));
        let mut associated_data = Vec::new();
        for part in parts {
            associated_data.extend_from_slice(&(part.len() as u64).to_be_bytes());
            associated_data.extend_from_slice(part.as_bytes());
        }
        associated_data
    }

    /// `nonce ‖ AES-GCM(plaintext)`.
    fn wrap(
        &self,
        key: &KmsKeyId,
        context: &EncryptionContext,
        plaintext: &[u8],
    ) -> Result<KmsCiphertext, KmsError> {
        let mut nonce = [0_u8; NONCE_LENGTH];
        nonce[NONCE_LENGTH - 8..].copy_from_slice(&self.next_count().to_be_bytes());
        let wrapped = self
            .wrapping_key
            .encrypt(
                &nonce.into(),
                Payload {
                    msg: plaintext,
                    aad: &Self::associated_data(key, context),
                },
            )
            .map_err(|_| KmsError::refused())?;
        let ciphertext = [nonce.as_slice(), &wrapped].concat();
        self.state()
            .sealed_under
            .insert(ciphertext.clone(), key.as_str().to_owned());
        Ok(KmsCiphertext::new(ciphertext))
    }
}

#[async_trait::async_trait]
impl Kms for FakeKms {
    async fn encrypt(
        &self,
        key: &KmsKeyId,
        context: &EncryptionContext,
        plaintext: &Plaintext,
    ) -> Result<(KmsCiphertext, KmsKeyArn), KmsError> {
        self.begin(KmsOperation::Encrypt, key, context)?;
        let ciphertext = self.wrap(key, context, plaintext.expose())?;
        let arn = KmsKeyArn::new(key.as_str().to_owned()).map_err(|_| KmsError::refused())?;
        Ok((ciphertext, arn))
    }

    async fn decrypt(
        &self,
        key: &KmsKeyId,
        ciphertext: &KmsCiphertext,
        context: &EncryptionContext,
    ) -> Result<Plaintext, KmsError> {
        self.begin(KmsOperation::Decrypt, key, context)?;
        if self
            .state()
            .sealed_under
            .get(ciphertext.as_bytes())
            .is_some_and(|sealed| sealed != key.as_str())
        {
            return Err(KmsError::refused());
        }
        // KMS answers a damaged blob or a different context with
        // InvalidCiphertextException.
        let (nonce, wrapped) = ciphertext
            .as_bytes()
            .split_first_chunk::<NONCE_LENGTH>()
            .ok_or(KmsError::invalid_ciphertext())?;
        let plaintext = self
            .wrapping_key
            .decrypt(
                nonce.into(),
                Payload {
                    msg: wrapped,
                    aad: &Self::associated_data(key, context),
                },
            )
            .map_err(|_| KmsError::invalid_ciphertext())?;
        Ok(Plaintext::new(plaintext))
    }

    async fn generate_data_key(
        &self,
        key: &KmsKeyId,
        context: &EncryptionContext,
    ) -> Result<GeneratedDataKey, KmsError> {
        self.begin(KmsOperation::GenerateDataKey, key, context)?;
        let count = self.next_count().to_be_bytes();
        let mut data_key = [0_u8; DATA_KEY_LENGTH];
        data_key[DATA_KEY_LENGTH - 8..].copy_from_slice(&count);

        let ciphertext = self.wrap(key, context, &data_key)?;
        let arn = KmsKeyArn::new(key.as_str().to_owned()).map_err(|_| KmsError::refused())?;
        Ok(GeneratedDataKey {
            plaintext: DataKey::from_bytes(&data_key).map_err(|_| KmsError::refused())?,
            ciphertext,
            kms_key_id: arn,
        })
    }
}
