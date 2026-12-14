//! Existing contact-photo persistence, image storage, and gateway leaves.

use crate::pubsub::util::cg_refresh_email;
use crate::util::process_pre_insert::sfs_map::fetch_and_upload_to_sfs;
use connection_gateway_client::client::ConnectionGatewayClient;
use email_links_core::ports::LinkReads;
use email_sfs_mappings_core::SfsMappingStore;
use email_sfs_mappings_outbound::PgSfsMappings;
use email_types::api::refresh::RefreshEmailEvent;
use email_types::service::{contact::Contact, link::Link};
use sqlx::PgPool;
use static_file_service_client::StaticFileServiceClient;
use std::collections::HashMap;
use uuid::Uuid;
use {
    email_core::mailbox::contacts::sfs_upload::PhotoSyncedNotifier,
    email_core::mailbox::contacts::sfs_upload::SfsPhotoContacts,
    email_core::mailbox::contacts::sfs_upload::SfsPhotoMappings,
    email_core::mailbox::contacts::sfs_upload::SfsPhotoUploader,
};

/// Original source/destination mapping queries.
pub struct PgSfsPhotoMappings(pub PgPool);

impl SfsPhotoMappings for PgSfsPhotoMappings {
    async fn find(&self, source: &str) -> anyhow::Result<Option<String>> {
        Ok(PgSfsMappings::new(self.0.clone())
            .fetch_sfs_mapping(source)
            .await?)
    }

    async fn insert(&self, source: String, destination: String) -> anyhow::Result<()> {
        PgSfsMappings::new(self.0.clone())
            .insert_sfs_mappings(&HashMap::from([(source, destination)]))
            .await?;
        Ok(())
    }
}

/// Original contact upsert and owning-inbox read.
pub struct PgSfsPhotoContacts(pub PgPool);

impl SfsPhotoContacts for PgSfsPhotoContacts {
    async fn upsert(&self, contact: Contact) -> anyhow::Result<()> {
        let contact = email_types::parse::service_to_db::map_new_contact_to_db(&contact);
        email_contacts_outbound::upsert_sync::upsert_contacts(&self.0, &[contact])
            .await
            .map(|_| ())
            .map_err(Into::into)
    }

    async fn link(&self, link_id: Uuid) -> anyhow::Result<Option<Link>> {
        Ok(email_links_outbound::PgEmailLinks::new(self.0.clone())
            .link_by_id(link_id)
            .await?)
    }
}

/// Original image fetch, validation, and static-file upload.
pub struct SfsPhotoUploadClient(pub StaticFileServiceClient);

impl SfsPhotoUploader for SfsPhotoUploadClient {
    async fn fetch_and_upload(&self, source: &str) -> anyhow::Result<Option<(String, String)>> {
        fetch_and_upload_to_sfs(self.0.clone(), source).await
    }
}

/// Original best-effort connection gateway refresh.
pub struct PhotoSyncedGateway(pub ConnectionGatewayClient);

impl PhotoSyncedNotifier for PhotoSyncedGateway {
    async fn photo_synced(&self, macro_id: &str, link_id: Uuid) {
        cg_refresh_email(
            &self.0,
            macro_id,
            RefreshEmailEvent::PhotoSynced { link_id },
        )
        .await;
    }
}
