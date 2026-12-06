//! Errors. All opaque about secrets and about why KMS refused: the AWS error
//! can tell "wrong encryption context" from "no permission", and a caller
//! that can tell them apart can probe. The detail belongs in CloudTrail.

/// A KMS call failed. Says only whether trying again can help.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("kms operation failed")]
pub struct KmsError {
    retryable: bool,
}

impl KmsError {
    /// KMS answered and refused (wrong key or context, key gone or disabled,
    /// no permission, malformed answer): the same call fails again.
    #[must_use]
    pub const fn refused() -> Self {
        Self { retryable: false }
    }

    /// KMS could not be reached or asked to slow down: the call can succeed
    /// later.
    #[must_use]
    pub const fn unavailable() -> Self {
        Self { retryable: true }
    }

    /// Whether the same call can succeed later.
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        self.retryable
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
