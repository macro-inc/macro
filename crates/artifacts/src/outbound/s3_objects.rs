//! Artifact file bytes in S3, at `artifacts/<document_id>/<sha256>` in the
//! document bucket. Content addressing stores a file unchanged across
//! versions once; the delete worker removes the whole prefix with the
//! document.

use aws_sdk_s3::primitives::ByteStream;
use base64::Engine;

use crate::domain::error::ArtifactError;
use crate::domain::ports::ArtifactObjects;

/// The prefix every object of `document_id` lives under.
pub fn document_prefix(document_id: &str) -> String {
    format!("artifacts/{document_id}/")
}

fn object_key(document_id: &str, sha256: &str) -> String {
    format!("{}{sha256}", document_prefix(document_id))
}

/// Artifact files in one S3 bucket.
#[derive(Clone)]
pub struct S3ArtifactObjects {
    client: aws_sdk_s3::Client,
    bucket: String,
}

impl S3ArtifactObjects {
    /// Files in `bucket` through `client`.
    pub fn new(client: aws_sdk_s3::Client, bucket: String) -> Self {
        Self { client, bucket }
    }
}

impl ArtifactObjects for S3ArtifactObjects {
    #[tracing::instrument(skip(self, bytes), fields(bytes = bytes.len()), err)]
    async fn put(
        &self,
        document_id: &str,
        sha256: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<(), ArtifactError> {
        let digest = hex::decode(sha256).map_err(|error| ArtifactError::Internal(error.into()))?;
        // S3 refuses bytes whose checksum differs from the key's hash.
        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(object_key(document_id, sha256))
            .content_type(content_type)
            .checksum_sha256(base64::engine::general_purpose::STANDARD.encode(digest))
            .body(ByteStream::from(bytes))
            .send()
            .await
            .map_err(|error| {
                ArtifactError::Internal(anyhow::anyhow!("put artifact file: {error:?}"))
            })?;
        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn get(&self, document_id: &str, sha256: &str) -> Result<bytes::Bytes, ArtifactError> {
        let response = match self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(object_key(document_id, sha256))
            .send()
            .await
        {
            Ok(response) => response,
            Err(error)
                if error
                    .as_service_error()
                    .is_some_and(|service_error| service_error.is_no_such_key()) =>
            {
                return Err(ArtifactError::NotFound);
            }
            Err(error) => {
                return Err(ArtifactError::Internal(anyhow::anyhow!(
                    "get artifact file: {error:?}"
                )));
            }
        };
        let bytes = response
            .body
            .collect()
            .await
            .map_err(|error| {
                ArtifactError::Internal(anyhow::anyhow!("read artifact file: {error:?}"))
            })?
            .into_bytes();
        Ok(bytes)
    }

    #[tracing::instrument(skip(self), err)]
    async fn copy(
        &self,
        from_document_id: &str,
        to_document_id: &str,
        sha256: &str,
    ) -> Result<(), ArtifactError> {
        // A server-side copy: the bytes, their type and their checksum come
        // over without leaving S3.
        self.client
            .copy_object()
            .bucket(&self.bucket)
            .copy_source(format!(
                "{}/{}",
                self.bucket,
                object_key(from_document_id, sha256)
            ))
            .key(object_key(to_document_id, sha256))
            .send()
            .await
            .map_err(|error| {
                ArtifactError::Internal(anyhow::anyhow!("copy artifact file: {error:?}"))
            })?;
        Ok(())
    }
}
