//! Label rename adapters reuse mailbox access and the inbox-sync catalog.
use email_api_client_core::models::EmailApiError;
use email_core::mailbox::{MailboxError, label_rename::*, settings::MailboxSettingsRepository};
use email_types::service::label::Label;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

pub(crate) type RenameLabels = LabelRenameService<
    PgLabelRenameAccess,
    PgLabelRenameAccess,
    GmailLabelRename,
    super::inbox_lifecycle::inbox_sync::InboxSyncSqs,
>;

#[derive(Clone)]
pub(crate) struct PgLabelRenameAccess {
    pub db: sqlx::PgPool,
    pub mailbox: email_outbound::mailbox_pg::PgMailboxSync,
}
pub(crate) struct GmailLabelRename(pub super::email_api::GmailApi);

impl LabelRenameAccess for PgLabelRenameAccess {
    async fn inbox(
        &self,
        actor: &MacroUserIdStr<'_>,
        link: Uuid,
    ) -> Result<LabelRenameInbox, MailboxError> {
        let mailbox = self.mailbox.accessible(actor, link).await?;
        let link = email_db_client::links::get::fetch_link_by_id(&self.db, link)
            .await
            .map_err(|_| MailboxError::Persistence)?
            .ok_or(EmailApiError::NotFound)?;
        Ok(LabelRenameInbox {
            mailbox,
            owner: link.macro_id,
        })
    }
}

impl LabelRenameGateway for GmailLabelRename {
    async fn rename(&self, link: Uuid, provider_id: &str, name: &str) -> Result<(), EmailApiError> {
        self.0.rename_label(link, provider_id, name).await
    }
    async fn catalog(&self, link: Uuid) -> Result<Vec<Label>, EmailApiError> {
        self.0.list_labels(link).await
    }
}

impl LabelRenameRecords for PgLabelRenameAccess {
    async fn label(&self, link: Uuid, id: Uuid) -> Result<Option<Label>, MailboxError> {
        email_db_client::labels::get::fetch_label_by_id(&self.db, id, link)
            .await
            .map_err(|_| MailboxError::Persistence)
    }
    async fn messages(
        &self,
        link: Uuid,
        provider_id: &str,
        after: Uuid,
        limit: u16,
    ) -> Result<Vec<email_core::mailbox::inbox_sync::LabelledMessage>, MailboxError> {
        Ok(email_db_client::labels::get::fetch_labelled_messages_page(
            &self.db,
            link,
            provider_id,
            after,
            i64::from(limit),
        )
        .await
        .map_err(|_| MailboxError::Persistence)?
        .into_iter()
        .map(|message| email_core::mailbox::inbox_sync::LabelledMessage {
            message_id: message.message_id,
            thread_id: message.thread_id,
        })
        .collect())
    }
    async fn begin_refresh(
        &self,
        actor: &MacroUserIdStr<'_>,
        inbox: &LabelRenameInbox,
        label: &Label,
    ) -> Result<LabelRefreshLease, MailboxError> {
        self.mailbox.begin_label_refresh(actor, inbox, label).await
    }
    async fn claim_refresh(&self) -> Result<Option<LabelRefreshLease>, MailboxError> {
        self.mailbox.claim_label_refresh().await
    }
    async fn publish_refresh(
        &self,
        lease: &LabelRefreshLease,
        name: &str,
    ) -> Result<(), MailboxError> {
        self.mailbox.publish_label_refresh(lease, name).await
    }
    async fn defer_refresh(&self, lease: &LabelRefreshLease) -> Result<(), MailboxError> {
        self.mailbox.defer_label_refresh(lease).await
    }
    async fn advance_refresh(
        &self,
        lease: &LabelRefreshLease,
        after: Option<Uuid>,
    ) -> Result<(), MailboxError> {
        self.mailbox.advance_label_refresh(lease, after).await
    }
}
