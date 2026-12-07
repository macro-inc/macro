//! PostgreSQL statements behind durable-delivery domain decisions.
use email_core::scheduled_delivery::deletion::{
    self, DeletionQueries, DeletionStore, DeletionTransaction,
};
use email_core::scheduled_delivery::state::{
    self, ClaimStore, ClaimTransaction, CompletionQueries, DeliveryClaim, DeliveryTransitions,
    ProviderAcceptance,
};
use email_db_client::messages::delete;
use email_db_client::messages::scheduled::delivery;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use std::ops::DerefMut;
use uuid::Uuid;

/// The pool behind the delivery, deletion and scheduled-draft ports.
#[derive(Clone, Copy)]
pub struct PgDeliveryStore<'a>(pub &'a PgPool);

/// A connection (a borrowed one or an owned transaction) behind the delivery
/// statement ports.
pub struct PgDeliveryTx<C>(pub C);

/// Owned transaction; early domain returns drop it without an explicit commit.
pub struct PgClaimTransaction(Transaction<'static, Postgres>);

impl ClaimStore for PgDeliveryStore<'_> {
    type Transaction = PgClaimTransaction;
    async fn begin(&self) -> anyhow::Result<Self::Transaction> {
        Ok(PgClaimTransaction(self.0.begin().await?))
    }
}
impl ClaimTransaction for PgClaimTransaction {
    async fn message_sent(&mut self, link: Uuid, message: Uuid) -> anyhow::Result<Option<bool>> {
        delivery::message_sent(&mut self.0, link, message).await
    }
    async fn schedule(
        &mut self,
        link: Uuid,
        message: Uuid,
        lease: i32,
    ) -> anyhow::Result<Option<state::ScheduleFacts>> {
        Ok(delivery::schedule_facts(&mut self.0, link, message, lease)
            .await?
            .map(|row| state::ScheduleFacts {
                send_time: row.send_time,
                processing: row.processing,
                actor_id: row.actor_id,
                agent_correlation_id: row.agent_correlation_id,
                cascade: row.cascade,
                delivery_claim_id: row.delivery_claim_id,
                delivery_started_at: row.delivery_started_at,
                delivery_message_id: row.delivery_message_id,
                delivery_provider_id: row.delivery_provider_id,
                delivery_provider_thread_id: row.delivery_provider_thread_id,
                delivery_status: row.delivery_status,
                approved_attachments: row.approved_attachments,
                available: row.available,
            }))
    }
    async fn acquire(
        &mut self,
        link: Uuid,
        message: Uuid,
        token: Uuid,
        lease: i32,
        header: Option<&str>,
        legacy: bool,
    ) -> anyhow::Result<()> {
        delivery::acquire_claim(&mut self.0, link, message, token, lease, header, legacy).await
    }
    async fn attempt(
        &mut self,
        link: Uuid,
        message: Uuid,
    ) -> anyhow::Result<Option<state::AttemptFacts>> {
        Ok(delivery::attempt_facts(&mut self.0, link, message)
            .await?
            .map(|row| state::AttemptFacts {
                request: row.request,
                prepared_content: row.prepared_content,
            }))
    }
    async fn commit(self) -> anyhow::Result<()> {
        Ok(self.0.commit().await?)
    }
}
impl DeliveryTransitions for PgDeliveryStore<'_> {
    async fn begin_submission(&self, claim: &DeliveryClaim, lease: i32) -> anyhow::Result<u64> {
        delivery::begin_submission(
            self.0,
            claim.schedule.message_id,
            claim.schedule.link_id,
            claim.token.0,
            lease,
        )
        .await
    }
    async fn record_acceptance(
        &self,
        claim: &DeliveryClaim,
        acceptance: &ProviderAcceptance,
    ) -> anyhow::Result<u64> {
        let Some(header) = claim.message_id_header.as_deref() else {
            return Ok(0);
        };
        delivery::record_acceptance(
            self.0,
            claim.schedule.message_id,
            claim.schedule.link_id,
            header,
            &acceptance.provider_id,
            acceptance.provider_thread_id.as_deref(),
        )
        .await
    }
    async fn release_preparation(&self, claim: &DeliveryClaim, retry: i32) -> anyhow::Result<()> {
        delivery::release_preparation(
            self.0,
            claim.schedule.message_id,
            claim.schedule.link_id,
            claim.token.0,
            retry,
        )
        .await
    }
    async fn pause_delivery(
        &self,
        claim: &DeliveryClaim,
        unconfirmed: bool,
        retry: i32,
    ) -> anyhow::Result<()> {
        delivery::pause_delivery(
            self.0,
            claim.schedule.message_id,
            claim.schedule.link_id,
            claim.token.0,
            unconfirmed,
            retry,
        )
        .await
    }
}
impl<C: DerefMut<Target = PgConnection> + Send> CompletionQueries for PgDeliveryTx<C> {
    async fn message_sent(&mut self, link: Uuid, message: Uuid) -> anyhow::Result<Option<bool>> {
        delivery::completion_message_sent(&mut self.0, link, message).await
    }
    async fn complete(&mut self, claim: &DeliveryClaim) -> anyhow::Result<u64> {
        delivery::complete_delivery(
            &mut self.0,
            claim.schedule.message_id,
            claim.schedule.link_id,
            claim.token.0,
        )
        .await
    }
}

