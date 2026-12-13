//! Provider download and file-storage adapters for authorized attachment reads.
use super::email_api::GmailAttachmentGateway;
use email_api_client_core::models::EmailApiError;
use email_core::{
    attachment_access::*,
    draft_attachments::AttachmentError,
    mailbox::{MailboxError, projection::MailboxAttachmentAccess},
};
use email_types::{
    db::address::EmailRecipientType,
    service::{
        attachment::{AttachmentUploadArgs, AttachmentUploadDestination},
        link::UserProvider,
    },
};
use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use {
    system_properties_core::service::SystemPropertiesServiceImpl,
    system_properties_outbound::pgpool::PgSystemPropertiesRepository,
};

pub struct ProviderAttachmentBytes<
    A,
    G = GmailAttachmentGateway,
    I = super::email_api::imap::ImapMailboxGateway,
> {
    pub s3: s3_client::S3,
    pub bucket: String,
    pub gmail: G,
    pub imap: I,
    pub outlook: A,
}
impl<A, G, I> AttachmentBytes for ProviderAttachmentBytes<A, G, I>
where
    A: MailboxAttachmentAccess,
    G: MailboxAttachmentAccess,
    I: MailboxAttachmentAccess,
{
    async fn bytes(&self, record: &AttachmentReadRecord) -> Result<Vec<u8>, AttachmentError> {
        if record.attachment.reference_url.is_some() {
            return Err(AttachmentError::Invalid(
                "Open this linked attachment in Outlook",
            ));
        }
        if let Some(blob) = &record.blob {
            use sha2::{Digest, Sha256};
            let data = self
                .s3
                .get(&self.bucket, &blob.key)
                .await
                .map_err(|_| AttachmentError::Infrastructure)?;
            if data.len() as i64 != blob.size
                || format!("{:x}", Sha256::digest(&data)) != blob.sha256
            {
                return Err(AttachmentError::Infrastructure);
            }
            return Ok(data);
        }
        let id = record
            .attachment
            .provider_id
            .as_deref()
            .ok_or(AttachmentError::NotFound)?;
        self.download(
            record.link.provider,
            record.mailbox,
            &record.message_provider_id,
            id,
        )
        .await
        .map_err(|error| match error {
            MailboxError::Provider(error) => provider_error(error),
            _ => AttachmentError::Infrastructure,
        })
    }
}
// Both authorized reads and durable projections share this provider routing.
impl<A, G, I> MailboxAttachmentAccess for ProviderAttachmentBytes<A, G, I>
where
    A: MailboxAttachmentAccess,
    G: MailboxAttachmentAccess,
    I: MailboxAttachmentAccess,
{
    async fn download(
        &self,
        provider: UserProvider,
        mailbox: email_core::mailbox::MailboxKey,
        message_id: &str,
        attachment_id: &str,
    ) -> Result<Vec<u8>, MailboxError> {
        match provider {
            UserProvider::Gmail => {
                self.gmail
                    .download(provider, mailbox, message_id, attachment_id)
                    .await
            }
            UserProvider::Imap => {
                self.imap
                    .download(provider, mailbox, message_id, attachment_id)
                    .await
            }
            UserProvider::Outlook => {
                self.outlook
                    .download(provider, mailbox, message_id, attachment_id)
                    .await
            }
        }
    }
}

fn provider_error(error: EmailApiError) -> AttachmentError {
    match error {
        EmailApiError::NotFound => AttachmentError::NotFound,
        EmailApiError::AuthRequired => AttachmentError::Reauthorization,
        EmailApiError::Forbidden => AttachmentError::Forbidden,
        EmailApiError::RateLimited { retry_after, .. } => {
            AttachmentError::RateLimited { retry_after }
        }
        EmailApiError::ContentTooLarge => AttachmentError::ContentTooLarge,
        EmailApiError::Conflict
        | EmailApiError::OutdatedCursor
        | EmailApiError::Transient { .. }
        | EmailApiError::CredentialsUnavailable { .. }
        | EmailApiError::Permanent { .. }
        | EmailApiError::SendRejected { .. } => AttachmentError::Infrastructure,
    }
}

