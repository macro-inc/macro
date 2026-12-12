//! Pre-populated synchronous [`opc_core::AssetStore`] and fail-closed `opcAssets` Loro reader.

use std::collections::{HashMap, HashSet};

use loro::{LoroDoc, LoroValue, ValueOrContainer};
use opc_core::{
    AssetDescriptor, AssetError, AssetStore, BlobRef, ContentType, PartPath, Sha256Hex,
};

use crate::error::OfficeAssetError;
use crate::policy::AssetPolicy;

/// Root `LoroMap` container name shared across Office format engines (`slides_core`,
/// `word_core`, and `sheets_core`) storing `PartPath -> AssetDescriptor` JSON entries.
pub const OPC_ASSETS_CONTAINER: &str = "opcAssets";

/// Pre-populated in-memory [`AssetStore`] with SHA-256 verification on every read and
/// content-hash deduplication on [`AssetStore::put_asset`].
///
/// `StagedAssetStore` never performs I/O and never fabricates synthetic [`BlobRef`] values:
/// calling [`AssetStore::put_asset`] for bytes that were not pre-staged fails closed with
/// [`AssetError::Storage`].
#[derive(Clone, Debug)]
pub struct StagedAssetStore {
    policy: AssetPolicy,
    by_ref: HashMap<BlobRef, Vec<u8>>,
    by_content: HashMap<(Sha256Hex, ContentType), AssetDescriptor>,
    total_bytes: usize,
}

impl Default for StagedAssetStore {
    fn default() -> Self {
        Self::new(AssetPolicy::default())
    }
}

impl StagedAssetStore {
    /// Creates an empty staged store governed by `policy`.
    pub fn new(policy: AssetPolicy) -> Self {
        Self {
            policy,
            by_ref: HashMap::new(),
            by_content: HashMap::new(),
            total_bytes: 0,
        }
    }

    /// Returns the active [`AssetPolicy`].
    pub fn policy(&self) -> AssetPolicy {
        self.policy
    }

    /// Number of unique [`BlobRef`] payloads currently staged in memory.
    pub fn len(&self) -> usize {
        self.by_ref.len()
    }

    /// Returns `true` when no payloads are staged.
    pub fn is_empty(&self) -> bool {
        self.by_ref.is_empty()
    }

    /// Aggregate bytes currently staged across unique [`BlobRef`] entries.
    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    /// Returns `true` if `blob_ref` is staged in memory.
    pub fn contains_ref(&self, blob_ref: &BlobRef) -> bool {
        self.by_ref.contains_key(blob_ref)
    }

    /// Looks up a pre-staged [`AssetDescriptor`] by its content SHA-256 and [`ContentType`].
    pub fn descriptor_for_content(
        &self,
        sha256: &Sha256Hex,
        content_type: &ContentType,
    ) -> Option<&AssetDescriptor> {
        self.by_content.get(&(sha256.clone(), content_type.clone()))
    }

    /// Inserts `bytes` under `descriptor` after verifying per-asset size, batch budget,
    /// exact byte length, and SHA-256 digest.
    pub fn insert_verified(
        &mut self,
        descriptor: AssetDescriptor,
        bytes: Vec<u8>,
    ) -> Result<(), OfficeAssetError> {
        let max_asset = self.policy.max_asset_bytes() as u64;
        let actual_len = bytes.len() as u64;
        if actual_len > max_asset {
            return Err(OfficeAssetError::TooLarge {
                byte_len: actual_len,
                limit: max_asset,
            });
        }

        if actual_len != descriptor.byte_len {
            return Err(OfficeAssetError::LengthMismatch {
                blob_ref: descriptor.blob_ref.clone(),
                expected: descriptor.byte_len,
                actual: actual_len,
            });
        }

        let actual_sha = Sha256Hex::digest(&bytes);
        if actual_sha != descriptor.sha256 {
            return Err(OfficeAssetError::HashMismatch {
                blob_ref: descriptor.blob_ref.clone(),
                expected: descriptor.sha256.clone(),
                actual: actual_sha,
            });
        }

        self.insert_checked_ref(descriptor.blob_ref.clone(), bytes)?;

        let content_key = (descriptor.sha256.clone(), descriptor.content_type.clone());
        self.by_content.entry(content_key).or_insert(descriptor);
        Ok(())
    }

