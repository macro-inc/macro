//! Label rename adapters reuse mailbox access and the inbox-sync catalog.
use email_api_client_core::models::EmailApiError;
use email_core::mailbox::{MailboxError, label_rename::*, settings::MailboxSettingsRepository};
use email_labels_core::reads::LabelReads;
use email_labels_outbound::PgLabelCatalog;
use email_links_core::ports::LinkReads;
use email_types::service::label::Label;
use feature_flags_core::FeatureFlags;
use feature_flags_outbound::FeatureFlagsClient;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Opens label management in Mail, and Gmail label renaming, to a person.
pub const LABEL_MANAGEMENT_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_EMAIL_LABEL_MANAGEMENT;

/// `enable-email-label-management` for one person; a failed evaluation is off.
pub(crate) struct LabelManagementRollout {
    flags: FeatureFlagsClient,
}

impl LabelManagementRollout {
    pub(crate) fn new(flags: FeatureFlagsClient) -> Self {
        Self { flags }
    }

    pub(crate) async fn enabled(&self, user: &MacroUserIdStr<'_>) -> bool {
        self.flags
            .load(user)
            .await
            .inspect_err(|error| {
                tracing::warn!(?error, "label management flag unavailable; leaving it off");
            })
            .unwrap_or_default()
            .is_enabled(LABEL_MANAGEMENT_FLAG)
    }
}

pub(crate) type RenameLabels =
    LabelRenameService<PgLabelRenameAccess, PgLabelRenameAccess, GmailLabelRename, LabelReindexSqs>;

/// Search reindex requests for the threads a renamed label is on.
pub(crate) struct LabelReindexSqs(pub sqs_client::SQS);

impl email_core::mailbox::inbox_sync::ThreadReindexQueue for LabelReindexSqs {
    type ReindexError = super::persistence_error::InboxPersistenceError;

    async fn enqueue_thread_reindex(
        &self,
        owner: &MacroUserIdStr<'static>,
        threads: Vec<Uuid>,
    ) -> Result<(), Self::ReindexError> {
        super::thread_reindex::enqueue(&self.0, owner, threads)
            .await
            .map_err(Into::into)
    }
}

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
        let link = email_links_outbound::PgEmailLinks::new(self.db.clone())
            .link_by_id(link)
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
        PgLabelCatalog(&self.db)
            .label_by_id(id, link)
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
        Ok(PgLabelCatalog(&self.db)
            .labelled_messages_page(link, provider_id, after, i64::from(limit))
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
