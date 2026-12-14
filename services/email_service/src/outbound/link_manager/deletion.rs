//! Existing physical-deletion leaves; orchestration lives in the email domain.

use crate::outbound::auth_call::AuthCallError;
use crate::outbound::email_api::GmailApi;
use crate::pubsub::util::cg_refresh_email;
use crate::util::redis::RedisClient;
use authentication_service_rpc::AccountLinks;
use authentication_service_rpc::api::{FusionAuthUserId, IdentityProviderName, LinkedEmail};
use authentication_service_rpc::client::AuthRpcClient;
use connection_gateway_client::client::ConnectionGatewayClient;
use contacts_core::ports::ContactListIngress;
use email_api_client_core::models::EmailApiError;
use email_links_core::ports::{LinkHistory, LinkWrites};
use email_types::{
    api::refresh::RefreshEmailEvent,
    service::{cache::TokenCacheKey, link::Link},
};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::{PgPool, Postgres, pool::PoolConnection};
use std::sync::Arc;
use uuid::Uuid;
use {
    email_core::mailbox::link_manager::deletion::LinkDeletionAuth,
    email_core::mailbox::link_manager::deletion::LinkDeletionGmail,
    email_core::mailbox::link_manager::deletion::LinkDeletionRefresh,
    email_core::mailbox::link_manager::deletion::LinkDeletionRepository,
    email_core::mailbox::link_manager::deletion::PromotedMailboxCleanup,
};

#[cfg(test)]
mod test;

pub(crate) struct PgLinkDeletion(pub PgPool);
pub(crate) struct PromotedCleanup(PoolConnection<Postgres>);

impl LinkDeletionRepository for PgLinkDeletion {
    type AcquireError = sqlx::Error;
    type Connection = PromotedCleanup;

    async fn mark_link_deleting(&self, link: Uuid) -> anyhow::Result<()> {
        Ok(email_links_outbound::PgEmailLinks::new(self.0.clone())
            .mark_deleting(link)
            .await?)
    }
    async fn cancel_active_jobs(&self, link: Uuid) -> anyhow::Result<usize> {
        use email_backfill_core::BackfillJobStore;
        email_backfill_outbound::PgBackfillJobStore::new(self.0.clone())
            .cancel_active_jobs_by_link_id(link)
            .await
            .map_err(crate::outbound::backfill_jobs::store_error)
    }
    async fn set_deleted_at(&self, link: Uuid, reason: &str) -> anyhow::Result<()> {
        Ok(email_links_outbound::PgEmailLinks::new(self.0.clone())
            .record_deleted(link, reason)
            .await?)
    }
    async fn acquire(&self) -> Result<Self::Connection, Self::AcquireError> {
        self.0.acquire().await.map(PromotedCleanup)
    }
}

impl PromotedMailboxCleanup for PromotedCleanup {
    async fn delete_promoted_mailbox_user(&mut self, owner: &str) -> anyhow::Result<Option<Uuid>> {
        macro_db_client::shared_inbox::delete_promoted_mailbox_user(&mut self.0, owner).await
    }
}

pub(crate) struct DeletionGmail {
    pub api: GmailApi,
    pub cache: RedisClient,
}

impl LinkDeletionGmail for DeletionGmail {
    async fn stop_subscription_for_link(&self, link: &Link) -> Result<(), EmailApiError> {
        self.api.stop_subscription_for_link(link).await
    }
    async fn delete_gmail_access_token(&self, key: &TokenCacheKey) -> anyhow::Result<()> {
        self.cache.delete_gmail_access_token(key).await
    }
}

pub(crate) struct DeletionAuth(pub AuthRpcClient);

impl LinkDeletionAuth for DeletionAuth {
    type Err = AuthCallError;
    async fn remove_link(&self, user: &str, email: &str, provider: &str) -> Result<(), Self::Err> {
        Ok(self
            .0
            .remove_link(
                FusionAuthUserId::try_new(user)?,
                LinkedEmail::try_new(email)?,
                IdentityProviderName::try_new(provider)?,
            )
            .await?)
    }
    async fn delete_inbox_grant_user(&self, user: &str) -> Result<(), Self::Err> {
        Ok(self
            .0
            .delete_inbox_grant_user(FusionAuthUserId::try_new(user)?)
            .await?)
    }
}

pub(crate) struct DeletionRefresh<C = crate::composition::ContactsProducer> {
    pub gateway: ConnectionGatewayClient,
    pub contacts: Arc<C>,
}

impl<C: ContactListIngress> LinkDeletionRefresh for DeletionRefresh<C> {
    async fn link_removed(&self, owner: &str, link_id: Uuid) {
        cg_refresh_email(
            &self.gateway,
            owner,
            RefreshEmailEvent::LinkRemoved { link_id },
        )
        .await;
    }
    async fn directory_changed(&self, owner: &MacroUserIdStr<'static>) {
        // Best effort, like the refresh: the clients' periodic scan drops the
        // contacts anyway.
        let _ = self
            .contacts
            .directory_changed(vec![owner.clone()], Vec::new())
            .await
            .inspect_err(|error| {
                tracing::error!(?error, "failed to notify contacts of a removed inbox");
            });
    }
}
