//! S3 adapter for generating presigned upload URLs and direct S3 storage operations.

use std::time::Duration;

use anyhow::Context;
use aws_sdk_s3::{
    presigning::PresigningConfig,
    primitives::ByteStream,
    types::{Delete, MetadataDirective, ObjectIdentifier},
};
use base64::Engine;
use s3_key::{
    SYNC_SERVICE_SNAPSHOT_PREFIX, build_office_asset_key, build_office_asset_prefix,
    document_key_url_path,
};
use shared_types::document::ContentType;

use documents_core::ports::PresignedUploadUrlPort;

fn snapshot_key(document_id: &str) -> String {
    format!("{SYNC_SERVICE_SNAPSHOT_PREFIX}/{document_id}")
}

/// Adapter implementing [`PresignedUploadUrlPort`] backed by an `aws_sdk_s3::Client`.
pub struct S3UploadUrlAdapter {
    client: aws_sdk_s3::Client,
    document_storage_bucket: String,
    docx_upload_bucket: String,
}

impl S3UploadUrlAdapter {
    /// Create a new adapter with the given S3 client and bucket names.
    pub fn new(
        client: aws_sdk_s3::Client,
        document_storage_bucket: impl Into<String>,
        docx_upload_bucket: impl Into<String>,
    ) -> Self {
        Self {
            client,
            document_storage_bucket: document_storage_bucket.into(),
            docx_upload_bucket: docx_upload_bucket.into(),
        }
    }
}

impl PresignedUploadUrlPort for S3UploadUrlAdapter {
    #[tracing::instrument(skip(self), err)]
    async fn delete_object(&self, key: &str) -> anyhow::Result<()> {
        if macro_aws_config::is_local_aws() {
            return Ok(());
        }
        self.client
            .delete_object()
            .bucket(&self.document_storage_bucket)
            .key(key)
            .send()
            .await?;
        Ok(())
    }

    // The key starts with the owner's principal, an email address.
    #[tracing::instrument(skip_all, err)]
    async fn document_object_exists(&self, key: &str) -> anyhow::Result<bool> {
        match self
            .client
            .head_object()
            .bucket(&self.document_storage_bucket)
            .key(key)
            .send()
            .await
        {
            Ok(_) => Ok(true),
            Err(error)
                if error
                    .as_service_error()
                    .is_some_and(|error| error.is_not_found()) =>
            {
                Ok(false)
            }
            Err(error) => Err(error).context("could not look up a document object"),
        }
    }