pub struct MailAttachmentFiles {
    pub db: sqlx::PgPool,
    pub s3: s3_client::S3,
    pub bucket: String,
    pub distribution_url: String,
    pub public_key_id: String,
    pub private_key: String,
    pub url_ttl_seconds: u64,
    pub dss: document_storage_service_client::DocumentStorageServiceClient,
    pub sfs: static_file_service_client::StaticFileServiceClient,
    pub properties: Arc<SystemPropertiesServiceImpl<PgSystemPropertiesRepository>>,
}
impl MailAttachmentFiles {
    fn key(record: &AttachmentReadRecord) -> String {
        format!(
            "temp/{}/{}-{}",
            record.link.id,
            record.attachment.db_id,
            record.attachment.filename.as_deref().unwrap_or_default()
        )
    }
    fn url(&self, key: &str) -> Result<String, AttachmentError> {
        let object_url = format!("{}/{}", self.distribution_url, urlencoding::encode(key));
        // Local AWS has no CloudFront: sign for S3 when that is opted in. A
        // failure fails the request rather than serving an unsigned URL.
        let local_url = macro_aws_config::sign_local_object_get(&object_url, self.url_ttl_seconds)
            .map_err(|error| {
                tracing::error!(?error, "unable to sign local attachment url");
                AttachmentError::Infrastructure
            })?;
        if let Some(url) = local_url {
            return Ok(url);
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| AttachmentError::Infrastructure)?
            .as_secs();
        let options = cloudfront_sign::SignedOptions {
            key_pair_id: self.public_key_id.clone(),
            date_less_than: now.saturating_add(self.url_ttl_seconds),
            private_key: self.private_key.clone(),
            ..Default::default()
        };
        cloudfront_sign::get_signed_url(&object_url, &options)
            .map_err(|_| AttachmentError::Infrastructure)
    }
}
fn failed<E: std::fmt::Debug>(error: E) -> AttachmentError {
    tracing::warn!(?error, "attachment storage deferred");
    AttachmentError::Infrastructure
}
impl AttachmentFiles for MailAttachmentFiles {
    async fn cached_url(
        &self,
        record: &AttachmentReadRecord,
    ) -> Result<Option<String>, AttachmentError> {
        let key = Self::key(record);
        if self.s3.exists(&self.bucket, &key).await.map_err(failed)? {
            Ok(Some(self.url(&key)?))
        } else {
            Ok(None)
        }
    }
    async fn store_download(
        &self,
        record: &AttachmentReadRecord,
        bytes: Vec<u8>,
    ) -> Result<String, AttachmentError> {
        let key = Self::key(record);
        self.s3
            .put(&self.bucket, &key, &bytes)
            .await
            .map_err(failed)?;
        self.url(&key)
    }
    async fn store_document(
        &self,
        record: &AttachmentReadRecord,
        bytes: Vec<u8>,
    ) -> Result<String, AttachmentError> {
        let attachment_metadata =
            email_db_client::attachments::provider::upload::fetch_attachment_upload_metadata_by_id(
                &self.db,
                record.attachment.db_id,
            )
            .await
            .map_err(failed)?
            .ok_or(AttachmentError::NotFound)?;
        let recipients =
            email_db_client::contacts::get::fetch_db_recipients(&self.db, record.message_id)
                .await
                .map_err(failed)?;
        let args = AttachmentUploadArgs {
            attachment_metadata,
            recipient_emails: recipients
                .into_iter()
                .filter(|(_, kind)| *kind == EmailRecipientType::To)
                .filter_map(|(contact, _)| contact.email_address)
                .collect(),
            backfill: false,
            upload_destination: AttachmentUploadDestination::Dss,
        };
        let document_id = crate::util::upload_attachment::store_attachment(
            crate::util::upload_attachment::AttachmentStorageContext {
                db: &self.db,
                dss_client: &self.dss,
                sfs_client: &self.sfs,
                system_properties_service: &self.properties,
                link: &record.link,
            },
            &args,
            bytes,
        )
        .await
        .map_err(|error| match error {
            crate::util::upload_attachment::UploadAttachmentError::AttachmentDeleted => {
                AttachmentError::NotFound
            }
            error => failed(error),
        })?;
        // Someone is waiting to open this copy: mark it ready now instead of
        // when the upload finalizer gets to it. If document storage can't, the
        // finalizer still marks it ready, as it did before.
        match self.dss.mark_document_upload_ready(&document_id).await {
            Ok(true) => {}
            Ok(false) => {
                tracing::info!(%document_id, "document storage doesn't hold the attachment's copy yet; the upload finalizer marks it ready");
            }
            Err(error) => {
                tracing::warn!(error = ?error, %document_id, "the attachment's copy waits for the upload finalizer");
            }
        }
        Ok(document_id)
    }
}

#[cfg(test)]
mod test;
