use super::database_error::database_error;
use super::*;
use crate::outbound::backfill_jobs::store_error;
use email_backfill_core::BackfillJobStore;
use email_core::message_labels::state as label_state;
use email_outbound::label_state_pg::PgLabelCatalog;
use email_types::service::{attachment::AttachmentUploadMetadata, label::Label};
use {
    email_core::mailbox::inbox_sync::InboxSyncAttachmentRecipients,
    email_core::mailbox::inbox_sync::LabelCatalogRepository,
    email_core::mailbox::inbox_sync::LabelledMessage,
};

impl LabelCatalogRepository for PgBackfillWorker {
    type CatalogError = BackfillDatabaseError;
    async fn stored_catalog(&self, link: Uuid) -> Result<Vec<Label>, Self::CatalogError> {
        email_db_client::labels::get::fetch_labels_by_link_id(&self.jobs.0, link)
            .await
            .map_err(database_error)
    }
    async fn delete_stored_catalog(
        &self,
        link: Uuid,
        labels: Vec<String>,
    ) -> Result<u64, Self::CatalogError> {
        label_state::delete_labels_by_provider_ids(&mut PgLabelCatalog(&self.jobs.0), link, labels)
            .await
            .map_err(database_error)
    }
    async fn upsert_stored_catalog(&self, labels: Vec<Label>) -> Result<(), Self::CatalogError> {
        label_state::insert_or_update_labels(&mut PgLabelCatalog(&self.jobs.0), labels)
            .await
            .map_err(database_error)
    }
    async fn labelled_messages(
        &self,
        link: Uuid,
        label: &str,
        after: Uuid,
        limit: u16,
    ) -> Result<Vec<LabelledMessage>, Self::CatalogError> {
        Ok(email_db_client::labels::get::fetch_labelled_messages_page(
            &self.jobs.0,
            link,
            label,
            after,
            i64::from(limit),
        )
        .await
        .map_err(database_error)?
        .into_iter()
        .map(|message| LabelledMessage {
            message_id: message.message_id,
            thread_id: message.thread_id,
        })
        .collect())
    }
}
impl BackfillInitRepository for PgBackfillWorker {
    async fn claim_init_lease(&self, job: Uuid) -> anyhow::Result<InitLeaseClaim> {
        let attempt = self.jobs.store().claim_init_lease(job).await;
        Ok(attempt.map_err(store_error)?.into())
    }
    async fn renew_init_lease(&self, job: Uuid, token: Uuid) -> anyhow::Result<InitLeaseRenewal> {
        let attempt = self.jobs.store().renew_init_lease(job, token).await;
        Ok(attempt.map_err(store_error)?.into())
    }
    async fn release_init_lease(&self, job: Uuid, token: Uuid) -> anyhow::Result<()> {
        self.jobs
            .store()
            .release_init_lease(job, token)
            .await
            .map(|_| ())
            .map_err(store_error)
    }
    async fn update_total_threads(&self, job: Uuid, total: i32) -> anyhow::Result<()> {
        self.jobs
            .store()
            .update_job_total_threads(job, total)
            .await
            .map_err(store_error)
    }
    async fn finalize_initialization(&self, job: Uuid, token: Uuid) -> anyhow::Result<bool> {
        self.jobs
            .store()
            .finalize_initialization(job, token)
            .await
            .map_err(store_error)
    }
}

impl BackfillCompletionRepository for PgBackfillWorker {
    async fn complete_job(
        &self,
        job: Uuid,
        token: Option<Uuid>,
    ) -> anyhow::Result<BackfillCompletion> {
        let attempt = self.jobs.store().complete_backfill_job(job, token).await;
        Ok(attempt.map_err(store_error)?.into())
    }
    async fn claim_completion(&self, job: Uuid) -> anyhow::Result<Option<Uuid>> {
        self.jobs
            .store()
            .claim_completion_effects(job)
            .await
            .map_err(store_error)
    }
    async fn completion_pending(&self, job: Uuid) -> anyhow::Result<bool> {
        self.jobs
            .store()
            .completion_effects_pending(job)
            .await
            .map_err(store_error)
    }
    async fn release_completion(&self, job: Uuid, token: Uuid) -> anyhow::Result<()> {
        self.jobs
            .store()
            .release_completion_effects(job, token)
            .await
            .map(|_| ())
            .map_err(store_error)
    }
    async fn renew_completion(&self, job: Uuid, token: Uuid) -> anyhow::Result<bool> {
        self.jobs
            .store()
            .renew_completion_effects(job, token)
            .await
            .map_err(store_error)
    }
    async fn retire_completion(&self, job: Uuid, token: Uuid) -> anyhow::Result<()> {
        self.jobs
            .store()
            .mark_completion_effects_complete(job, token)
            .await
            .map_err(store_error)
    }
}

impl BackfillFollowupRepository for PgBackfillWorker {
    async fn job_attachments(&self, link: Uuid) -> anyhow::Result<Vec<AttachmentUploadMetadata>> {
        email_db_client::attachments::provider::upload::fetch_job_attachments_for_backfill(
            &self.jobs.0,
            link,
        )
        .await
    }
    async fn thread_attachments(
        &self,
        thread: Uuid,
    ) -> anyhow::Result<(Vec<AttachmentUploadMetadata>, Vec<AttachmentUploadMetadata>)> {
        tokio::try_join!(
            email_db_client::attachments::provider::upload::thread_document_atts_for_backfill(
                &self.jobs.0,
                thread
            ),
            email_db_client::attachments::provider::upload::thread_media_atts_for_backfill(
                &self.jobs.0,
                thread
            )
        )
    }
    async fn attachment_recipients(
        &self,
        messages: &[Uuid],
    ) -> anyhow::Result<InboxSyncAttachmentRecipients> {
        Ok(
            email_contacts_outbound::get::fetch_db_recipients_in_bulk(&self.jobs.0, messages)
                .await?,
        )
    }
    async fn contact_emails(&self, link: Uuid) -> anyhow::Result<Vec<String>> {
        Ok(
            email_contacts_outbound::get::fetch_contacts_emails_by_link_id(&self.jobs.0, link)
                .await?,
        )
    }
}