    // The key starts with the owner's id, an email: never recorded.
    #[tracing::instrument(skip(self, key), err)]
    async fn put_document_storage_presigned_url(
        &self,
        key: &str,
        sha: &str,
        content_type: ContentType,
    ) -> anyhow::Result<String> {
        put_presigned_url(
            &self.client,
            &self.document_storage_bucket,
            key,
            sha,
            content_type,
        )
        .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn put_docx_upload_presigned_url(
        &self,
        key: &str,
        sha: &str,
        content_type: ContentType,
    ) -> anyhow::Result<String> {
        put_presigned_url(
            &self.client,
            &self.docx_upload_bucket,
            key,
            sha,
            content_type,
        )
        .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn copy_object(&self, source_key: &str, destination_key: &str) -> anyhow::Result<()> {
        if macro_aws_config::is_local_aws() {
            return Ok(());
        }

        self.client
            .copy_object()
            .bucket(&self.document_storage_bucket)
            // S3 requires the copy source to be URL-encoded.
            .copy_source(format!(
                "{}/{}",
                self.document_storage_bucket,
                document_key_url_path(source_key)
            ))
            .key(destination_key)
            .send()
            .await?;

        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_snapshot(&self, document_id: &str) -> anyhow::Result<Option<Vec<u8>>> {
        let key = snapshot_key(document_id);

        let resp = self
            .client
            .get_object()
            .bucket(&self.document_storage_bucket)
            .key(&key)
            .send()
            .await;

        match resp {
            Err(e) if e.as_service_error().map(|e| e.is_no_such_key()) == Some(true) => Ok(None),
            Err(e) => Err(e).context("failed get_object for snapshot"),
            Ok(output) => {
                let bytes = output
                    .body
                    .collect()
                    .await
                    .context("failed to read snapshot body")?
                    .into_bytes()
                    .to_vec();
                Ok(Some(bytes))
            }
        }
    }

    #[tracing::instrument(skip(self, bytes), err)]
    async fn upload_snapshot(&self, document_id: &str, bytes: Vec<u8>) -> anyhow::Result<()> {
        if macro_aws_config::is_local_aws() {
            return Ok(());
        }

        let key = snapshot_key(document_id);
        self.client
            .put_object()
            .bucket(&self.document_storage_bucket)
            .key(&key)
            .body(ByteStream::from(bytes))
            .send()
            .await
            .context("failed to upload snapshot")?;

        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn copy_office_assets(
        &self,
        source_document_id: &str,
        destination_document_id: &str,
    ) -> anyhow::Result<()> {
        if source_document_id == destination_document_id {
            return Ok(());
        }

        let source_prefix = build_office_asset_prefix(source_document_id);
        let mut continuation: Option<String> = None;

        loop {
            let page = self
                .client
                .list_objects_v2()
                .bucket(&self.document_storage_bucket)
                .prefix(&source_prefix)
                .set_continuation_token(continuation.take())
                .send()
                .await
                .context("failed to list office assets for document copy")?;

            for object in page.contents() {
                let Some(source_key) = object.key() else {
                    continue;
                };
                let Some(asset_id) = source_key.strip_prefix(&source_prefix) else {
                    continue;
                };
                if asset_id.is_empty() {
                    continue;
                }
                let destination_key = build_office_asset_key(destination_document_id, asset_id);
                self.client
                    .copy_object()
                    .bucket(&self.document_storage_bucket)
                    .copy_source(format!(
                        "{}/{}",
                        self.document_storage_bucket,
                        document_key_url_path(source_key)
                    ))
                    .key(destination_key)
                    .metadata_directive(MetadataDirective::Copy)
                    .send()
                    .await
                    .context("failed to copy office asset object")?;
            }

            match page.next_continuation_token() {
                Some(token) if page.is_truncated() == Some(true) => {
                    continuation = Some(token.to_owned());
                }
                _ => return Ok(()),
            }
        }
    }

    #[tracing::instrument(skip(self), err)]
    async fn delete_office_assets(&self, document_id: &str) -> anyhow::Result<()> {
        let prefix = build_office_asset_prefix(document_id);
        let mut continuation: Option<String> = None;

        loop {
            let page = self
                .client
                .list_objects_v2()
                .bucket(&self.document_storage_bucket)
                .prefix(&prefix)
                .set_continuation_token(continuation.take())
                .send()
                .await
                .context("failed to list office assets for rollback deletion")?;

            let identifiers: Vec<ObjectIdentifier> = page
                .contents()
                .iter()
                .filter_map(|object| {
                    object.key().and_then(|key| {
                        ObjectIdentifier::builder().key(key.to_owned()).build().ok()
                    })
                })
                .collect();

            if !identifiers.is_empty() {
                let delete = Delete::builder()
                    .set_objects(Some(identifiers))
                    .build()
                    .context("failed to build office asset delete request")?;
                let output = self
                    .client
                    .delete_objects()
                    .bucket(&self.document_storage_bucket)
                    .delete(delete)
                    .send()
                    .await
                    .context("failed to delete copied office assets")?;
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
                    anyhow::bail!(
                        "s3 delete_objects reported {} partial failure(s) while deleting office assets: {}",
                        details.len(),
                        details.join(", ")
                    );
                }
            }

            match page.next_continuation_token() {
                Some(token) if page.is_truncated() == Some(true) => {
                    continuation = Some(token.to_owned());
                }
                _ => return Ok(()),
            }
        }
    }
}

async fn put_presigned_url(
    client: &aws_sdk_s3::Client,
    bucket: &str,
    key: &str,
    sha: &str,
    content_type: ContentType,
) -> anyhow::Result<String> {
    let expiry_duration = Duration::from_secs(2 * 60);

    let payload_sha256_bytes = hex::decode(sha).context("able to decode hex sha")?;
    let base64_encoded_sha = base64::engine::general_purpose::STANDARD.encode(payload_sha256_bytes);

    tracing::trace!("sha info {sha} {base64_encoded_sha}");

    let presigned_url = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .content_type(content_type.mime_type())
        .checksum_sha256(base64_encoded_sha)
        .presigned(PresigningConfig::expires_in(expiry_duration)?)
        .await?;

    Ok(macro_aws_config::transform_aws_url(presigned_url.uri()))
}
