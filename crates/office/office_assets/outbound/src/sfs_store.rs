//! [`AsyncAssetBlobStore`] adapter backed by `static_file_service`.

use macro_user_id::user_id::MacroUserIdStr;
use office_assets_core::{AsyncAssetBlobStore, OfficeAssetError};
use opc_core::{BlobRef, ContentType};
use static_file_service_client::StaticFileServiceClient;

/// Error prefix emitted by [`StaticFileServiceClient::read_file_bounded`] on HTTP 404.
const SFS_NOT_FOUND_PREFIX: &str = "File not found:";

/// Error substring emitted by [`StaticFileServiceClient::read_file_bounded`] when a blob
/// exceeds the requested byte bound.
const SFS_TOO_LARGE_SUBSTRING: &str = "file is larger than ";

/// Outbound [`AsyncAssetBlobStore`] backed by [`StaticFileServiceClient`].
///
/// Embedded Office media, fonts, and binary parts are stored directly in
/// `static_file_service` and NEVER create hidden `Document` rows.
#[derive(Clone)]
pub struct StaticFileAssetBlobStore {
    client: StaticFileServiceClient,
}

impl StaticFileAssetBlobStore {
    /// Wraps `client` as an Office binary asset blob store.
    pub fn new(client: StaticFileServiceClient) -> Self {
        Self { client }
    }

    /// Returns a reference to the underlying [`StaticFileServiceClient`].
    pub fn client(&self) -> &StaticFileServiceClient {
        &self.client
    }
}

impl AsyncAssetBlobStore for StaticFileAssetBlobStore {
    #[tracing::instrument(
        name = "office_assets.put_blob",
        skip_all,
        fields(
            size = bytes.len(),
            content_type = %content_type,
            file_id = tracing::field::Empty,
        )
    )]
    async fn put_blob(
        &self,
        owner: &MacroUserIdStr<'_>,
        filename: &str,
        content_type: &ContentType,
        bytes: Vec<u8>,
    ) -> Result<BlobRef, OfficeAssetError> {
        let stored = self
            .client
            .put_named_bytes_for_user(
                owner.as_ref(),
                filename,
                bytes.into(),
                content_type.as_str(),
            )
            .await
            .map_err(|err| {
                OfficeAssetError::Backend(format!("static file service upload failed: {err}"))
            })
            .inspect_err(|err| {
                tracing::error!(
                    error_kind = err.kind_str(),
                    "failed to upload office asset blob to static file service"
                );
            })?;

        let blob_ref = BlobRef::from_id(&stored.id)
            .map_err(OfficeAssetError::InvalidBlobRef)
            .inspect_err(|err| {
                tracing::error!(
                    error_kind = err.kind_str(),
                    "static file service returned an invalid blob identifier"
                );
            })?;

        tracing::Span::current().record("file_id", blob_ref.id());
        Ok(blob_ref)
    }

    #[tracing::instrument(
        name = "office_assets.get_blob",
        skip_all,
        fields(
            file_id = %blob_ref.id(),
            max_bytes,
            size = tracing::field::Empty,
        )
    )]
    async fn get_blob(
        &self,
        blob_ref: &BlobRef,
        max_bytes: usize,
    ) -> Result<Vec<u8>, OfficeAssetError> {
        let bytes = self
            .client
            .read_file_bounded(blob_ref.id(), max_bytes)
            .await
            .map_err(|err| classify_read_error(blob_ref, max_bytes, &err))
            .inspect_err(|err| {
                tracing::error!(
                    error_kind = err.kind_str(),
                    "failed to fetch office asset blob from static file service"
                );
            })?;

        tracing::Span::current().record("size", bytes.len());
        Ok(bytes.to_vec())
    }
}

fn classify_read_error(
    blob_ref: &BlobRef,
    max_bytes: usize,
    err: &impl std::fmt::Display,
) -> OfficeAssetError {
    let message = err.to_string();
    if message.starts_with(SFS_NOT_FOUND_PREFIX) {
        return OfficeAssetError::NotFound(blob_ref.clone());
    }
    if message.contains(SFS_TOO_LARGE_SUBSTRING) {
        return OfficeAssetError::TooLarge {
            byte_len: (max_bytes as u64).saturating_add(1),
            limit: max_bytes as u64,
        };
    }
    OfficeAssetError::Backend(format!("static file service read failed: {message}"))
}

#[cfg(test)]
mod test;
