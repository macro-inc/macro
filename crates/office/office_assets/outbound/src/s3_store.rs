//! Private document-scoped [`AsyncAssetBlobStore`] adapter backed by `aws_sdk_s3::Client`.
//!
//! Every Office binary asset is stored under `office-assets/{document_id}/{sha256}` in the
//! private document storage bucket:
//! - Safe across User <-> Team ownership transfers (key does not embed owner).
//! - Prevents cross-document IDOR (Document B can never read Document A's prefix).
//! - Idempotent under concurrent first-open upgrades (content-addressed by SHA-256).
//! - Never creates hidden `Document` rows and never leaks via a public CDN.

use aws_sdk_s3::primitives::ByteStream;
use aws_sdk_s3::types::{Delete, MetadataDirective, ObjectIdentifier};
use base64::Engine;
use office_assets_core::{
    AssetDocumentScope, AsyncAssetBlobStore, OfficeAssetError, StoredAssetBlob,
};
use opc_core::{BlobRef, ContentType, Sha256Hex, ValidationError};
use s3_key::{build_office_asset_key, build_office_asset_prefix, document_key_url_path};

/// Conservative upper bound on initial `Vec::with_capacity` so an untrusted or inflated
/// `Content-Length` header cannot trigger an oversized allocation before streaming.
const MAX_PREALLOC_BYTES: usize = 1024 * 1024;

/// Returns the private S3 key prefix for all Office binary assets belonging to `document_id`:
/// `office-assets/{document_id}/`.
pub fn office_asset_prefix(document_id: &str) -> String {
    build_office_asset_prefix(document_id)
}

/// Returns the private S3 object key for a content-addressed Office binary asset:
/// `office-assets/{document_id}/{sha256}`.
pub fn office_asset_key(document_id: &str, sha256: &str) -> String {
    build_office_asset_key(document_id, sha256)
}

/// Outbound [`AsyncAssetBlobStore`] backed by the private document storage S3 bucket.
#[derive(Clone, Debug)]
pub struct DocumentS3AssetBlobStore {
    client: aws_sdk_s3::Client,
    bucket: String,
}

impl DocumentS3AssetBlobStore {
    /// Creates a new document-scoped S3 asset store targeting `bucket`.
    pub fn new(client: aws_sdk_s3::Client, bucket: impl Into<String>) -> Self {
        Self {
            client,
            bucket: bucket.into(),
        }
    }

    /// Returns a reference to the underlying `aws_sdk_s3::Client`.
    pub fn client(&self) -> &aws_sdk_s3::Client {
        &self.client
    }

    /// Returns the configured private S3 bucket name.
    pub fn bucket(&self) -> &str {
        &self.bucket
    }

    /// Copies every private Office asset from `src_document_id` into `dst_document_id`,
    /// preserving stored `Content-Type` metadata and returning the number of copied blobs.
    pub async fn copy_document_assets(
        &self,
        src_document_id: &str,
        dst_document_id: &str,
    ) -> Result<usize, OfficeAssetError> {
        copy_document_assets(&self.client, &self.bucket, src_document_id, dst_document_id).await
    }

    /// Deletes every private Office asset under `office-assets/{document_id}/`, returning
    /// the number of deleted objects.
    pub async fn delete_document_assets(
        &self,
        document_id: &str,
    ) -> Result<usize, OfficeAssetError> {
        delete_document_assets(&self.client, &self.bucket, document_id).await
    }
}

