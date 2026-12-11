//! Inboxes, Redis window and inbox sync queue behind a look at labels.

use super::persistence_error::InboxPersistenceError;
use email_core::mailbox::label_catalog_look::{
    LabelCatalogRequests, LabelCatalogWindow, LookedAtInboxes,
};
use email_core::models::{EmailErr, UserProvider};
use email_core::ports::EmailUserRepo;
use email_types::gmail::inbox_sync::{InboxSyncOperation, InboxSyncPubsubMessage};
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

pub struct LookedAtGmailInboxes(pub email_outbound::EmailPgRepo);

impl LookedAtInboxes for LookedAtGmailInboxes {
    type Err = EmailErr;

    async fn gmail_inboxes(&self, viewer: &MacroUserIdStr<'static>) -> Result<Vec<Uuid>, EmailErr> {
        Ok(self
            .0
            .user_usable_inboxes(viewer.clone())
            .await?
            .into_iter()
            .filter(|link| link.provider == UserProvider::Gmail && link.is_sync_active)
            .map(|link| link.id)
            .collect())
    }
}

pub struct LabelCatalogLookWindow(pub Arc<crate::util::redis::RedisClient>);

impl LabelCatalogWindow for LabelCatalogLookWindow {
    type Err = InboxPersistenceError;

    async fn reserve(&self, link_id: Uuid, every: Duration) -> Result<bool, Self::Err> {
        self.0
            .reserve_label_catalog_look(link_id, every)
            .await
            .map_err(Into::into)
    }

    async fn release(&self, link_id: Uuid) -> Result<(), Self::Err> {
        self.0
            .release_label_catalog_look(link_id)
            .await
            .map_err(Into::into)
    }
}

pub struct LabelCatalogLookQueue(pub sqs_client::SQS);

impl LabelCatalogRequests for LabelCatalogLookQueue {
    type Err = InboxPersistenceError;

    async fn request(&self, link_id: Uuid) -> Result<(), Self::Err> {
        self.0
            .enqueue_gmail_inbox_sync_notification(InboxSyncPubsubMessage {
                link_id,
                operation: InboxSyncOperation::LabelCatalog,
            })
            .await
            .map_err(Into::into)
    }
}
