//! Every `email_links_core` port over one pool.

use email_links_core::models::{InboxDetails, ReadableInbox, SearchInbox};
use email_links_core::ports::{GmailHistories, InboxDirectory, LinkHistory, LinkReads, LinkWrites};
use email_types::service::link::{Link, UserProvider};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::EmailLinksError;
use crate::{histories, link_history, reads, writes};

/// Email links in Postgres. Cheap to clone; build one where a pool is at hand.
#[derive(Clone, Debug)]
pub struct PgEmailLinks {
    pool: PgPool,
}

impl PgEmailLinks {
    /// Reads and writes through `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl LinkReads for PgEmailLinks {
    type Err = EmailLinksError;

    async fn link_by_id(&self, link_id: Uuid) -> Result<Option<Link>, EmailLinksError> {
        reads::fetch_link_by_id(&self.pool, link_id).await
    }

    async fn link_by_email(
        &self,
        email_address: &str,
        provider: UserProvider,
    ) -> Result<Option<Link>, EmailLinksError> {
        reads::fetch_link_by_email(&self.pool, email_address, provider).await
    }

    async fn link_by_macro_id(&self, macro_id: &str) -> Result<Option<Link>, EmailLinksError> {
        reads::fetch_link_by_macro_id(&self.pool, macro_id).await
    }

    async fn link_by_macro_id_and_email_address(
        &self,
        macro_id: &str,
        email_address: &str,
    ) -> Result<Option<Link>, EmailLinksError> {
        reads::fetch_link_by_macro_id_and_email_address(&self.pool, macro_id, email_address).await
    }

    async fn links_by_fusionauth_user_id(
        &self,
        fusionauth_user_id: &str,
    ) -> Result<Vec<Link>, EmailLinksError> {
        reads::fetch_links_by_fusionauth_user_id(&self.pool, fusionauth_user_id).await
    }

    async fn owned_link_for_message(
        &self,
        macro_id: &str,
        message_id: Uuid,
    ) -> Result<Option<Link>, EmailLinksError> {
        reads::fetch_owned_link_for_message(&self.pool, macro_id, message_id).await
    }
}

impl InboxDirectory for PgEmailLinks {
    type Err = EmailLinksError;

    async fn accessible_inboxes(&self, macro_id: &str) -> Result<Vec<Link>, EmailLinksError> {
        reads::fetch_inboxes_for_macro_id(&self.pool, macro_id).await
    }

    async fn search_inboxes(&self, macro_id: &str) -> Result<Vec<SearchInbox>, EmailLinksError> {
        reads::fetch_search_inboxes_for_macro_id(&self.pool, macro_id).await
    }

    async fn inbox_details(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<InboxDetails>, EmailLinksError> {
        reads::fetch_inbox_details_for_macro_id(&self.pool, macro_id).await
    }

    async fn readable_owned_inboxes(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<ReadableInbox>, EmailLinksError> {
        reads::fetch_readable_owned_inboxes(&self.pool, macro_id).await
    }
}

impl LinkWrites for PgEmailLinks {
    type Err = EmailLinksError;

    async fn set_needs_reauth(&self, link_id: Uuid) -> Result<bool, EmailLinksError> {
        writes::set_link_needs_reauth(&self.pool, link_id).await
    }

    async fn clear_needs_reauth(&self, link_id: Uuid) -> Result<(), EmailLinksError> {
        writes::clear_link_needs_reauth(&self.pool, link_id).await
    }

    async fn update_fusionauth_user_id(
        &self,
        link_id: Uuid,
        fusionauth_user_id: &str,
    ) -> Result<(), EmailLinksError> {
        writes::update_link_fusionauth_user_id(&self.pool, link_id, fusionauth_user_id).await
    }

    async fn mark_deleting(&self, link_id: Uuid) -> Result<(), EmailLinksError> {
        writes::mark_link_deleting(&self.pool, link_id).await
    }
}

impl LinkHistory for PgEmailLinks {
    type Err = EmailLinksError;

    async fn record_connected(
        &self,
        link_id: Uuid,
        fusionauth_user_id: &str,
        email_address: &str,
        provider: UserProvider,
    ) -> Result<(), EmailLinksError> {
        link_history::insert_email_link_history(
            &self.pool,
            link_id,
            fusionauth_user_id,
            email_address,
            provider,
        )
        .await
    }

    async fn record_deleted(
        &self,
        link_id: Uuid,
        deletion_reason: &str,
    ) -> Result<(), EmailLinksError> {
        link_history::set_deleted_at(&self.pool, link_id, deletion_reason).await
    }
}

impl GmailHistories for PgEmailLinks {
    type Err = EmailLinksError;

    async fn history_id_for_link(
        &self,
        email_address: &str,
        provider: UserProvider,
    ) -> Result<Option<String>, EmailLinksError> {
        histories::fetch_history_id_for_link(&self.pool, email_address, provider).await
    }
}