impl AsyncAssetBlobStore for DocumentS3AssetBlobStore {
    #[tracing::instrument(
        name = "office_assets.s3.put_blob",
        skip_all,
        fields(
            document_id = %scope.as_str(),
            sha256 = %sha256.as_str(),
            size = bytes.len(),
            content_type = %content_type,
        )
    )]
    async fn put_blob(
        &self,
        scope: &AssetDocumentScope,
        sha256: &Sha256Hex,
        content_type: &ContentType,
        bytes: Vec<u8>,
    ) -> Result<BlobRef, OfficeAssetError> {
        let blob_ref = BlobRef::from_document_sha256(sha256);
        let actual_sha = Sha256Hex::digest(&bytes);
        if actual_sha != *sha256 {
            return Err(OfficeAssetError::HashMismatch {
                blob_ref,
                expected: sha256.clone(),
                actual: actual_sha,
            });
        }

        let digest_bytes = hex::decode(sha256.as_str()).map_err(|err| {
            OfficeAssetError::Backend(format!("failed to decode validated sha256 hex: {err}"))
        })?;
        let checksum = base64::engine::general_purpose::STANDARD.encode(digest_bytes);
        let key = office_asset_key(scope.as_str(), sha256.as_str());

        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(&key)
            .content_type(content_type.as_str())
            .checksum_sha256(checksum)
            .body(ByteStream::from(bytes))
            .send()
            .await
            .map_err(|err| {
                OfficeAssetError::Backend(format!("s3 put_object failed for office asset: {err:?}"))
            })
            .inspect_err(|err| {
                tracing::error!(
                    error_kind = err.kind_str(),
                    "failed to upload document-scoped office asset to private S3"
                );
            })?;

        Ok(blob_ref)
    }

    #[tracing::instrument(
        name = "office_assets.s3.get_blob",
        skip_all,
        fields(
            document_id = %scope.as_str(),
            blob_ref = %blob_ref,
            max_bytes,
            size = tracing::field::Empty,
        )
    )]
    async fn get_blob(
        &self,
        scope: &AssetDocumentScope,
        blob_ref: &BlobRef,
        max_bytes: usize,
    ) -> Result<StoredAssetBlob, OfficeAssetError> {
        if blob_ref.scheme() != "doc" {
            return Err(OfficeAssetError::InvalidBlobRef(
                ValidationError::InvalidFormat {
                    kind: "BlobRef",
                    reason: "document-scoped S3 asset store requires 'doc:<sha256>' references",
                },
            ));
        }

        let expected_sha =
            Sha256Hex::parse(blob_ref.id()).map_err(OfficeAssetError::InvalidBlobRef)?;
        let key = office_asset_key(scope.as_str(), expected_sha.as_str());

        let mut output = match self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(&key)
            .send()
            .await
        {
            Ok(output) => output,
            Err(err) if is_s3_not_found(&err) => {
                return Err(OfficeAssetError::NotFound(blob_ref.clone()));
            }
            Err(err) => {
                let mapped = OfficeAssetError::Backend(format!(
                    "s3 get_object failed for office asset: {err:?}"
                ));
                tracing::error!(
                    error_kind = mapped.kind_str(),
                    "failed to fetch document-scoped office asset from private S3"
                );
                return Err(mapped);
            }
        };

        // Fast-reject declared oversized payloads, then still enforce `max_bytes` while
        // streaming so a missing or lying `Content-Length` cannot exhaust memory.
        if let Some(declared_len) = output.content_length()
            && declared_len > 0
            && (declared_len as u64) > (max_bytes as u64)
        {
            return Err(OfficeAssetError::TooLarge {
                byte_len: declared_len as u64,
                limit: max_bytes as u64,
            });
        }

        let content_type = output
            .content_type()
            .and_then(|raw| ContentType::parse(raw.trim()).ok())
            .unwrap_or_else(default_octet_stream);

        let initial_capacity = output
            .content_length()
            .and_then(|len| usize::try_from(len).ok())
            .map_or(0, |len| len.min(max_bytes).min(MAX_PREALLOC_BYTES));
        let mut bytes = Vec::with_capacity(initial_capacity);

        while let Some(chunk) = output.body.try_next().await.map_err(|err| {
            OfficeAssetError::Backend(format!("s3 body stream failed for office asset: {err}"))
        })? {
            let projected = bytes.len().saturating_add(chunk.len());
            if projected > max_bytes {
                return Err(OfficeAssetError::TooLarge {
                    byte_len: projected as u64,
                    limit: max_bytes as u64,
                });
            }
            bytes.extend_from_slice(&chunk);
        }

        let actual_sha = Sha256Hex::digest(&bytes);
        if actual_sha != expected_sha {
            return Err(OfficeAssetError::HashMismatch {
                blob_ref: blob_ref.clone(),
                expected: expected_sha,
                actual: actual_sha,
            });
        }

        tracing::Span::current().record("size", bytes.len());
        Ok(StoredAssetBlob {
            bytes,
            content_type,
        })
    }
}

