//! Encrypting a Cursor API key with AWS KMS.
//!
//! `kms:Encrypt` directly, not the envelope pattern
//! `microsoft_oauth_grants` uses. The envelope exists so that large plaintext
//! can be encrypted locally under a cheap data key that KMS only has to wrap;
//! a Cursor key is around 60 bytes, far inside KMS's 4 KB direct limit, so
//! there is nothing to amortize. Both designs make one KMS call per operation,
//! so the envelope's cost here is pure: a data key column, a nonce column, an
//! AES-GCM implementation to review, and a nonce-reuse rule for a future reader
//! to break.
//!
//! What matters is kept:
//!
//! - **KMS gates every read.** The key never exists outside KMS, so there is no
//!   long-lived data key that, once leaked, decrypts rows forever without
//!   another KMS call.
//! - **The ciphertext is bound to one user.** The encryption context is passed
//!   on encrypt and required to match on decrypt, and *KMS* enforces that, with
//!   a CloudTrail record either way. A row copied into another user's id fails
//!   to decrypt. This is the property `mcp_servers.credentials` lacks — one
//!   process-wide AES key and no additional authenticated data, so its
//!   ciphertexts are interchangeable between rows.
//!
//! The cipher is [`macro_kms::DirectCipher`]; this module owns the key's
//! shape, the owner's normalization, and the encryption context.

#[cfg(test)]
mod test;

use macro_kms::{
    CipherError, ContextKey, DirectCipher, EncryptionContext, Kms, KmsKeyId, Plaintext, Purpose,
    SchemeVersion, SealedDirect,
};
use zeroize::Zeroizing;

/// Names the purpose in the encryption context, so a ciphertext from another
/// feature cannot be decrypted as a Cursor key even under the same KMS key.
const CURSOR_API_KEY: Purpose = Purpose::new("cursor-api-key");

/// The scheme this crate writes, stored on every row so that adding a second
/// scheme is additive rather than a migration.
const VERSION: SchemeVersion = SchemeVersion::new(1);

const USER_ID: ContextKey = ContextKey::new("user-id");

/// The prefixes a Cursor API key carries. Cursor now mints `grok_` keys, and
/// the `crsr_` keys minted before that still authenticate.
const CURSOR_KEY_PREFIXES: [&str; 2] = ["crsr_", "grok_"];

/// A Cursor API key in plaintext.
///
/// Redacts its own `Debug` and zeroizes on drop. Both matter: the key used to
/// be a bare `String` in a `Debug`-deriving config, so a single
/// `tracing::debug!(?config)` would have written a live user credential into a
/// log file.
pub struct CursorApiKey(Zeroizing<String>);

impl CursorApiKey {
    /// Accept a key the user supplied, checking its shape.
    ///
    /// Shape only — this cannot tell a real key from forty random characters
    /// behind the right prefix. A caller registering a key should also confirm
    /// it against `GET /v1/me`, which turns "looks like a key" into "works, and
    /// belongs to this account".
    ///
    /// Keys arrive pasted, so surrounding whitespace and quotes are stripped
    /// before the check rather than rejected: the API treats those as an
    /// invalid key rather than a malformed request, which is a confusing way to
    /// find out about a stray newline.
    pub fn parse(supplied: &str) -> Result<Self, MalformedCursorApiKey> {
        let trimmed = supplied
            .trim()
            .trim_matches(|character| character == '"' || character == '\'');
        let has_secret_after_prefix = CURSOR_KEY_PREFIXES.iter().any(|prefix| {
            trimmed
                .strip_prefix(prefix)
                .is_some_and(|secret| !secret.is_empty())
        });
        if !has_secret_after_prefix {
            return Err(MalformedCursorApiKey);
        }
        Ok(Self(Zeroizing::new(trimmed.to_owned())))
    }

    /// The plaintext key. Only for the transport that authenticates with it —
    /// never for a log, a span field, an error, or an API response.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for CursorApiKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("CursorApiKey(redacted)")
    }
}

