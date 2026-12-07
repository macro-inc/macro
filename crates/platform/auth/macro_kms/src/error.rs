//! Errors. KMS errors carry a coarse classification and omit AWS details and
//! secrets. The detailed refusal belongs in CloudTrail.

/// A KMS call failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("kms operation failed")]
pub struct KmsError {
    kind: KmsErrorKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KmsErrorKind {
    Refused,
    InvalidCiphertext,
    Unavailable,
}

impl KmsError {
    /// A non-retryable refusal or malformed response, such as a disabled
    /// key or missing permissions.
    #[must_use]
    pub const fn refused() -> Self {
        Self {
            kind: KmsErrorKind::Refused,
        }
    }

    /// KMS rejected the ciphertext: damaged, sealed under another key, or
    /// opened with a different encryption context. Not retryable.
    #[must_use]
    pub const fn invalid_ciphertext() -> Self {
        Self {
            kind: KmsErrorKind::InvalidCiphertext,
        }
    }

    /// KMS could not be reached or asked to slow down: the call can succeed
    /// later.
    #[must_use]
    pub const fn unavailable() -> Self {
        Self {
            kind: KmsErrorKind::Unavailable,
        }
    }

    /// Whether the same call can succeed later.
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        matches!(self.kind, KmsErrorKind::Unavailable)
    }

    /// Whether KMS explicitly rejected the ciphertext or its context.
    #[must_use]
    pub const fn is_invalid_ciphertext(&self) -> bool {
        matches!(self.kind, KmsErrorKind::InvalidCiphertext)
    }
}

/// An encryption context could not be built. Names the key, never the value:
/// values are owner identities such as mailbox addresses.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ContextError {
    /// No owner identity was bound, so any owner's row would decrypt.
    #[error("context binds no owner")]
    NoBindings,
    /// The key was bound twice.
    #[error("{0} is bound twice")]
    DuplicateKey(String),
    /// The value is empty, contains NUL, or is longer than KMS allows.
    #[error("{0} has a malformed value")]
    MalformedValue(String),
}

/// A secret could not be sealed or opened.
#[derive(Debug, thiserror::Error)]
pub enum CipherError {
    /// The KMS call failed, including because the context did not match,
    /// which is what a row moved to another owner looks like.
    #[error(transparent)]
    Kms(#[from] KmsError),
    /// A decrypt-only cipher was asked to seal: a wiring mistake.
    #[error("cipher has no key to seal with")]
    ReadOnly,
    /// The row was written by a scheme version this build cannot read.
    #[error("unsupported encryption version {0}")]
    UnsupportedVersion(i16),
    /// The stored envelope has an impossible shape.
    #[error("stored envelope is malformed")]
    MalformedEnvelope,
    /// The plaintext exceeds the scheme's limit.
    #[error("plaintext is too large for this cipher")]
    PlaintextTooLarge,
    /// The data key is not 32 bytes.
    #[error("data key is malformed")]
    InvalidDataKey,
    /// AES-GCM refused to seal.
    #[error("sealing failed")]
    Seal,
    /// AES-GCM refused to open: the ciphertext, nonce, key or associated data
    /// differ from what was sealed.
    #[error("opening failed")]
    Open,
}

impl CipherError {
    /// Whether the same call can succeed later.
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        match self {
            Self::Kms(error) => error.is_retryable(),
            Self::ReadOnly
            | Self::UnsupportedVersion(_)
            | Self::MalformedEnvelope
            | Self::PlaintextTooLarge
            | Self::InvalidDataKey
            | Self::Seal
            | Self::Open => false,
        }
    }
}
