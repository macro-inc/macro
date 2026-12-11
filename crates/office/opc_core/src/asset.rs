//! Synchronous, zero-I/O binary asset storage port and OPC binary part helpers.

use crate::error::{AssetError, OpcError};
use crate::package::OpcPackage;
use crate::types::{AssetDescriptor, BlobRef, ContentType, PartPath, Sha256Hex};

/// Pure synchronous asset store contract for offloading binary OPC parts
/// (images, media, embedded objects, fonts) out of CRDT state.
pub trait AssetStore {
    /// Stores raw asset `bytes` with `content_type` and returns its verified descriptor.
    fn put_asset(
        &mut self,
        bytes: &[u8],
        content_type: &ContentType,
    ) -> Result<AssetDescriptor, AssetError>;

    /// Retrieves raw asset bytes for `blob_ref`, verifying their SHA-256 matches `expected_sha256`.
    fn get_asset(
        &self,
        blob_ref: &BlobRef,
        expected_sha256: &Sha256Hex,
    ) -> Result<Vec<u8>, AssetError>;
}

/// Extracts a binary part from `package` and stores its raw bytes in `assets`.
///
/// Returns [`OpcError::MissingContentType`] if `path` has no registered content
/// type in `[Content_Types].xml`.
pub fn extract_binary_part(
    package: &OpcPackage,
    path: &PartPath,
    assets: &mut dyn AssetStore,
) -> Result<AssetDescriptor, OpcError> {
    let bytes = package.read_part(path)?;
    let content_type = package
        .content_type_of(path)
        .ok_or_else(|| OpcError::MissingContentType(path.clone()))?;
    let descriptor = assets.put_asset(&bytes, content_type)?;
    Ok(descriptor)
}

/// Fetches a binary asset from `assets`, verifies its SHA-256 digest and byte length,
/// and writes it into `package` at `path`.
pub fn materialize_binary_part(
    package: &mut OpcPackage,
    path: PartPath,
    descriptor: &AssetDescriptor,
    assets: &dyn AssetStore,
) -> Result<(), OpcError> {
    let bytes = assets.get_asset(&descriptor.blob_ref, &descriptor.sha256)?;
    let actual_len = bytes.len() as u64;
    if actual_len != descriptor.byte_len {
        return Err(OpcError::Asset(AssetError::LengthMismatch {
            blob_ref: descriptor.blob_ref.clone(),
            expected: descriptor.byte_len,
            actual: actual_len,
        }));
    }
    let actual_sha = Sha256Hex::digest(&bytes);
    if actual_sha != descriptor.sha256 {
        return Err(OpcError::Asset(AssetError::HashMismatch {
            blob_ref: descriptor.blob_ref.clone(),
            expected: descriptor.sha256.clone(),
            actual: actual_sha,
        }));
    }

    let needs_override = package.content_type_of(&path) != Some(&descriptor.content_type);
    let override_ct = needs_override.then(|| descriptor.content_type.clone());
    package.write_part(path, bytes, override_ct)?;
    Ok(())
}

#[cfg(test)]
mod test;
