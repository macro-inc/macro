//! Deterministic in-memory [`opc_core::AssetStore`] with deduplication, counters, and fault injection.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use opc_core::{AssetDescriptor, AssetError, AssetStore, BlobRef, ContentType, Sha256Hex};

#[derive(Clone, Debug)]
struct StoredBlob {
    bytes: Vec<u8>,
    content_type: ContentType,
}

/// Deterministic in-memory [`AssetStore`] for conformance tests and unit suites.
///
/// Assigns content-addressed `sfs:<sha256>` references, deduplicates identical
/// payloads, verifies SHA-256 digests on every read, records call counts, and
/// provides fault-injection hooks ([`Self::corrupt_blob`], [`Self::delete_blob`]).
#[derive(Debug, Default)]
pub struct FakeAssetStore {
    blobs: HashMap<BlobRef, StoredBlob>,
    put_count: usize,
    get_count: AtomicUsize,
    max_blob_size: Option<u64>,
}

impl Clone for FakeAssetStore {
    fn clone(&self) -> Self {
        Self {
            blobs: self.blobs.clone(),
            put_count: self.put_count,
            get_count: AtomicUsize::new(self.get_count.load(Ordering::Relaxed)),
            max_blob_size: self.max_blob_size,
        }
    }
}

impl FakeAssetStore {
    /// Creates an empty in-memory asset store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Configures an optional maximum accepted asset byte length.
    pub fn set_max_blob_size(&mut self, limit: Option<u64>) {
        self.max_blob_size = limit;
    }

    /// Number of distinct blobs currently stored.
    pub fn len(&self) -> usize {
        self.blobs.len()
    }

    /// Whether no blobs are stored.
    pub fn is_empty(&self) -> bool {
        self.blobs.is_empty()
    }

    /// Total number of [`AssetStore::put_asset`] calls made.
    pub fn put_count(&self) -> usize {
        self.put_count
    }

    /// Total number of [`AssetStore::get_asset`] calls made.
    pub fn get_count(&self) -> usize {
        self.get_count.load(Ordering::Relaxed)
    }

    /// Whether a blob exists for `blob_ref`.
    pub fn contains(&self, blob_ref: &BlobRef) -> bool {
        self.blobs.contains_key(blob_ref)
    }

    /// Fault injection: overwrites the bytes stored under `blob_ref` so the next
    /// [`AssetStore::get_asset`] triggers [`AssetError::HashMismatch`].
    pub fn corrupt_blob(&mut self, blob_ref: &BlobRef, corrupted_bytes: Vec<u8>) -> bool {
        if let Some(entry) = self.blobs.get_mut(blob_ref) {
            entry.bytes = corrupted_bytes;
            true
        } else {
            false
        }
    }

    /// Fault injection: deletes `blob_ref` so the next [`AssetStore::get_asset`]
    /// triggers [`AssetError::NotFound`].
    pub fn delete_blob(&mut self, blob_ref: &BlobRef) -> bool {
        self.blobs.remove(blob_ref).is_some()
    }

    /// Copies all blobs from `other` that are not already present in `self`.
    pub fn merge_from(&mut self, other: &Self) {
        for (blob_ref, stored) in &other.blobs {
            self.blobs
                .entry(blob_ref.clone())
                .or_insert_with(|| stored.clone());
        }
    }

    /// Returns the stored content type for `blob_ref`, if present.
    pub fn content_type_of(&self, blob_ref: &BlobRef) -> Option<&ContentType> {
        self.blobs.get(blob_ref).map(|s| &s.content_type)
    }
}

impl AssetStore for FakeAssetStore {
    fn put_asset(
        &mut self,
        bytes: &[u8],
        content_type: &ContentType,
    ) -> Result<AssetDescriptor, AssetError> {
        self.put_count += 1;
        let byte_len = bytes.len() as u64;
        if let Some(limit) = self.max_blob_size
            && byte_len > limit
        {
            return Err(AssetError::TooLarge { byte_len, limit });
        }

        let sha256 = Sha256Hex::digest(bytes);
        let blob_ref = BlobRef::from_id(sha256.as_str())
            .expect("64-char lowercase hex digest is always a valid BlobRef id");
        self.blobs
            .entry(blob_ref.clone())
            .or_insert_with(|| StoredBlob {
                bytes: bytes.to_vec(),
                content_type: content_type.clone(),
            });

        Ok(AssetDescriptor {
            blob_ref,
            sha256,
            content_type: content_type.clone(),
            byte_len,
        })
    }

    fn get_asset(
        &self,
        blob_ref: &BlobRef,
        expected_sha256: &Sha256Hex,
    ) -> Result<Vec<u8>, AssetError> {
        self.get_count.fetch_add(1, Ordering::Relaxed);
        let stored = self
            .blobs
            .get(blob_ref)
            .ok_or_else(|| AssetError::NotFound(blob_ref.clone()))?;
        let actual = Sha256Hex::digest(&stored.bytes);
        if &actual != expected_sha256 {
            return Err(AssetError::HashMismatch {
                blob_ref: blob_ref.clone(),
                expected: expected_sha256.clone(),
                actual,
            });
        }
        Ok(stored.bytes.clone())
    }
}

#[cfg(test)]
mod test;
