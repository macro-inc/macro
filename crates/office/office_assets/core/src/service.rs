//! Async orchestration for staging binary OPC parts before `import` and prefetching
//! verified blobs before `export`.

use std::collections::BTreeMap;

use futures::stream::{self, StreamExt, TryStreamExt};
use loro::LoroDoc;
use macro_user_id::user_id::MacroUserIdStr;
use opc_core::{AssetDescriptor, BlobRef, ContentType, OpcError, OpcPackage, PartPath, Sha256Hex};

use crate::error::OfficeAssetError;
use crate::policy::{AssetPolicy, asset_upload_filename};
use crate::ports::AsyncAssetBlobStore;
use crate::staged::{StagedAssetStore, collect_loro_asset_descriptors};

/// Coordinates bounded-concurrency binary asset uploads and downloads over an
/// [`AsyncAssetBlobStore`] for synchronous [`opc_core::OfficeEngine`] pipelines.
#[derive(Clone, Debug)]
pub struct OfficeAssetOrchestrator<S> {
    store: S,
    policy: AssetPolicy,
}

impl<S: AsyncAssetBlobStore> OfficeAssetOrchestrator<S> {
    /// Creates an orchestrator with [`AssetPolicy::default()`].
    pub fn new(store: S) -> Self {
        Self {
            store,
            policy: AssetPolicy::default(),
        }
    }

    /// Creates an orchestrator enforcing `policy`.
    pub fn with_policy(store: S, policy: AssetPolicy) -> Self {
        Self { store, policy }
    }

    /// Returns the active [`AssetPolicy`].
    pub fn policy(&self) -> AssetPolicy {
        self.policy
    }

    /// Returns a reference to the backing [`AsyncAssetBlobStore`].
    pub fn store(&self) -> &S {
        &self.store
    }

    /// Uploads a single binary asset owned by `owner`, verifying size limits and returning
    /// its content-hashed [`AssetDescriptor`].
    pub async fn upload_blob(
        &self,
        owner: &MacroUserIdStr<'_>,
        bytes: Vec<u8>,
        content_type: &ContentType,
        filename_hint: Option<&str>,
    ) -> Result<AssetDescriptor, OfficeAssetError> {
        let max_asset = self.policy.max_asset_bytes() as u64;
        let byte_len = bytes.len() as u64;
        if byte_len > max_asset {
            return Err(OfficeAssetError::TooLarge {
                byte_len,
                limit: max_asset,
            });
        }

        let sha256 = Sha256Hex::digest(&bytes);
        let filename = asset_upload_filename(&sha256, content_type, filename_hint);
        let blob_ref = self
            .store
            .put_blob(owner, &filename, content_type, bytes)
            .await?;
        let blob_ref =
            BlobRef::parse(blob_ref.as_str()).map_err(OfficeAssetError::InvalidBlobRef)?;

        Ok(AssetDescriptor {
            blob_ref,
            sha256,
            content_type: content_type.clone(),
            byte_len,
        })
    }

    /// Reads all asset descriptors from `doc`'s `"opcAssets"` map and prefetches them into a
    /// verified [`StagedAssetStore`] ready for synchronous [`opc_core::OfficeEngine::export`].
    pub async fn prefetch_for_export(
        &self,
        doc: &LoroDoc,
    ) -> Result<StagedAssetStore, OfficeAssetError> {
        let entries = collect_loro_asset_descriptors(doc)?;
        let descriptors: Vec<AssetDescriptor> = entries.into_iter().map(|(_, desc)| desc).collect();
        self.prefetch_descriptors(&descriptors).await
    }