impl<C: DerefMut<Target = PgConnection> + Send>
    email_core::scheduled_delivery::identity::MessageIdentityQueries for PgDeliveryTx<C>
{
    async fn imported_message(
        &mut self,
        link_id: Uuid,
        message_id: Uuid,
        provider_id: &str,
    ) -> anyhow::Result<Option<Uuid>> {
        email_db_client::messages::sent_identity::imported_message(
            &mut self.0,
            link_id,
            message_id,
            provider_id,
        )
        .await
    }
    async fn adopt_metadata(
        &mut self,
        link_id: Uuid,
        message_id: Uuid,
        imported_id: Uuid,
    ) -> anyhow::Result<()> {
        email_db_client::messages::sent_identity::adopt_metadata(
            &mut self.0,
            link_id,
            message_id,
            imported_id,
        )
        .await
    }
    async fn adopt_labels(&mut self, message_id: Uuid, imported_id: Uuid) -> anyhow::Result<()> {
        email_db_client::messages::sent_identity::adopt_labels(&mut self.0, message_id, imported_id)
            .await
    }
    async fn adopt_recipients(
        &mut self,
        message_id: Uuid,
        imported_id: Uuid,
    ) -> anyhow::Result<()> {
        email_db_client::messages::sent_identity::adopt_recipients(
            &mut self.0,
            message_id,
            imported_id,
        )
        .await
    }
    async fn adopt_calendar(&mut self, message_id: Uuid, imported_id: Uuid) -> anyhow::Result<()> {
        email_db_client::messages::sent_identity::adopt_calendar(
            &mut self.0,
            message_id,
            imported_id,
        )
        .await
    }
    async fn adopt_replies(&mut self, message_id: Uuid, imported_id: Uuid) -> anyhow::Result<()> {
        email_db_client::messages::sent_identity::adopt_replies(
            &mut self.0,
            message_id,
            imported_id,
        )
        .await
    }
    async fn adopt_client_ids(
        &mut self,
        message_id: Uuid,
        imported_id: Uuid,
    ) -> anyhow::Result<()> {
        email_db_client::messages::sent_identity::adopt_client_ids(
            &mut self.0,
            message_id,
            imported_id,
        )
        .await
    }
    async fn adopt_draft_attachments(
        &mut self,
        message_id: Uuid,
        imported_id: Uuid,
    ) -> anyhow::Result<()> {
        email_db_client::messages::sent_identity::adopt_draft_attachments(
            &mut self.0,
            message_id,
            imported_id,
        )
        .await
    }
    async fn adopt_forwarded_attachments(
        &mut self,
        message_id: Uuid,
        imported_id: Uuid,
    ) -> anyhow::Result<()> {
        email_db_client::messages::sent_identity::adopt_forwarded_attachments(
            &mut self.0,
            message_id,
            imported_id,
        )
        .await
    }
    async fn remove_imported_message(&mut self, imported_id: Uuid) -> anyhow::Result<()> {
        email_db_client::messages::sent_identity::remove_imported_message(&mut self.0, imported_id)
            .await
    }
    async fn duplicate_attachments(
        &mut self,
        message_id: Uuid,
        imported_id: Uuid,
    ) -> anyhow::Result<Vec<(Uuid, Uuid)>> {
        email_db_client::messages::sent_identity::duplicate_attachments(
            &mut self.0,
            message_id,
            imported_id,
        )
        .await
    }
    async fn adopt_attachment_storage(
        &mut self,
        provider_attachment_id: Uuid,
        local_attachment_id: Uuid,
    ) -> anyhow::Result<()> {
        email_db_client::messages::sent_identity::adopt_attachment_storage(
            &mut self.0,
            provider_attachment_id,
            local_attachment_id,
        )
        .await
    }
    async fn adopt_forwarded_references(
        &mut self,
        provider_attachment_id: Uuid,
        local_attachment_id: Uuid,
    ) -> anyhow::Result<()> {
        email_db_client::messages::sent_identity::adopt_forwarded_references(
            &mut self.0,
            provider_attachment_id,
            local_attachment_id,
        )
        .await
    }
    async fn adopt_document_references(
        &mut self,
        provider_attachment_id: Uuid,
        local_attachment_id: Uuid,
    ) -> anyhow::Result<()> {
        email_db_client::messages::sent_identity::adopt_document_references(
            &mut self.0,
            provider_attachment_id,
            local_attachment_id,
        )
        .await
    }
    async fn remove_duplicate_attachment(
        &mut self,
        local_attachment_id: Uuid,
    ) -> anyhow::Result<()> {
        email_db_client::messages::sent_identity::remove_duplicate_attachment(
            &mut self.0,
            local_attachment_id,
        )
        .await
    }
    async fn adopt_attachments(
        &mut self,
        message_id: Uuid,
        imported_id: Uuid,
    ) -> anyhow::Result<()> {
        email_db_client::messages::sent_identity::adopt_attachments(
            &mut self.0,
            message_id,
            imported_id,
        )
        .await
    }
}

