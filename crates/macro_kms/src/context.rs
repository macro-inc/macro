//! What a ciphertext is bound to, and its two encodings: the KMS encryption
//! context map and an envelope's AES-GCM associated data.

#[cfg(test)]
mod test;

use std::collections::{BTreeMap, HashMap};

use crate::error::ContextError;
use crate::purpose::{ContextKey, Purpose};
use crate::types::SchemeVersion;

/// KMS caps a whole encryption context at 8,192 bytes, so no row was ever
/// written with a longer value.
const MAX_CONTEXT_VALUE_BYTES: usize = 8192;

/// A purpose, a scheme version, and the owner identities a ciphertext is
/// bound to.
///
/// KMS requires the same context on decrypt as on encrypt, and envelopes bind
/// it into their associated data too, so a row copied to another owner does
/// not decrypt. Values are taken as given: normalize them (trim, lowercase)
/// before binding, the same way on every write and read.
#[derive(Clone, PartialEq, Eq)]
pub struct EncryptionContext {
    purpose: Purpose,
    version: SchemeVersion,
    layout: Layout,
}

#[derive(Clone, PartialEq, Eq)]
enum Layout {
    /// Every context but the unmigrated ones, ordered by key.
    Standard(BTreeMap<ContextKey, String>),
    /// The exact context, and associated data if any, that a feature wrote
    /// before this crate existed.
    Unmigrated {
        kms_context: HashMap<String, String>,
        associated_data: Option<Vec<u8>>,
    },
}

impl EncryptionContext {
    /// Binds `purpose`, `version` and at least one owner identity. Keys must
    /// differ; values must be non-empty and NUL-free.
    ///
    /// KMS receives `macro:purpose`, `macro:encryption-version`, and each key
    /// as `macro:<key>`; envelopes bind the same in their associated data.
    pub fn new(
        purpose: Purpose,
        version: SchemeVersion,
        bindings: &[(ContextKey, &str)],
    ) -> Result<Self, ContextError> {
        if bindings.is_empty() {
            return Err(ContextError::NoBindings);
        }
        let mut values = BTreeMap::new();
        for &(key, value) in bindings {
            check_value(key.as_str(), value)?;
            if values.insert(key, value.to_owned()).is_some() {
                return Err(ContextError::DuplicateKey(key.as_str().to_owned()));
            }
        }
        Ok(Self {
            purpose,
            version,
            layout: Layout::Standard(values),
        })
    }

    /// The exact KMS context, and for envelopes the exact associated data,
    /// that a feature's rows were written with before this crate existed.
    ///
    /// Only for the three features whose rows predate the standard layout
    /// (Microsoft refresh tokens, Codex connections, teammate browser
    /// proxies), until a migration re-encrypts their rows; the ast-grep rule
    /// `kms-only-through-macro-kms` refuses it anywhere else. New code uses
    /// [`EncryptionContext::new`].
    pub fn unmigrated(
        purpose: Purpose,
        version: SchemeVersion,
        kms_context: HashMap<String, String>,
        associated_data: Option<Vec<u8>>,
    ) -> Result<Self, ContextError> {
        if kms_context.is_empty() {
            return Err(ContextError::NoBindings);
        }
        for (key, value) in &kms_context {
            check_value(key, value)?;
        }
        Ok(Self {
            purpose,
            version,
            layout: Layout::Unmigrated {
                kms_context,
                associated_data,
            },
        })
    }

    /// The purpose this context binds.
    #[must_use]
    pub fn purpose(&self) -> Purpose {
        self.purpose
    }

    /// The scheme version this context writes and reads.
    #[must_use]
    pub fn version(&self) -> SchemeVersion {
        self.version
    }

    /// The exact encryption context sent to KMS. Public for callers' golden
    /// tests; ciphers build it themselves.
    #[must_use]
    pub fn kms_map(&self) -> HashMap<String, String> {
        match &self.layout {
            Layout::Standard(values) => {
                let mut map = HashMap::with_capacity(values.len() + 2);
                map.insert("macro:purpose".to_owned(), self.purpose.as_str().to_owned());
                map.insert(
                    "macro:encryption-version".to_owned(),
                    self.version.get().to_string(),
                );
                for (key, value) in values {
                    map.insert(format!("macro:{}", key.as_str()), value.clone());
                }
                map
            }
            Layout::Unmigrated { kms_context, .. } => kms_context.clone(),
        }
    }

    /// The AES-GCM associated data an envelope binds. Public for callers'
    /// golden tests.
    ///
    /// Each of the purpose, the version (`i16` big-endian), then every key and
    /// value in key order, as a big-endian `u32` length followed by the bytes.
    #[must_use]
    pub fn associated_data(&self) -> Vec<u8> {
        let version = self.version.get().to_be_bytes();
        let mut parts: Vec<&[u8]> = vec![self.purpose.as_str().as_bytes(), version.as_slice()];
        match &self.layout {
            Layout::Standard(values) => {
                for (key, value) in values {
                    parts.push(key.as_str().as_bytes());
                    parts.push(value.as_bytes());
                }
            }
            Layout::Unmigrated {
                associated_data: Some(associated_data),
                ..
            } => return associated_data.clone(),
            Layout::Unmigrated {
                kms_context,
                associated_data: None,
            } => {
                let sorted: BTreeMap<&String, &String> = kms_context.iter().collect();
                for (key, value) in sorted {
                    parts.push(key.as_bytes());
                    parts.push(value.as_bytes());
                }
            }
        }

        let mut associated_data = Vec::new();
        for part in parts {
            // Context values are capped far below 4 GiB.
            let length = u32::try_from(part.len()).unwrap_or(u32::MAX);
            associated_data.extend_from_slice(&length.to_be_bytes());
            associated_data.extend_from_slice(part);
        }
        associated_data
    }
}

fn check_value(key: &str, value: &str) -> Result<(), ContextError> {
    let malformed =
        value.is_empty() || value.contains('\0') || value.len() > MAX_CONTEXT_VALUE_BYTES;
    if malformed {
        return Err(ContextError::MalformedValue(key.to_owned()));
    }
    Ok(())
}

impl std::fmt::Debug for EncryptionContext {
    /// The purpose and version only: values are owner identities, such as
    /// mailbox addresses, that do not belong in logs.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EncryptionContext")
            .field("purpose", &self.purpose)
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}
