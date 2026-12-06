//! Secrets stored in Postgres, encrypted with AWS KMS.
//!
//! Every user or third-party secret goes through this crate (CS-72). A
//! ciphertext is bound to an [`EncryptionContext`]: its [`Purpose`], scheme
//! version and owner, so a row copied to another owner or feature does not
//! decrypt. Three schemes:
//!
//! - [`DirectCipher`]: `kms:Encrypt` / `kms:Decrypt`, for secrets of at most
//!   4 KiB. KMS gates every read.
//! - [`EnvelopeCipher`]: a fresh KMS data key per write, AES-256-GCM locally,
//!   for larger secrets.
//! - [`DataKeyWrapper`] and [`DataKey`]: one long-lived data key per owner,
//!   unwrapped once, sealing many small values (the WhatsApp device store).
//!
//! Every feature uses one layout, built by [`EncryptionContext::new`]. Three
//! features wrote rows before it existed and spell theirs with
//! [`EncryptionContext::unmigrated`] until a migration re-encrypts them.

#![deny(missing_docs)]

mod aws;
mod context;
mod data_key;
mod direct;
mod envelope;
mod error;
#[cfg(any(test, feature = "fake"))]
mod fake;
mod kms;
mod purpose;
mod secret;
mod types;
mod wrapper;

pub use aws::AwsKms;
pub use context::EncryptionContext;
pub use data_key::{DataKey, SealedValue};
pub use direct::{DIRECT_MAX_PLAINTEXT_BYTES, DirectCipher, SealedDirect};
pub use envelope::{ENVELOPE_MAX_PLAINTEXT_BYTES, EnvelopeCipher, SealedEnvelope};
pub use error::{CipherError, ContextError, KmsError};
#[cfg(any(test, feature = "fake"))]
pub use fake::{FakeKms, KmsCall, KmsOperation};
pub use kms::{GeneratedDataKey, Kms};
pub use purpose::{ContextKey, Purpose};
pub use secret::{NotUtf8, Plaintext, SecretString};
pub use types::{
    AeadCiphertext, EmptyKmsKeyId, KmsCiphertext, KmsKeyArn, KmsKeyId, Nonce, SchemeVersion,
};
pub use wrapper::{DataKeyWrapper, WrappedDataKey};
