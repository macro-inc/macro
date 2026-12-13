//! Files of single-file documents kept as document versions: the newest
//! version's bytes in the document storage bucket, read-only. Presentations
//! without a live room, designs, Photoshop documents, and Illustrator
//! documents are read here; edited presentations live in their room.

use anyhow::Context;
use documents_core::design::DesignFiles;
use documents_core::illustrator::IllustratorFiles;
use documents_core::photoshop::PhotoshopFiles;
use documents_core::presentation::{PresentationFiles, StoredPresentation};
use s3_key::build_cloud_storage_bucket_document_key;
use shared_types::document::FileType;
use sqlx::PgPool;

/// Reads document versions through Postgres and S3.
#[derive(Clone)]
pub struct S3DocumentFiles {
    db: PgPool,
    s3: aws_sdk_s3::Client,
    bucket: String,
}

impl S3DocumentFiles {
    /// Construct the adapter over the document storage bucket.
    pub fn new(db: PgPool, s3: aws_sdk_s3::Client, bucket: impl Into<String>) -> Self {
        Self {
            db,
            s3,
            bucket: bucket.into(),
        }
    }

    /// The bytes of one stored object.
    async fn object(&self, key: &str) -> anyhow::Result<Vec<u8>> {
        let object = self
            .s3
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await?;
        Ok(object.body.collect().await?.into_bytes().to_vec())
    }

    /// The latest version's bytes of a document of one of the `expected`
    /// types.
    async fn read_latest(
        &self,
        document_id: &str,
        expected: &[FileType],
        kind: &str,
    ) -> anyhow::Result<Vec<u8>> {
        Ok(self
            .read_latest_version(document_id, expected, kind)
            .await?
            .0)
    }

    /// [`Self::read_latest`] with the version id it read.
    async fn read_latest_version(
        &self,
        document_id: &str,
        expected: &[FileType],
        kind: &str,
    ) -> anyhow::Result<(Vec<u8>, i64)> {
        let document = macro_db_client::document::get_basic_document(&self.db, document_id)
            .await
            .context("loading the document")?;
        anyhow::ensure!(
            expected
                .iter()
                .any(|file_type| document.file_type.as_deref() == Some(file_type.as_str())),
            "the document is not a {kind}"
        );
        let (version, _) =
            macro_db_client::document::get_latest_document_version_id(&self.db, document_id)
                .await
                .context("finding the latest version")?;
        let key = build_cloud_storage_bucket_document_key(&document.owner, document_id, version);
        let bytes = self
            .object(&key)
            .await
            .with_context(|| format!("reading the {kind} file"))?;
        Ok((bytes, version))
    }
}

#[async_trait::async_trait]
impl PresentationFiles for S3DocumentFiles {
    #[tracing::instrument(err, skip(self), fields(version = tracing::field::Empty))]
    async fn read(&self, document_id: &str) -> anyhow::Result<StoredPresentation> {
        let (bytes, version) = self
            .read_latest_version(
                document_id,
                &[FileType::Pptx],
                "PowerPoint (.pptx) presentation",
            )
            .await?;
        tracing::Span::current().record("version", version);
        Ok(StoredPresentation { bytes, version })
    }
}

#[async_trait::async_trait]
impl DesignFiles for S3DocumentFiles {
    #[tracing::instrument(err, skip(self))]
    async fn read(&self, document_id: &str) -> anyhow::Result<Vec<u8>> {
        self.read_latest(document_id, &[FileType::Fig], "Figma (.fig) design")
            .await
    }
}

#[async_trait::async_trait]
impl PhotoshopFiles for S3DocumentFiles {
    #[tracing::instrument(err, skip(self))]
    async fn read(&self, document_id: &str) -> anyhow::Result<Vec<u8>> {
        self.read_latest(
            document_id,
            &[FileType::Psd, FileType::Psb],
            "Photoshop (.psd or .psb) document",
        )
        .await
    }
}

#[async_trait::async_trait]
impl IllustratorFiles for S3DocumentFiles {
    #[tracing::instrument(err, skip(self))]
    async fn read(&self, document_id: &str) -> anyhow::Result<Vec<u8>> {
        self.read_latest(document_id, &[FileType::Ai], "Illustrator (.ai) document")
            .await
    }
}