impl<C: DerefMut<Target = PgConnection> + Send>
    email_core::scheduled_delivery::identity::ThreadIdentityQueries for PgDeliveryTx<C>
{
    async fn original_thread(&mut self, message_id: Uuid, link_id: Uuid) -> anyhow::Result<Uuid> {
        email_db_client::threads::provider_identity::original_thread(
            &mut self.0,
            message_id,
            link_id,
        )
        .await
    }
    async fn canonical_thread(
        &mut self,
        link_id: Uuid,
        provider_thread_id: &str,
    ) -> anyhow::Result<Option<Uuid>> {
        email_db_client::threads::provider_identity::canonical_thread(
            &mut self.0,
            link_id,
            provider_thread_id,
        )
        .await
    }
    async fn move_message_thread(
        &mut self,
        message_id: Uuid,
        link_id: Uuid,
        canonical: Uuid,
    ) -> anyhow::Result<()> {
        email_db_client::threads::provider_identity::move_message_thread(
            &mut self.0,
            message_id,
            link_id,
            canonical,
        )
        .await
    }
    async fn move_attempt_thread(
        &mut self,
        message_id: Uuid,
        link_id: Uuid,
        canonical: Uuid,
    ) -> anyhow::Result<()> {
        email_db_client::threads::provider_identity::move_attempt_thread(
            &mut self.0,
            message_id,
            link_id,
            canonical,
        )
        .await
    }
    async fn original_thread_empty(&mut self, original: Uuid) -> anyhow::Result<bool> {
        email_db_client::threads::provider_identity::original_thread_empty(&mut self.0, original)
            .await
    }
    async fn redirect_thread_aliases(
        &mut self,
        link_id: Uuid,
        original: Uuid,
        canonical: Uuid,
    ) -> anyhow::Result<()> {
        email_db_client::threads::provider_identity::redirect_thread_aliases(
            &mut self.0,
            link_id,
            original,
            canonical,
        )
        .await
    }
    async fn redirect_original_thread(
        &mut self,
        original: Uuid,
        link_id: Uuid,
        canonical: Uuid,
    ) -> anyhow::Result<()> {
        email_db_client::threads::provider_identity::redirect_original_thread(
            &mut self.0,
            original,
            link_id,
            canonical,
        )
        .await
    }
    async fn metadata(&mut self, thread: Uuid, link: Uuid) -> anyhow::Result<()> {
        email_db_client::threads::update::update_thread_metadata(&mut self.0, thread, link).await
    }
    async fn attachment_flags(&mut self, thread: Uuid) -> anyhow::Result<()> {
        email_db_client::threads::update::sync_thread_attachment_flags(&mut self.0, thread).await
    }
    async fn mark_sent(
        &mut self,
        provider: &str,
        provider_thread: &str,
        link: Uuid,
        message: Uuid,
    ) -> anyhow::Result<()> {
        email_db_client::messages::update::mark_message_as_sent(
            &mut self.0,
            provider,
            provider_thread,
            link,
            message,
        )
        .await
    }
    async fn thread_provider(
        &mut self,
        thread: Uuid,
        link: Uuid,
        provider: &str,
    ) -> anyhow::Result<()> {
        email_db_client::threads::update::update_thread_provider_id(
            &mut self.0,
            thread,
            link,
            provider,
        )
        .await
    }
}

