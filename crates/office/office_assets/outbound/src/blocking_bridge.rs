//! Synchronous [`opc_core::AssetStore`] bridge for running pure Office engines inside
//! `tokio::task::spawn_blocking` with pre-staged caching and on-demand async fallback.

use std::sync::Mutex;

use office_assets_core::{AssetDocumentScope, AsyncAssetBlobStore, StagedAssetStore};
use opc_core::{AssetDescriptor, AssetError, AssetStore, BlobRef, ContentType, Sha256Hex};
use tokio::runtime::Handle;

/// Error returned by [`run_engine_blocking`].
#[derive(Debug, thiserror::Error)]
pub enum BlockingBridgeError<E> {
    /// The synchronous Office engine closure returned an error.
    #[error(transparent)]
    Engine(E),
    /// The `tokio::task::spawn_blocking` task failed to join.
    #[error("blocking office engine task failed: {0}")]
    Join(#[from] tokio::task::JoinError),
}

/// Synchronous [`AssetStore`] adapter for `tokio::task::spawn_blocking` callers.
///
/// Serves hits out of its pre-populated [`StagedAssetStore`] (deduplicating uploads by
/// `(Sha256Hex, ContentType)` and caching reads by [`BlobRef`]), verifies SHA-256 on every
/// read, enforces per-asset and batch byte budgets, and falls back to
/// `Handle::block_on(store.put_blob / get_blob)` scoped to `scope` on cache misses.
///
/// When constructed with `allow_writes = false` (read-only export mode),
/// [`AssetStore::put_asset`] always fails closed.
pub struct BlockingAssetBridge<S> {
    store: S,
    handle: Handle,
    scope: AssetDocumentScope,
    allow_writes: bool,
    staged: Mutex<StagedAssetStore>,
}

impl<S: AsyncAssetBlobStore> BlockingAssetBridge<S> {
    /// Creates a bridge scoped to `scope` with explicit write permission (`allow_writes = false`
    /// disables writes for read-only export) and pre-populated `staged` cache.
    pub fn new(
        store: S,
        handle: Handle,
        scope: AssetDocumentScope,
        allow_writes: bool,
        staged: StagedAssetStore,
    ) -> Self {
        Self {
            store,
            handle,
            scope,
            allow_writes,
            staged: Mutex::new(staged),
        }
    }

    /// Creates a read-only bridge (writes via [`AssetStore::put_asset`] fail closed).
    pub fn read_only(
        store: S,
        handle: Handle,
        scope: AssetDocumentScope,
        staged: StagedAssetStore,
    ) -> Self {
        Self::new(store, handle, scope, false, staged)
    }

    /// Creates a read-write bridge uploading newly encountered assets under `scope`.
    pub fn read_write(
        store: S,
        handle: Handle,
        scope: AssetDocumentScope,
        staged: StagedAssetStore,
    ) -> Self {
        Self::new(store, handle, scope, true, staged)
    }

