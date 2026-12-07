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
        limit: u16,
    ) -> Result<Vec<email_core::mailbox::inbox_sync::LabelledMessage>, MailboxError> {
        Ok(email_db_client::labels::get::fetch_labelled_messages_page(
            &self.db,
            link,
            provider_id,
            Uuid::nil(),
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
    async fn store_name(
        &self,
        actor: &MacroUserIdStr<'_>,
        mailbox: email_core::mailbox::settings::SettingsMailbox,
        id: Uuid,
        provider_id: &str,
        name: &str,
    ) -> Result<(), MailboxError> {
        self.mailbox
            .publish_label_name(actor, mailbox, id, provider_id, name)
            .await
    }
}
