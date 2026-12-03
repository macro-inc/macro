//! S3 upload adapter for the email domain's attachment service.
use model_file_type::{ContentType, FileType};
use shared_types::document::FileTypeExt;
use std::str::FromStr;
use {
    email_core::draft_attachments::AttachmentError,
    email_core::draft_attachments::DraftAttachmentStorage, email_core::models::AttachmentDraft,
};

pub struct DraftAttachmentS3 {
    pub s3: s3_client::S3,
    pub bucket: String,
}
impl DraftAttachmentStorage for DraftAttachmentS3 {
    async fn verify_upload(&self, attachment: &AttachmentDraft) -> Result<(), AttachmentError> {
        let (size, sha) = self
            .s3
            .verified_metadata(&self.bucket, &attachment.s3_key)
            .await
            .map_err(|_| AttachmentError::Infrastructure)?;
        if size != i64::from(attachment.size) || sha.as_deref() != Some(attachment.sha.as_str()) {
            return Err(AttachmentError::Invalid(
                "Uploaded bytes do not match the reserved file",
            ));
        }
        Ok(())
    }
    fn content_type(&self, filename: &str) -> String {
        let file_type = FileType::split_suffix_match(filename)
            .and_then(|(_, extension)| FileType::from_str(extension).ok());
        let content_type: ContentType = file_type.into();
        content_type.mime_type().to_owned()
    }
    async fn upload_url(&self, attachment: &AttachmentDraft) -> Result<String, AttachmentError> {
        self.s3
            .put_presigned_url(
                &self.bucket,
                &attachment.s3_key,
                &attachment.sha,
                &attachment.content_type,
            )
            .await
            // A local stack signs for its storage's in-network name; the
            // browser uploads through the stack's public endpoint.
            .map(|url| macro_aws_config::transform_aws_url(&url))
            .map_err(|_| AttachmentError::Infrastructure)
    }
}

impl email_core::attachment_cleanup::DraftObjectDeletion for DraftAttachmentS3 {
    async fn delete_object(&self, key: &str) -> Result<(), AttachmentError> {
        self.s3
            .delete(&self.bucket, key)
            .await
            .map_err(|_| AttachmentError::Infrastructure)
    }
}

impl email_core::draft_transfer::DraftTransferFiles for DraftAttachmentS3 {
    async fn store(&self, key: &str, bytes: &[u8]) -> Result<(), email_core::models::EmailErr> {
        self.s3
            .put(&self.bucket, key, bytes)
            .await
            .map_err(email_core::models::EmailErr::RepoErr)
    }
}

/// Stores a file the email domain produced itself, such as a forwarded
/// event's iCalendar file, as draft transfers store copied attachments: the
/// draft attachment row carries its type.
impl email_core::ports::DraftAttachmentStorage for DraftAttachmentS3 {
    async fn put_attachment(
        &self,
        key: &str,
        _content_type: &str,
        bytes: &[u8],
    ) -> anyhow::Result<()> {
        self.s3.put(&self.bucket, key, bytes).await
    }
}
