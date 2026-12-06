//! Store failures, and how they reach whatsmeow.

use macro_kms::{CipherError, ContextError, KmsError};
use whatsmeow::store::StoreError;

/// Why a store operation failed.
///
/// Carries no stored values or keys: these errors end up in logs.
#[derive(Debug, thiserror::Error)]
pub enum WhatsAppStoreError {
    /// The account's lease epoch is no longer the one this store was opened
    /// with: another replica took the account over, so this one must stop.
    /// Nothing was written.
    #[error("whatsapp account lease was taken over; this store is fenced out")]
    Fenced,
    /// The linked account does not exist (or was deleted).
    #[error("whatsapp linked account not found")]
    AccountNotFound,
    /// The device was deleted (logged out) after this store was opened.
    #[error("whatsapp device was deleted")]
    DeviceDeleted,
    /// Wrapping or unwrapping the data key failed, including because the
    /// encryption context did not match.
    #[error(transparent)]
    Kms(#[from] KmsError),
    /// The account's encryption context could not be built from its owner,
    /// so no data key of it can ever be unwrapped.
    #[error(transparent)]
    Context(#[from] ContextError),
    /// The device row was written by a scheme this build does not know.
    #[error("whatsapp store uses unsupported encryption version {0}")]
    UnsupportedVersion(i16),
    /// A stored value did not decrypt: it was tampered with, or moved from
    /// another row, store or account.
    #[error("a stored whatsapp value failed to decrypt")]
    Decrypt,
    /// A value could not be encrypted.
    #[error("a whatsapp value failed to encrypt")]
    Encrypt,
    /// A stored value decrypted but is not what its store holds.
    #[error("a stored whatsapp value is malformed")]
    Malformed,
    /// The call was invalid.
    #[error("{0}")]
    InvalidArgument(String),
    /// Postgres failed.
    #[error("whatsapp store database error: {0}")]
    Database(#[from] sqlx::Error),
}

impl WhatsAppStoreError {
    /// Whether the account's stored device can never be read again: KMS
    /// refused its data key (a lost or replaced key, another context), or the
    /// device row does not decrypt or parse. Only a fresh device helps; a
    /// retryable KMS failure is not this.
    pub fn is_unreadable_device(&self) -> bool {
        match self {
            WhatsAppStoreError::Kms(error) => !error.is_retryable(),
            WhatsAppStoreError::Context(_)
            | WhatsAppStoreError::Decrypt
            | WhatsAppStoreError::Malformed
            | WhatsAppStoreError::UnsupportedVersion(_) => true,
            _ => false,
        }
    }
}

impl From<CipherError> for WhatsAppStoreError {
    fn from(error: CipherError) -> Self {
        match error {
            CipherError::Kms(error) => WhatsAppStoreError::Kms(error),
            CipherError::UnsupportedVersion(version) => {
                WhatsAppStoreError::UnsupportedVersion(version)
            }
            CipherError::InvalidDataKey | CipherError::MalformedEnvelope => {
                WhatsAppStoreError::Malformed
            }
            CipherError::Open => WhatsAppStoreError::Decrypt,
            CipherError::Seal | CipherError::ReadOnly | CipherError::PlaintextTooLarge => {
                WhatsAppStoreError::Encrypt
            }
        }
    }
}

impl From<WhatsAppStoreError> for StoreError {
    fn from(error: WhatsAppStoreError) -> Self {
        match error {
            WhatsAppStoreError::InvalidArgument(message) => StoreError::InvalidArgument(message),
            WhatsAppStoreError::DeviceDeleted => StoreError::DeviceDeleted,
            error => StoreError::Internal(rootcause::Report::new(error).into_dynamic()),
        }
    }
}

/// Whether a whatsmeow store failure is this store being fenced out, after
/// which the caller must stop using the account instead of retrying.
pub fn is_fenced(error: &StoreError) -> bool {
    match error {
        StoreError::Internal(report) => matches!(
            report.downcast_current_context::<WhatsAppStoreError>(),
            Some(WhatsAppStoreError::Fenced)
        ),
        _ => false,
    }
}
