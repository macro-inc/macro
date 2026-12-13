//! Validated asset references, SHA-256 digests, XML fragments, and asset descriptors.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};

use crate::error::ValidationError;
use crate::types::media::ContentType;

const DOC_BLOB_REF_PREFIX: &str = "doc:";
const SFS_BLOB_REF_PREFIX: &str = "sfs:";
const MAX_BLOB_REF_ID_LEN: usize = 256;
const SHA256_HEX_LEN: usize = 64;

/// Validated opaque Office binary asset reference (`doc:<sha256>` or legacy `sfs:<id>`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlobRef(String);

impl BlobRef {
    /// Parses and validates a `BlobRef` of the form `doc:<id>` or `sfs:<id>`.
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        const KIND: &str = "BlobRef";
        if raw.is_empty() {
            return Err(ValidationError::Empty { kind: KIND });
        }
        let id = if let Some(id) = raw.strip_prefix(DOC_BLOB_REF_PREFIX) {
            id
        } else if let Some(id) = raw.strip_prefix(SFS_BLOB_REF_PREFIX) {
            id
        } else {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "must start with 'doc:' or 'sfs:'",
            });
        };
        validate_blob_id(id)?;
        Ok(Self(raw.to_owned()))
    }

    /// Constructs a validated `doc:<sha256>` [`BlobRef`] for a private document-scoped asset.
    pub fn from_document_sha256(sha256: &Sha256Hex) -> Self {
        Self(format!("{DOC_BLOB_REF_PREFIX}{}", sha256.as_str()))
    }

    /// Constructs a validated `doc:<id>` [`BlobRef`] from an unprefixed identifier.
    pub fn from_document_id(id: &str) -> Result<Self, ValidationError> {
        validate_blob_id(id)?;
        Ok(Self(format!("{DOC_BLOB_REF_PREFIX}{id}")))
    }

    /// Constructs a validated `sfs:<id>` [`BlobRef`] from an unprefixed asset identifier.
    pub fn from_id(id: &str) -> Result<Self, ValidationError> {
        validate_blob_id(id)?;
        Ok(Self(format!("{SFS_BLOB_REF_PREFIX}{id}")))
    }

    /// Full `<scheme>:<id>` reference string.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Storage scheme prefix without the trailing colon (`"doc"` or `"sfs"`).
    pub fn scheme(&self) -> &str {
        self.0.split_once(':').map_or("", |(scheme, _)| scheme)
    }

    /// Identifier portion after `<scheme>:`.
    pub fn id(&self) -> &str {
        self.0.split_once(':').map_or("", |(_, id)| id)
    }
}

fn validate_blob_id(id: &str) -> Result<(), ValidationError> {
    const KIND: &str = "BlobRef";
    if id.is_empty() {
        return Err(ValidationError::Empty { kind: KIND });
    }
    if id.len() > MAX_BLOB_REF_ID_LEN {
        return Err(ValidationError::InvalidFormat {
            kind: KIND,
            reason: "identifier exceeds maximum length of 256 bytes",
        });
    }
    if id == "." || id == ".." || id.contains("..") {
        return Err(ValidationError::PathTraversal {
            kind: KIND,
            reason: "dot-dot sequences are not allowed in blob identifier",
        });
    }
    if !id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(ValidationError::InvalidFormat {
            kind: KIND,
            reason: "identifier may only contain ASCII alphanumeric, '-', '_', and '.'",
        });
    }
    Ok(())
}

impl fmt::Display for BlobRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for BlobRef {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl AsRef<str> for BlobRef {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Serialize for BlobRef {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for BlobRef {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Validated lowercase 64-character hexadecimal SHA-256 digest.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Sha256Hex(String);

impl Sha256Hex {
    /// Computes the lowercase hexadecimal SHA-256 digest of `bytes`.
    pub fn digest(bytes: &[u8]) -> Self {
        let hash = Sha256::digest(bytes);
        Self(hex::encode(hash))
    }

    /// Parses and validates an exact 64-character lowercase hexadecimal digest.
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        const KIND: &str = "Sha256Hex";
        if raw.len() != SHA256_HEX_LEN {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "must be exactly 64 lowercase hexadecimal characters",
            });
        }
        if !raw.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "must contain only lowercase hexadecimal digits [0-9a-f]",
            });
        }
        Ok(Self(raw.to_owned()))
    }

    /// Underlying 64-character lowercase hexadecimal string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Sha256Hex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for Sha256Hex {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl AsRef<str> for Sha256Hex {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Serialize for Sha256Hex {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Sha256Hex {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Exact UTF-8 XML text fragment with byte-exact accessors and content hashing.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct XmlFragment(String);

impl XmlFragment {
    /// Wraps an already-validated UTF-8 XML string.
    pub fn new(xml: impl Into<String>) -> Self {
        Self(xml.into())
    }

    /// Validates that `bytes` are UTF-8 and wraps them as an [`XmlFragment`].
    pub fn from_utf8(bytes: Vec<u8>) -> Result<Self, ValidationError> {
        let text = String::from_utf8(bytes).map_err(|source| ValidationError::InvalidUtf8 {
            kind: "XmlFragment",
            source,
        })?;
        Ok(Self(text))
    }

    /// Exact UTF-8 XML string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Exact UTF-8 XML byte slice.
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    /// Consumes the fragment and returns its UTF-8 bytes.
    pub fn into_bytes(self) -> Vec<u8> {
        self.0.into_bytes()
    }

    /// SHA-256 digest of the exact UTF-8 XML bytes.
    pub fn sha256(&self) -> Sha256Hex {
        Sha256Hex::digest(self.0.as_bytes())
    }
}

impl fmt::Display for XmlFragment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<String> for XmlFragment {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for XmlFragment {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

/// Metadata describing an offloaded binary asset stored in an [`crate::AssetStore`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetDescriptor {
    /// Opaque reference in the backing asset store.
    pub blob_ref: BlobRef,
    /// SHA-256 digest of the raw asset bytes.
    pub sha256: Sha256Hex,
    /// MIME / OPC content type of the asset.
    pub content_type: ContentType,
    /// Exact length of the raw asset bytes.
    pub byte_len: u64,
}