/// Paginated S3 copy of all private Office assets under `office-assets/{src_document_id}/`
/// into `office-assets/{dst_document_id}/`, preserving `Content-Type` metadata.
#[tracing::instrument(
    name = "office_assets.s3.copy_document_assets",
    skip(client),
    fields(bucket, src_document_id, dst_document_id)
)]
pub async fn copy_document_assets(
    client: &aws_sdk_s3::Client,
    bucket: &str,
    src_document_id: &str,
    dst_document_id: &str,
) -> Result<usize, OfficeAssetError> {
    let src_scope = AssetDocumentScope::parse(src_document_id)
        .map_err(OfficeAssetError::InvalidDocumentScope)?;
    let dst_scope = AssetDocumentScope::parse(dst_document_id)
        .map_err(OfficeAssetError::InvalidDocumentScope)?;

    if src_scope == dst_scope {
        return Ok(0);
    }

    let src_prefix = office_asset_prefix(src_scope.as_str());
    let mut continuation: Option<String> = None;
    let mut copied = 0_usize;

    loop {
        let page = client
            .list_objects_v2()
            .bucket(bucket)
            .prefix(&src_prefix)
            .set_continuation_token(continuation.take())
            .send()
            .await
            .map_err(|err| {
                OfficeAssetError::Backend(format!(
                    "s3 list_objects_v2 failed while copying office assets: {err:?}"
                ))
            })?;

        for object in page.contents() {
            let Some(src_key) = object.key() else {
                continue;
            };
            let Some(sha_segment) = src_key.strip_prefix(&src_prefix) else {
                continue;
            };
            if sha_segment.is_empty() {
                continue;
            }
            let sha = Sha256Hex::parse(sha_segment).map_err(OfficeAssetError::InvalidBlobRef)?;
            let dst_key = office_asset_key(dst_scope.as_str(), sha.as_str());
            let copy_source = format!("{bucket}/{}", document_key_url_path(src_key));

            client
                .copy_object()
                .bucket(bucket)
                .copy_source(copy_source)
                .key(dst_key)
                .metadata_directive(MetadataDirective::Copy)
                .send()
                .await
                .map_err(|err| {
                    OfficeAssetError::Backend(format!(
                        "s3 copy_object failed while copying office assets: {err:?}"
                    ))
                })?;
            copied += 1;
        }

        match page.next_continuation_token() {
            Some(token) if page.is_truncated() == Some(true) => {
                continuation = Some(token.to_owned());
            }
            _ => return Ok(copied),
        }
    }
}

/// Paginated S3 deletion of all private Office assets under `office-assets/{document_id}/`.
#[tracing::instrument(
    name = "office_assets.s3.delete_document_assets",
    skip(client),
    fields(bucket, document_id)
)]
pub async fn delete_document_assets(
    client: &aws_sdk_s3::Client,
    bucket: &str,
    document_id: &str,
) -> Result<usize, OfficeAssetError> {
    let scope =
        AssetDocumentScope::parse(document_id).map_err(OfficeAssetError::InvalidDocumentScope)?;
    let prefix = office_asset_prefix(scope.as_str());
    let mut continuation: Option<String> = None;
    let mut deleted = 0_usize;

    loop {
        let page = client
            .list_objects_v2()
            .bucket(bucket)
            .prefix(&prefix)
            .set_continuation_token(continuation.take())
            .send()
            .await
            .map_err(|err| {
                OfficeAssetError::Backend(format!(
                    "s3 list_objects_v2 failed while deleting office assets: {err:?}"
                ))
            })?;

        let identifiers: Vec<ObjectIdentifier> = page
            .contents()
            .iter()
            .filter_map(|object| {
                object
                    .key()
                    .and_then(|key| ObjectIdentifier::builder().key(key.to_owned()).build().ok())
            })
            .collect();

        if !identifiers.is_empty() {
            let batch_len = identifiers.len();
            let delete = Delete::builder()
                .set_objects(Some(identifiers))
                .build()
                .map_err(|err| {
                    OfficeAssetError::Backend(format!("failed to build s3 delete request: {err}"))
                })?;

            let output = client
                .delete_objects()
                .bucket(bucket)
                .delete(delete)
                .send()
                .await
                .map_err(|err| {
                    OfficeAssetError::Backend(format!(
                        "s3 delete_objects failed while deleting office assets: {err:?}"
                    ))
                })?;
            if !output.errors().is_empty() {
                let details: Vec<String> = output
                    .errors()
                    .iter()
                    .map(|e| {
                        format!(
                            "{}: {} ({})",
                            e.key().unwrap_or("<unknown>"),
                            e.code().unwrap_or("<unknown>"),
                            e.message().unwrap_or("")
                        )
                    })
                    .collect();
                return Err(OfficeAssetError::Backend(format!(
                    "s3 delete_objects reported {} partial failure(s): {}",
                    details.len(),
                    details.join(", ")
                )));
            }
            deleted += batch_len;
        }

        match page.next_continuation_token() {
            Some(token) if page.is_truncated() == Some(true) => {
                continuation = Some(token.to_owned());
            }
            _ => return Ok(deleted),
        }
    }
}

fn default_octet_stream() -> ContentType {
    ContentType::parse("application/octet-stream")
        .expect("application/octet-stream is a valid MIME content type")
}

fn is_s3_not_found(
    err: &aws_sdk_s3::error::SdkError<aws_sdk_s3::operation::get_object::GetObjectError>,
) -> bool {
    if let Some(service_err) = err.as_service_error() {
        if service_err.is_no_such_key() {
            return true;
        }
        if matches!(
            aws_sdk_s3::error::ProvideErrorMetadata::code(service_err),
            Some("NoSuchKey" | "NotFound" | "404")
        ) {
            return true;
        }
    }
    err.raw_response()
        .is_some_and(|raw| raw.status().as_u16() == 404)
}

#[cfg(test)]
mod test;
