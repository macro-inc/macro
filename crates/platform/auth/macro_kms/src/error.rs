//! Errors. All opaque about secrets and about why KMS refused: the AWS error
//! can tell "wrong encryption context" from "no permission", and a caller
//! that can tell them apart can probe. The detail belongs in CloudTrail.

/// A KMS call failed. Says whether trying again can help, and whether KMS
/// refused the ciphertext itself (never why: see the module docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("kms operation failed")]
pub struct KmsError {
    retryable: bool,
    bad_ciphertext: bool,
}

impl KmsError {
    /// KMS answered and refused (key gone or disabled, no permission,
    /// malformed answer): the same call fails again until the key or the
    /// caller's access changes.
    #[must_use]
    pub const fn refused() -> Self {
        Self {
            retryable: false,
            bad_ciphertext: false,
        }
    }

    /// KMS refused the ciphertext itself (`InvalidCiphertextException`,
    /// which includes a wrong encryption context, or
    /// `IncorrectKeyException`): this value never decrypts, whatever the
    /// key's policy.
    #[must_use]
    pub const fn bad_ciphertext() -> Self {
        Self {
            retryable: false,
            bad_ciphertext: true,
        }
    }

    /// KMS could not be reached or asked to slow down: the call can succeed
    /// later.
    #[must_use]
    pub const fn unavailable() -> Self {
        Self {
            retryable: true,
            bad_ciphertext: false,
        }
    }

    /// Whether the same call can succeed later.
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        self.retryable
    }

    /// Whether KMS refused the ciphertext itself ([`Self::bad_ciphertext`]),
    /// as opposed to the key or the caller.
    #[must_use]
    pub const fn is_bad_ciphertext(&self) -> bool {
        self.bad_ciphertext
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
    /// Whether the stored value itself can never open, whatever the key's
    /// policy or KMS's health: a malformed envelope, an unknown version, a
    /// data key of the wrong shape, AES-GCM refusing it, or KMS refusing the
    /// ciphertext. `false` for a key or permission refusal and for outages,
    /// which a policy fix or time can cure.
    #[must_use]
    pub const fn is_unopenable(&self) -> bool {
        match self {
            Self::Kms(error) => error.is_bad_ciphertext(),
            Self::UnsupportedVersion(_)
            | Self::MalformedEnvelope
            | Self::InvalidDataKey
            | Self::Open => true,
            Self::ReadOnly | Self::PlaintextTooLarge | Self::Seal => false,
        }
    }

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