/// A supplied string that does not look like a Cursor API key.
///
/// Carries nothing: the offending value is a credential the user just typed,
/// and the length or prefix of a rejected secret is not worth putting in an
/// error that may be logged.
#[derive(Debug, thiserror::Error)]
#[error("value does not look like a Cursor API key")]
pub struct MalformedCursorApiKey;

/// Why a key could not be encrypted or decrypted.
///
/// Opaque: the variants distinguish only what a caller can act on, never
/// whether KMS refused the context or was unreachable.
#[derive(Debug, thiserror::Error)]
pub enum CursorApiKeyCipherError {
    /// KMS failed or refused, including because the encryption context did
    /// not match (a row moved between users), or the row's scheme is unknown.
    #[error("cursor api key cipher failed")]
    Cipher(#[from] CipherError),
    /// The user id cannot be part of an encryption context.
    #[error("cursor api key owner is malformed")]
    MalformedOwner,
    /// The decrypted bytes are not a Cursor API key.
    #[error("cursor api key plaintext is malformed")]
    MalformedPlaintext,
}

/// Encrypts and decrypts a user's Cursor API key with direct KMS calls.
#[derive(Clone)]
pub struct CursorApiKeyCipher<K> {
    cipher: DirectCipher<K>,
}

impl<K> CursorApiKeyCipher<K> {
    /// Encrypts under `key` and decrypts: the authentication service, which
    /// registers keys.
    ///
    /// `key` must be separate from the one protecting Microsoft refresh
    /// tokens. The argument is IAM rather than rotation: sharing it would
    /// grant whatever decrypts Cursor keys (the agent harness, which runs
    /// agent code) decrypt permission on everyone's mailbox credentials.
    pub fn writer(kms: K, key: KmsKeyId) -> Self {
        Self {
            cipher: DirectCipher::writer(kms, key),
        }
    }

    /// Decrypts only, with the key each row recorded: the agent harness,
    /// which reads users' keys to run their sessions and never writes one.
    pub fn reader(kms: K) -> Self {
        Self {
            cipher: DirectCipher::reader(kms),
        }
    }
}

impl<K: Kms> CursorApiKeyCipher<K> {
    /// Encrypt `key` so that only `macro_user_id` can decrypt it.
    pub async fn encrypt(
        &self,
        macro_user_id: &str,
        key: CursorApiKey,
    ) -> Result<SealedDirect, CursorApiKeyCipherError> {
        let context = context(macro_user_id)?;
        let plaintext = Plaintext::new(key.expose().as_bytes().to_vec());
        Ok(self.cipher.seal(&context, &plaintext).await?)
    }

    /// Decrypt a key belonging to `macro_user_id`. A row from an unknown
    /// scheme is refused without a KMS call.
    pub async fn decrypt(
        &self,
        macro_user_id: &str,
        sealed: &SealedDirect,
    ) -> Result<CursorApiKey, CursorApiKeyCipherError> {
        let context = context(macro_user_id)?;
        let plaintext = self
            .cipher
            .open(&context, sealed)
            .await?
            .into_secret_string()
            .map_err(|_| CursorApiKeyCipherError::MalformedPlaintext)?;
        CursorApiKey::parse(plaintext.expose())
            .map_err(|_| CursorApiKeyCipherError::MalformedPlaintext)
    }
}

/// The one place a key's encryption context is built, so it cannot be built
/// two slightly different ways: a context that differs by whitespace is a row
/// nothing can ever decrypt again. Hence the trim, on every write and read.
///
/// Bound to the Macro user only. Deliberately not to any Cursor-side identity:
/// that changes when a user swaps Cursor accounts, and a row bound to it would
/// become permanently unreadable.
fn context(macro_user_id: &str) -> Result<EncryptionContext, CursorApiKeyCipherError> {
    EncryptionContext::new(CURSOR_API_KEY, VERSION, &[(USER_ID, macro_user_id.trim())])
        .map_err(|_| CursorApiKeyCipherError::MalformedOwner)
}