/// Independent retained-deletion transaction.
pub struct PgDeletionTransaction(PgDeliveryTx<Transaction<'static, Postgres>>);
impl DeletionStore for PgDeliveryStore<'_> {
    type Transaction = PgDeletionTransaction;
    async fn begin(&self) -> anyhow::Result<Self::Transaction> {
        Ok(PgDeletionTransaction(PgDeliveryTx(self.0.begin().await?)))
    }
}
impl DeletionTransaction for PgDeletionTransaction {
    type Queries = PgDeliveryTx<Transaction<'static, Postgres>>;
    fn queries(&mut self) -> &mut Self::Queries {
        &mut self.0
    }
    async fn commit(self) -> anyhow::Result<()> {
        Ok(self.0.0.commit().await?)
    }
}
impl<C: DerefMut<Target = PgConnection> + Send> DeletionQueries for PgDeliveryTx<C> {
    async fn delete_message(&mut self, message: Uuid) -> anyhow::Result<bool> {
        delete::delete_db_message(&mut *self.0, message).await
    }
    async fn has_deferred(&mut self, message: Uuid) -> anyhow::Result<bool> {
        delete::has_deferred_deletion(&mut self.0, message).await
    }
    async fn lock_thread(&mut self, thread: Uuid) -> anyhow::Result<()> {
        delete::lock_thread(&mut self.0, thread).await
    }
    async fn metadata(&mut self, thread: Uuid, link: Uuid) -> anyhow::Result<()> {
        email_db_client::threads::update::update_thread_metadata(&mut self.0, thread, link).await
    }
    async fn attachment_flags(&mut self, thread: Uuid) -> anyhow::Result<()> {
        email_db_client::threads::update::sync_thread_attachment_flags(&mut self.0, thread).await
    }
    async fn message(
        &mut self,
        message: Uuid,
        link: Uuid,
    ) -> anyhow::Result<Option<deletion::DeletionMessage>> {
        Ok(delete::deletion_message(&mut self.0, message, link)
            .await?
            .map(|row| deletion::DeletionMessage {
                thread_id: row.thread_id,
                provider_id: row.provider_id,
                draft_generation: row.draft_generation,
                is_draft: row.is_draft,
            }))
    }
    async fn deferred(
        &mut self,
        message: Uuid,
    ) -> anyhow::Result<Option<deletion::DeferredDeletion>> {
        Ok(delete::deferred_deletion(&mut self.0, message)
            .await?
            .map(|row| deletion::DeferredDeletion {
                provider_id: row.provider_id,
                draft_generation: row.draft_generation,
            }))
    }
    async fn remove_deferred(&mut self, message: Uuid) -> anyhow::Result<()> {
        delete::remove_deferred_deletion(&mut self.0, message).await
    }
    async fn active_attempt(&mut self, message: Uuid, link: Uuid) -> anyhow::Result<bool> {
        delete::has_active_attempt(&mut self.0, message, link).await
    }
    async fn recipients(&mut self, message: Uuid) -> anyhow::Result<Vec<String>> {
        delete::deletion_recipients(&mut self.0, message).await
    }
    async fn cleanup_contacts(&mut self, link: Uuid, emails: &[String]) -> anyhow::Result<()> {
        email_db_client::crm_cleanup::candidates::insert_candidates(&mut *self.0, link, emails)
            .await?;
        Ok(())
    }
}

impl<C: DerefMut<Target = PgConnection> + Send> deletion::EmptyThreadQueries for PgDeliveryTx<C> {
    async fn thread_has_messages(&mut self, thread_id: Uuid) -> anyhow::Result<bool> {
        email_db_client::threads::delete::thread_has_messages(&mut self.0, thread_id).await
    }
    async fn delete_empty_thread(&mut self, thread_id: Uuid) -> anyhow::Result<u64> {
        email_db_client::threads::delete::delete_empty_thread(&mut self.0, thread_id).await
    }
}

impl email_core::scheduled::drafts::ScheduledDraftQueries for PgDeliveryStore<'_> {
    type Stored = email_types::db::message::Message;
    async fn scheduled_rows(
        &self,
        link: Uuid,
        offset: u32,
        limit: u32,
    ) -> anyhow::Result<Vec<Self::Stored>> {
        email_db_client::messages::scheduled::get::get_scheduled_db_messages_by_link_id(
            self.0, link, offset, limit,
        )
        .await
    }
    async fn expand_rows(
        &self,
        rows: Vec<Self::Stored>,
    ) -> anyhow::Result<Vec<email_types::service::message::Message>> {
        email_db_client::messages::get::convert_db_messages_to_service_concurrent(self.0, rows)
            .await
    }
}

#[cfg(test)]
mod test;
