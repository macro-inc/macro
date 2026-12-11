//! Existing inbox-sync persistence, provider and queue calls behind domain ports.

mod import_effects;
mod import_repository;
#[cfg(test)]
mod integration_test;
mod notifications;
#[cfg(test)]
mod pending_labels;
mod repository;
mod transaction;

use crate::outbound::email_api::GmailApi;
use crate::outbound::message_labels::gmail_ops::PgGmailOps;
use crate::outbound::persistence_error::InboxPersistenceError;
use email_api_client_core::models::EmailApiError;
use email_core::mailbox::inbox_sync::*;
use email_types::api::refresh::RefreshEmailEvent;
use email_types::gmail::inbox_sync::InboxSyncPubsubMessage;
use email_types::service::link::Link;
use futures::future::BoxFuture;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;
use {
    macro_event_broker_core::EventBrokerError, macro_event_broker_core::MacroEvent,
    macro_event_broker_core::MacroEventBroker,
};

pub(crate) type InboxSync =
    InboxSyncService<PgGmailOps, PgInboxSync, GmailInboxSync, InboxSyncSqs, InboxSyncEffects>;

#[derive(Clone)]
pub(crate) struct PgInboxSync(pub PgPool);
#[derive(Clone)]
pub(crate) struct GmailInboxSync(pub GmailApi);
#[derive(Clone)]
/// Inbox sync's queues, and the CRM population requests its stored mail makes.
pub(crate) struct InboxSyncSqs(
    pub sqs_client::SQS,
    pub crate::outbound::crm_population::CrmPopulation,
);
#[derive(Clone)]
pub(crate) struct InboxSyncEffects {
    pub gmail_history: email_core::mailbox::gmail_history::GmailHistoryService<
        email_outbound::mailbox_pg::PgMailboxSync,
    >,
    pub invitation_extractor: crate::composition::workers::EmailInvitationExtractor,
    pub db: PgPool,
    pub contacts_ingress: std::sync::Arc<crate::composition::ContactsProducer>,
    pub email_api: GmailApi,
    pub notification_ingress_service:
        std::sync::Arc<crate::composition::workers::NotificationIngressType>,
    pub sfs_client: static_file_service_client::StaticFileServiceClient,
    pub connection_gateway_client: connection_gateway_client::client::ConnectionGatewayClient,
    pub dss_client: document_storage_service_client::DocumentStorageServiceClient,
    pub system_properties_service: std::sync::Arc<
        system_properties_core::service::SystemPropertiesServiceImpl<
            system_properties_outbound::pgpool::PgSystemPropertiesRepository,
        >,
    >,
    pub macro_event_broker: crate::composition::workers::PubSubEventBroker,
    pub redis: crate::util::redis::RedisClient,
}

impl InboxSyncGmail for GmailInboxSync {
    fn message_labels<'a>(
        &'a self,
        link_id: Uuid,
        provider_id: &'a str,
    ) -> BoxFuture<'a, Result<Option<Vec<String>>, EmailApiError>> {
        Box::pin(self.0.get_message_label_ids(link_id, provider_id))
    }
}

impl ThreadReindexQueue for InboxSyncSqs {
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

impl InboxSyncQueue for InboxSyncSqs {
    type Err = InboxPersistenceError;

    async fn enqueue(&self, message: InboxSyncPubsubMessage) -> Result<(), Self::Err> {
        self.0
            .enqueue_gmail_inbox_sync_notification(message)
            .await
            .map_err(Into::into)
    }

    async fn enqueue_backfill(
        &self,
        message: email_types::service::backfill::BackfillPubsubMessage,
    ) -> Result<(), Self::Err> {
        self.0
            .enqueue_email_backfill_message(message)
            .await
            .map_err(Into::into)
    }

    async fn enqueue_retry(&self, message: InboxSyncPubsubMessage) -> Result<(), Self::Err> {
        self.0
            .enqueue_gmail_retry_inbox_sync_notification(message)
            .await
            .map_err(Into::into)
    }

    async fn request_crm_population(
        &self,
        link_id: Uuid,
        contacts: Vec<email_types::service::backfill::PopulateCrmContactPayload>,
    ) -> Result<(), Self::Err> {
        self.1.request(link_id, contacts).await.map_err(Into::into)
    }
}

impl MacroEventBroker for InboxSyncEffects {
    fn send_event<E: MacroEvent + ?Sized>(
        &self,
        event: &E,
    ) -> Result<tokio::task::JoinHandle<Result<(), EventBrokerError>>, EventBrokerError> {
        self.macro_event_broker.send_event(event)
    }
}

impl InboxSyncRefresher for InboxSyncEffects {
    async fn refresh(&self, owner: &str, event: InboxSyncRefresh) {
        let event = match event {
            InboxSyncRefresh::UpsertMessage(link_id) => {
                RefreshEmailEvent::UpsertMessage { link_id }
            }
            InboxSyncRefresh::DeleteMessage(link_id) => {
                RefreshEmailEvent::DeleteMessage { link_id }
            }
            InboxSyncRefresh::UpdateLabels(link_id) => RefreshEmailEvent::UpdateLabels { link_id },
            InboxSyncRefresh::LabelCatalog(link_id) => RefreshEmailEvent::LabelCatalogUpdated {
                link_id,
                traceparent: email_core::trace_context::current(),
            },
        };
        crate::pubsub::util::cg_refresh_email(&self.connection_gateway_client, owner, event).await;
    }
}

impl InboxSyncImportGmail for GmailInboxSync {
    fn catalog(
        &self,
        link: Uuid,
    ) -> BoxFuture<'_, Result<Vec<email_types::service::label::Label>, EmailApiError>> {
        Box::pin(self.0.list_labels(link))
    }
    fn changes<'a>(
        &'a self,
        link: Uuid,
        cursor: &'a email_api_client_core::models::SyncCursor,
    ) -> BoxFuture<'a, Result<email_api_client_core::models::ChangeBatch, EmailApiError>> {
        Box::pin(self.0.list_changes(link, cursor))
    }
    fn message<'a>(
        &'a self,
        link: Uuid,
        provider: &'a str,
    ) -> BoxFuture<
        'a,
        Result<Option<email_api_client_core::models::MessageWithCalendarParts>, EmailApiError>,
    > {
        Box::pin(self.0.get_message(link, provider))
    }
    fn thread<'a>(
        &'a self,
        link: Uuid,
        provider: &'a str,
    ) -> BoxFuture<
        'a,
        Result<Vec<email_api_client_core::models::MessageWithCalendarParts>, EmailApiError>,
    > {
        Box::pin(self.0.get_thread(link, provider))
    }
}