    /// Inserts `bytes` by [`BlobRef`] after verifying per-asset size, batch budget, and
    /// `expected_sha256`, without requiring a [`ContentType`].
    ///
    /// Used by synchronous fallback adapters caching on-demand reads.
    pub fn insert_ref_verified(
        &mut self,
        blob_ref: BlobRef,
        expected_sha256: &Sha256Hex,
        bytes: Vec<u8>,
    ) -> Result<(), OfficeAssetError> {
        let max_asset = self.policy.max_asset_bytes() as u64;
        let actual_len = bytes.len() as u64;
        if actual_len > max_asset {
            return Err(OfficeAssetError::TooLarge {
                byte_len: actual_len,
                limit: max_asset,
            });
        }

        let actual_sha = Sha256Hex::digest(&bytes);
        if actual_sha != *expected_sha256 {
            return Err(OfficeAssetError::HashMismatch {
                blob_ref,
                expected: expected_sha256.clone(),
                actual: actual_sha,
            });
        }

        self.insert_checked_ref(blob_ref, bytes)
    }

    /// Inserts `bytes` under `descriptor` when the caller has already verified size,
    /// length, and SHA-256 digest, avoiding a redundant second hash pass.
    pub(crate) fn insert_preverified(
        &mut self,
        descriptor: AssetDescriptor,
        bytes: Vec<u8>,
    ) -> Result<(), OfficeAssetError> {
        debug_assert_eq!(bytes.len() as u64, descriptor.byte_len);
        debug_assert_eq!(Sha256Hex::digest(&bytes), descriptor.sha256);

        self.insert_checked_ref(descriptor.blob_ref.clone(), bytes)?;

        let content_key = (descriptor.sha256.clone(), descriptor.content_type.clone());
        self.by_content.entry(content_key).or_insert(descriptor);
        Ok(())
    }

    /// Registers an additional `(sha256, content_type) -> descriptor` alias pointing to an
    /// already-staged [`BlobRef`].
    pub(crate) fn register_content_alias(&mut self, descriptor: AssetDescriptor) {
        let content_key = (descriptor.sha256.clone(), descriptor.content_type.clone());
        self.by_content.entry(content_key).or_insert(descriptor);
    }

    fn insert_checked_ref(
        &mut self,
        blob_ref: BlobRef,
        bytes: Vec<u8>,
    ) -> Result<(), OfficeAssetError> {
        if let Some(existing) = self.by_ref.get(&blob_ref) {
            if existing.as_slice() != bytes.as_slice() {
                return Err(OfficeAssetError::CorruptAssetIndex(format!(
                    "conflicting payload staged for blob reference `{blob_ref}`"
                )));
            }
            return Ok(());
        }

        let max_batch = self.policy.max_batch_bytes() as u64;
        let projected = (self.total_bytes as u64).saturating_add(bytes.len() as u64);
        if projected > max_batch {
            return Err(OfficeAssetError::BatchBudgetExceeded {
                total_bytes: projected,
                limit: max_batch,
            });
        }

        self.total_bytes += bytes.len();
        self.by_ref.insert(blob_ref, bytes);
        Ok(())
    }
}