    /// Prefetches a set of [`AssetDescriptor`]s with deduplication, conflict rejection,
    /// upfront per-asset + batch budget checks, bounded concurrency, and per-blob length
    /// + SHA-256 verification.
    pub async fn prefetch_descriptors(
        &self,
        descriptors: &[AssetDescriptor],
    ) -> Result<StagedAssetStore, OfficeAssetError> {
        let mut unique: BTreeMap<BlobRef, (AssetDescriptor, Vec<AssetDescriptor>)> =
            BTreeMap::new();

        for desc in descriptors {
            match unique.get_mut(&desc.blob_ref) {
                Some((canonical, aliases)) => {
                    if canonical.sha256 != desc.sha256 || canonical.byte_len != desc.byte_len {
                        return Err(OfficeAssetError::CorruptAssetIndex(format!(
                            "conflicting asset descriptors for blob reference `{}`",
                            desc.blob_ref
                        )));
                    }
                    if canonical.content_type != desc.content_type {
                        aliases.push(desc.clone());
                    }
                }
                None => {
                    unique.insert(desc.blob_ref.clone(), (desc.clone(), Vec::new()));
                }
            }
        }

        let max_asset = self.policy.max_asset_bytes() as u64;
        let max_batch = self.policy.max_batch_bytes() as u64;
        let mut total_bytes: u64 = 0;

        for (desc, _) in unique.values() {
            if desc.byte_len > max_asset {
                return Err(OfficeAssetError::TooLarge {
                    byte_len: desc.byte_len,
                    limit: max_asset,
                });
            }
            total_bytes = total_bytes.saturating_add(desc.byte_len);
            if total_bytes > max_batch {
                return Err(OfficeAssetError::BatchBudgetExceeded {
                    total_bytes,
                    limit: max_batch,
                });
            }
        }

        let fetched: Vec<(AssetDescriptor, Vec<AssetDescriptor>, Vec<u8>)> =
            stream::iter(unique.into_values())
                .map(|(desc, aliases)| async move {
                    let expected_len =
                        usize::try_from(desc.byte_len).map_err(|_| OfficeAssetError::TooLarge {
                            byte_len: desc.byte_len,
                            limit: max_asset,
                        })?;

                    let bytes = match self.store.get_blob(&desc.blob_ref, expected_len).await {
                        Ok(bytes) => bytes,
                        Err(OfficeAssetError::TooLarge { byte_len, .. }) => {
                            return Err(OfficeAssetError::LengthMismatch {
                                blob_ref: desc.blob_ref.clone(),
                                expected: desc.byte_len,
                                actual: byte_len,
                            });
                        }
                        Err(err) => return Err(err),
                    };

                    let actual_len = bytes.len() as u64;
                    if actual_len != desc.byte_len {
                        return Err(OfficeAssetError::LengthMismatch {
                            blob_ref: desc.blob_ref.clone(),
                            expected: desc.byte_len,
                            actual: actual_len,
                        });
                    }

                    let actual_sha = Sha256Hex::digest(&bytes);
                    if actual_sha != desc.sha256 {
                        return Err(OfficeAssetError::HashMismatch {
                            blob_ref: desc.blob_ref.clone(),
                            expected: desc.sha256.clone(),
                            actual: actual_sha,
                        });
                    }

                    Ok((desc, aliases, bytes))
                })
                .buffer_unordered(self.policy.max_concurrency())
                .try_collect()
                .await?;

        let mut staged = StagedAssetStore::new(self.policy);
        for (desc, aliases, bytes) in fetched {
            staged.insert_preverified(desc, bytes)?;
            for alias in aliases {
                staged.register_content_alias(alias);
            }
        }
        Ok(staged)
    }

    /// Deduplicates `items` by `(Sha256Hex, ContentType)`, enforces per-asset and batch
    /// budgets before any upload, uploads unique blobs concurrently, and returns a
    /// [`StagedAssetStore`] populated with real storage [`BlobRef`]s.
    pub async fn stage_blobs(
        &self,
        owner: &MacroUserIdStr<'_>,
        items: Vec<(Option<String>, ContentType, Vec<u8>)>,
    ) -> Result<StagedAssetStore, OfficeAssetError> {
        let max_asset = self.policy.max_asset_bytes() as u64;
        let max_batch = self.policy.max_batch_bytes() as u64;

        let mut unique: BTreeMap<(Sha256Hex, ContentType), (Option<String>, Vec<u8>)> =
            BTreeMap::new();

        for (hint, content_type, bytes) in items {
            let byte_len = bytes.len() as u64;
            if byte_len > max_asset {
                return Err(OfficeAssetError::TooLarge {
                    byte_len,
                    limit: max_asset,
                });
            }

            let sha256 = Sha256Hex::digest(&bytes);
            unique
                .entry((sha256, content_type))
                .or_insert((hint, bytes));
        }

        let mut total_bytes: u64 = 0;
        for (_, bytes) in unique.values() {
            total_bytes = total_bytes.saturating_add(bytes.len() as u64);
            if total_bytes > max_batch {
                return Err(OfficeAssetError::BatchBudgetExceeded {
                    total_bytes,
                    limit: max_batch,
                });
            }
        }

        let uploaded: Vec<(AssetDescriptor, Vec<u8>)> = stream::iter(unique)
            .map(|((sha256, content_type), (hint, bytes))| async move {
                let byte_len = bytes.len() as u64;
                let filename = asset_upload_filename(&sha256, &content_type, hint.as_deref());
                let blob_ref = self
                    .store
                    .put_blob(owner, &filename, &content_type, bytes.clone())
                    .await?;
                let blob_ref =
                    BlobRef::parse(blob_ref.as_str()).map_err(OfficeAssetError::InvalidBlobRef)?;

                let descriptor = AssetDescriptor {
                    blob_ref,
                    sha256,
                    content_type,
                    byte_len,
                };
                Ok::<_, OfficeAssetError>((descriptor, bytes))
            })
            .buffer_unordered(self.policy.max_concurrency())
            .try_collect()
            .await?;

        let mut staged = StagedAssetStore::new(self.policy);
        for (descriptor, bytes) in uploaded {
            staged.insert_preverified(descriptor, bytes)?;
        }
        Ok(staged)
    }