    /// Consumes the bridge and returns its updated [`StagedAssetStore`].
    pub fn into_staged(self) -> StagedAssetStore {
        self.staged
            .into_inner()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl<S: AsyncAssetBlobStore> AssetStore for BlockingAssetBridge<S> {
    fn put_asset(
        &mut self,
        bytes: &[u8],
        content_type: &ContentType,
    ) -> Result<AssetDescriptor, AssetError> {
        if !self.allow_writes {
            return Err(AssetError::Storage(
                "asset writes are disabled in read-only export mode".to_owned(),
            ));
        }

        let byte_len = bytes.len() as u64;

        // Enforce per-asset size limit before hashing or allocating.
        let max_asset = {
            let staged = self
                .staged
                .lock()
                .map_err(|_| AssetError::Storage("asset bridge cache lock poisoned".to_owned()))?;
            staged.policy().max_asset_bytes() as u64
        };
        if byte_len > max_asset {
            return Err(AssetError::TooLarge {
                byte_len,
                limit: max_asset,
            });
        }

        let sha256 = Sha256Hex::digest(bytes);

        {
            let staged = self
                .staged
                .lock()
                .map_err(|_| AssetError::Storage("asset bridge cache lock poisoned".to_owned()))?;

            if let Some(existing) = staged.descriptor_for_content(&sha256, content_type) {
                if existing.byte_len != byte_len {
                    return Err(AssetError::LengthMismatch {
                        blob_ref: existing.blob_ref.clone(),
                        expected: existing.byte_len,
                        actual: byte_len,
                    });
                }
                return Ok(existing.clone());
            }

            let max_batch = staged.policy().max_batch_bytes() as u64;
            let projected = (staged.total_bytes() as u64).saturating_add(byte_len);
            if projected > max_batch {
                return Err(AssetError::TooLarge {
                    byte_len: projected,
                    limit: max_batch,
                });
            }
        }

        let blob_ref = self
            .handle
            .block_on(
                self.store
                    .put_blob(&self.scope, &sha256, content_type, bytes.to_vec()),
            )
            .map_err(AssetError::from)?;

        let descriptor = AssetDescriptor {
            blob_ref,
            sha256,
            content_type: content_type.clone(),
            byte_len,
        };

        let mut staged = self
            .staged
            .lock()
            .map_err(|_| AssetError::Storage("asset bridge cache lock poisoned".to_owned()))?;
        staged
            .insert_verified(descriptor.clone(), bytes.to_vec())
            .map_err(AssetError::from)?;
        Ok(descriptor)
    }

    fn get_asset(
        &self,
        blob_ref: &BlobRef,
        expected_sha256: &Sha256Hex,
    ) -> Result<Vec<u8>, AssetError> {
        let read_limit = {
            let staged = self
                .staged
                .lock()
                .map_err(|_| AssetError::Storage("asset bridge cache lock poisoned".to_owned()))?;
            if staged.contains_ref(blob_ref) {
                return staged.get_asset(blob_ref, expected_sha256);
            }

            let policy = staged.policy();
            let remaining_batch = policy
                .max_batch_bytes()
                .saturating_sub(staged.total_bytes());
            policy.max_asset_bytes().min(remaining_batch)
        };

        let stored = self
            .handle
            .block_on(self.store.get_blob(&self.scope, blob_ref, read_limit))
            .map_err(AssetError::from)?;

        // `insert_ref_verified` enforces `max_asset_bytes`, SHA-256, and batch budget in one pass.
        let mut staged = self
            .staged
            .lock()
            .map_err(|_| AssetError::Storage("asset bridge cache lock poisoned".to_owned()))?;
        staged
            .insert_ref_verified(blob_ref.clone(), expected_sha256, stored.bytes.clone())
            .map_err(AssetError::from)?;
        Ok(stored.bytes)
    }
}

/// Runs a synchronous Office engine closure on `tokio::task::spawn_blocking` with a
/// [`BlockingAssetBridge`] backed by `store`, `scope`, and pre-populated `staged` cache.
///
/// Pass `allow_writes = true` for operations that may store new binary assets (`import`,
/// `apply_edit`) and `allow_writes = false` for read-only `export`.
pub async fn run_engine_blocking<S, T, E, F>(
    store: S,
    scope: AssetDocumentScope,
    allow_writes: bool,
    staged: StagedAssetStore,
    f: F,
) -> Result<T, BlockingBridgeError<E>>
where
    S: AsyncAssetBlobStore + 'static,
    T: Send + 'static,
    E: Send + 'static,
    F: FnOnce(&mut BlockingAssetBridge<S>) -> Result<T, E> + Send + 'static,
{
    let handle = Handle::current();
    let mut bridge = BlockingAssetBridge::new(store, handle, scope, allow_writes, staged);
    tokio::task::spawn_blocking(move || f(&mut bridge))
        .await
        .map_err(BlockingBridgeError::Join)?
        .map_err(BlockingBridgeError::Engine)
}

#[cfg(test)]
mod test;