impl AssetStore for StagedAssetStore {
    fn put_asset(
        &mut self,
        bytes: &[u8],
        content_type: &ContentType,
    ) -> Result<AssetDescriptor, AssetError> {
        let max_asset = self.policy.max_asset_bytes() as u64;
        let byte_len = bytes.len() as u64;
        if byte_len > max_asset {
            return Err(AssetError::TooLarge {
                byte_len,
                limit: max_asset,
            });
        }

        let sha256 = Sha256Hex::digest(bytes);
        let Some(descriptor) = self.by_content.get(&(sha256, content_type.clone())) else {
            return Err(AssetError::Storage(
                "asset was not pre-staged in StagedAssetStore; stage binaries asynchronously before synchronous import"
                    .to_owned(),
            ));
        };

        if descriptor.byte_len != byte_len {
            return Err(AssetError::LengthMismatch {
                blob_ref: descriptor.blob_ref.clone(),
                expected: descriptor.byte_len,
                actual: byte_len,
            });
        }

        Ok(descriptor.clone())
    }

    fn get_asset(
        &self,
        blob_ref: &BlobRef,
        expected_sha256: &Sha256Hex,
    ) -> Result<Vec<u8>, AssetError> {
        let Some(bytes) = self.by_ref.get(blob_ref) else {
            return Err(AssetError::NotFound(blob_ref.clone()));
        };

        let max_asset = self.policy.max_asset_bytes() as u64;
        let byte_len = bytes.len() as u64;
        if byte_len > max_asset {
            return Err(AssetError::TooLarge {
                byte_len,
                limit: max_asset,
            });
        }

        let actual_sha = Sha256Hex::digest(bytes);
        if actual_sha != *expected_sha256 {
            return Err(AssetError::HashMismatch {
                blob_ref: blob_ref.clone(),
                expected: expected_sha256.clone(),
                actual: actual_sha,
            });
        }

        Ok(bytes.clone())
    }
}

/// Reads and validates every `(PartPath, AssetDescriptor)` entry from the root `"opcAssets"`
/// `LoroMap` of `doc`, returning a deterministically sorted list.
///
/// Fails closed with [`OfficeAssetError::CorruptAssetIndex`] if any key is not a valid
/// [`PartPath`], if any value is not a UTF-8 string (for example an inline binary payload),
/// or if any entry fails [`AssetDescriptor`] JSON validation.
pub fn collect_loro_asset_descriptors(
    doc: &LoroDoc,
) -> Result<Vec<(PartPath, AssetDescriptor)>, OfficeAssetError> {
    let assets_map = doc.get_map(OPC_ASSETS_CONTAINER);
    let mut keys: Vec<String> = assets_map.keys().map(|k| k.to_string()).collect();
    keys.sort();

    let mut entries = Vec::with_capacity(keys.len());
    let mut seen_opc_keys: HashSet<String> = HashSet::with_capacity(keys.len());
    for key in keys {
        let path = PartPath::parse(&key).map_err(|err| {
            OfficeAssetError::CorruptAssetIndex(format!(
                "invalid OPC part path `{key}` in `{OPC_ASSETS_CONTAINER}`: {err}"
            ))
        })?;

        if !seen_opc_keys.insert(path.opc_key()) {
            return Err(OfficeAssetError::CorruptAssetIndex(format!(
                "duplicate or case-colliding OPC part path `{path}` in `{OPC_ASSETS_CONTAINER}`"
            )));
        }

        let raw_json = match assets_map.get(&key) {
            Some(ValueOrContainer::Value(LoroValue::String(text))) => text.to_string(),
            _ => {
                return Err(OfficeAssetError::CorruptAssetIndex(format!(
                    "expected JSON string descriptor for `{key}` in `{OPC_ASSETS_CONTAINER}`"
                )));
            }
        };

        let descriptor: AssetDescriptor = serde_json::from_str(&raw_json).map_err(|err| {
            OfficeAssetError::CorruptAssetIndex(format!(
                "invalid asset descriptor JSON for `{key}` in `{OPC_ASSETS_CONTAINER}`: {err}"
            ))
        })?;

        entries.push((path, descriptor));
    }

    entries.sort_by(|(a, _), (b, _)| a.cmp(b));
    Ok(entries)
}

#[cfg(test)]
mod test;
