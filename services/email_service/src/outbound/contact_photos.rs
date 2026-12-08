use email_api_client_core::models::ContactPhoto;
use email_sfs_mappings_core::SfsMappingStore;
use email_sfs_mappings_outbound::PgSfsMappings;
use static_file_service_client::StaticFileServiceClient;
use {
    email_core::mailbox::MailboxError, email_core::mailbox::MailboxKey,
    email_core::mailbox::contacts::ContactPhotoStorage,
};

pub struct ContactPhotoStore {
    pub db: sqlx::PgPool,
    pub sfs: StaticFileServiceClient,
}

impl ContactPhotoStorage for ContactPhotoStore {
    async fn store(
        &self,
        mailbox: MailboxKey,
        hash: &str,
        photo: ContactPhoto,
    ) -> Result<String, MailboxError> {
        let key = format!("outlook-avatar/{}/{hash}", mailbox.link_id);
        let mappings = PgSfsMappings::new(self.db.clone());
        if let Some(url) = mappings
            .fetch_sfs_mapping(&key)
            .await
            .map_err(|_| MailboxError::Persistence)?
        {
            return Ok(url);
        }
        // No provider URL, email address or credential becomes public metadata.
        let result = self
            .sfs
            .put_named_bytes("avatar", photo.bytes.into(), &photo.content_type)
            .await
            .map_err(|_| MailboxError::Persistence)?;
        let url = result.file_location;
        mappings
            .insert_sfs_mappings(&std::collections::HashMap::from([(key, url.clone())]))
            .await
            .map_err(|_| MailboxError::Persistence)?;
        Ok(url)
    }
}
