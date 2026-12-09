//! Existing backfill clients behind worker-domain capabilities.

#[cfg(test)]
mod test;

mod database_error;
mod effects;
mod imports;
mod lifecycle;
mod repository;
mod transaction;

use crate::outbound::email_api::GmailApi;
use crate::outbound::persistence_error::InboxPersistenceError;
use email_api_client_core::models::{EmailApiError, MessageWithCalendarParts};
use email_core::backfill_jobs::worker::*;
use email_core::mailbox::inbox_sync::ThreadReindexQueue;
use email_types::service::backfill::{
    BackfillPubsubMessage, PopulateCrmContactPayload, PopulateCrmPolicyPayload,
};
use futures::future::BoxFuture;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

pub(crate) type Backfill = BackfillService<
    PgBackfillWorker,
    GmailBackfill,
    BackfillSqs,
    BackfillWorkerEffects,
    BackfillWorkerCrm,
>;

pub(crate) struct PgBackfillWorker {
    pub jobs: super::PgBackfillJobs,
}
pub(crate) struct GmailBackfill(pub GmailApi);
/// Backfill's queue, and the CRM population requests its stored mail makes.
pub(crate) struct BackfillSqs(
    pub sqs_client::SQS,
    pub crate::outbound::crm_population::CrmPopulation,
);
pub(crate) struct BackfillWorkerEffects {
    pub invitation_extractor: crate::composition::workers::EmailInvitationExtractor,
    pub db: sqlx::PgPool,
    pub sqs_client: sqs_client::SQS,
    pub contacts_ingress: std::sync::Arc<crate::composition::ContactsProducer>,
    pub email_api: GmailApi,
    pub redis_client: crate::util::redis::RedisClient,
    pub sfs_client: static_file_service_client::StaticFileServiceClient,
    pub connection_gateway_client: connection_gateway_client::client::ConnectionGatewayClient,
    pub dss_client: document_storage_service_client::DocumentStorageServiceClient,
    pub system_properties_service: std::sync::Arc<
        system_properties_core::service::SystemPropertiesServiceImpl<
            system_properties_outbound::pgpool::PgSystemPropertiesRepository,
        >,
    >,
    pub macro_event_broker: crate::composition::workers::PubSubEventBroker,
}
pub(crate) struct BackfillWorkerCrm(pub crate::composition::workers::CrmServiceType);

impl BackfillGmail for GmailBackfill {
    fn labels(
        &self,
        link: Uuid,
    ) -> BoxFuture<'_, Result<Vec<email_types::service::label::Label>, EmailApiError>> {
        Box::pin(self.0.list_labels(link))
    }
    fn thread_count(&self, link: Uuid) -> BoxFuture<'_, Result<u64, EmailApiError>> {
        Box::pin(self.0.get_thread_count(link))
    }

    fn list_threads<'a>(
        &'a self,
        link: Uuid,
        limit: u32,
        next: Option<&'a str>,
        labels: &'a [&'a str],
    ) -> BoxFuture<'a, Result<email_api_client_core::models::ThreadListPage, EmailApiError>> {
        Box::pin(self.0.list_threads(link, limit, next, labels))
    }
    fn list_messages<'a>(
        &'a self,
        link: Uuid,
        limit: u32,
        labels: &'a [&'a str],
    ) -> BoxFuture<'a, Result<Vec<String>, EmailApiError>> {
        Box::pin(self.0.list_messages(link, limit, labels))
    }
    fn thread<'a>(
        &'a self,
        link: Uuid,
        provider: &'a str,
    ) -> BoxFuture<'a, Result<Vec<MessageWithCalendarParts>, EmailApiError>> {
        Box::pin(self.0.get_thread(link, provider))
    }
    fn message<'a>(
        &'a self,
        link: Uuid,
        provider: &'a str,
    ) -> BoxFuture<'a, Result<Option<MessageWithCalendarParts>, EmailApiError>> {
        Box::pin(self.0.get_message(link, provider))
    }
}

impl ThreadReindexQueue for BackfillSqs {
    type ReindexError = InboxPersistenceError;

    async fn enqueue_thread_reindex(
        &self,
        owner: &MacroUserIdStr<'static>,
        threads: Vec<Uuid>,
    ) -> Result<(), Self::ReindexError> {
        crate::outbound::thread_reindex::enqueue(&self.0, owner, threads)
            .await
            .map_err(Into::into)
    }
}

impl BackfillQueue for BackfillSqs {
    type Err = InboxPersistenceError;
    async fn enqueue(&self, data: BackfillPubsubMessage) -> Result<(), Self::Err> {
        self.0
            .enqueue_email_backfill_message(data)
            .await
            .map_err(Into::into)
    }
    async fn defer(
        &self,
        data: &BackfillPubsubMessage,
        seconds: i32,
        deferrals: u32,
    ) -> Result<(), Self::Err> {
        self.0
            .defer_email_backfill_message(data, seconds, deferrals)
            .await
            .map_err(Into::into)
    }
    async fn request_crm_population(
        &self,
        link_id: Uuid,
        contacts: Vec<PopulateCrmContactPayload>,
    ) -> Result<(), Self::Err> {
        self.1.request(link_id, contacts).await.map_err(Into::into)
    }
    async fn enqueue_crm_policy_page(
        &self,
        page: PopulateCrmPolicyPayload,
    ) -> Result<(), Self::Err> {
        email_core::crm_population::queue_policy_page(&self.1.queue, page)
            .await
            .map_err(Into::into)
    }

    async fn enqueue_crm_contacts(
        &self,
        link_id: Uuid,
        contacts: Vec<PopulateCrmContactPayload>,
    ) -> Result<(), Self::Err> {
        email_core::crm_population::queue_contacts(&self.1.queue, link_id, contacts)
            .await
            .map_err(Into::into)
    }
}