    /// Unpacks `package_bytes`, extracts all binary/media/font/embedding/non-XML OPC parts,
    /// uploads unique payloads through [`Self::stage_blobs`], and returns a [`StagedAssetStore`]
    /// ready for synchronous [`opc_core::OfficeEngine::import`].
    pub async fn stage_package_binaries(
        &self,
        owner: &MacroUserIdStr<'_>,
        package_bytes: &[u8],
    ) -> Result<StagedAssetStore, OfficeAssetError> {
        let package = OpcPackage::open(package_bytes)?;
        let max_asset = self.policy.max_asset_bytes() as u64;
        let mut items = Vec::new();

        for path in package.part_paths() {
            if path.is_content_types() {
                continue;
            }

            let raw_bytes = package.read_part(path)?;
            if path.is_rels_part()
                && path.rels_source().is_some()
                && std::str::from_utf8(raw_bytes.as_ref()).is_ok()
            {
                continue;
            }

            let content_type = package
                .content_type_of(path)
                .ok_or_else(|| OpcError::MissingContentType(path.clone()))?;

            if is_binary_part(path, content_type, raw_bytes.as_ref()) {
                let byte_len = raw_bytes.len() as u64;
                if byte_len > max_asset {
                    return Err(OfficeAssetError::TooLarge {
                        byte_len,
                        limit: max_asset,
                    });
                }
                items.push((
                    Some(path.as_str().to_owned()),
                    content_type.clone(),
                    raw_bytes.into_owned(),
                ));
            }
        }

        self.stage_blobs(owner, items).await
    }
}

/// Anchored lowercase OPC directory prefixes whose parts are always offloaded as binary assets
/// across `slides_core`, `word_core`, and `sheets_core`.
const BINARY_DIR_PREFIXES: &[&str] = &[
    "/ppt/media/",
    "/ppt/fonts/",
    "/ppt/embeddings/",
    "/word/media/",
    "/word/fonts/",
    "/word/embeddings/",
    "/word/activex/",
    "/xl/media/",
    "/xl/fonts/",
    "/xl/embeddings/",
    "/xl/printersettings/",
];

/// Classifies whether an OPC part should be offloaded through [`opc_core::AssetStore`]
/// rather than stored inline as UTF-8 XML in Loro.
///
/// Matches the classification rules shared across `slides_core`, `word_core`, and
/// `sheets_core`: valid UTF-8 `.rels` and `[Content_Types].xml` parts return `false`, while
/// anchored OOXML media/fonts/embeddings/ActiveX/printerSettings directories, `.bin` parts,
/// `image/*` / `audio/*` / `video/*` / `font/*` / VBA / OLE content types, non-XML parts,
/// and non-UTF-8 parts return `true`.
pub fn is_binary_part(path: &PartPath, content_type: &ContentType, bytes: &[u8]) -> bool {
    if path.is_content_types() {
        return false;
    }

    if path.is_rels_part() && path.rels_source().is_some() && std::str::from_utf8(bytes).is_ok() {
        return false;
    }

    let lower_path = path.opc_key();
    if BINARY_DIR_PREFIXES
        .iter()
        .any(|prefix| lower_path.starts_with(prefix))
    {
        return true;
    }

    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("bin"))
    {
        return true;
    }

    let media = content_type.media_type().to_ascii_lowercase();
    if media.starts_with("image/")
        || media.starts_with("audio/")
        || media.starts_with("video/")
        || media.starts_with("font/")
        || media.contains("font")
        || media.contains("vbaproject")
        || media.contains("printersettings")
        || media.contains("oleobject")
    {
        return true;
    }

    let looks_like_xml = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("xml") || ext.eq_ignore_ascii_case("vml"))
        || media.ends_with("+xml")
        || media == "application/xml"
        || media == "text/xml";

    if !looks_like_xml {
        return true;
    }

    std::str::from_utf8(bytes).is_err()
}

#[cfg(test)]
mod test;
