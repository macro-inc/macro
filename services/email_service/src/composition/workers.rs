//! Concrete service types and constructors shared by worker composition.

use crm_core::service::CrmServiceImpl;
use crm_outbound::companies_repo::CompaniesRepositoryImpl;
use crm_outbound::unfurl_resolver::UnfurlCompanyMetadataResolver;
use notification_core::service::SqsNotificationIngress;
use notification_outbound::queue::SqsQueue;
use {
    macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
};

/// The event broker used by pubsub workers, with publish tasks tracked for graceful shutdown.
pub type PubSubEventBroker = MacroEventBrokerService<
    KafkaEventPublisher,
    macro_event_broker_outbound::spawner::TrackedSpawner,
>;

/// The concrete notification ingress service type.
pub type NotificationIngressType = SqsNotificationIngress<SqsQueue>;

/// CRM company metadata resolved from the company's public homepage.
pub type CrmMetadataResolver = UnfurlCompanyMetadataResolver<
    unfurl_core::service::UnfurlServiceImpl<unfurl_outbound::ReqwestUnfurlFetcher>,
>;

/// The concrete CRM service type, backed by Postgres and the
/// homepage-backed [`CrmMetadataResolver`]. The resolver is consulted only
/// on `crm_domain_directory` misses and for pending entries, so it isn't
/// requested separately by worker effects.
pub type CrmServiceType = CrmServiceImpl<CompaniesRepositoryImpl, CrmMetadataResolver>;

/// Invitation extraction composed with PostgreSQL and the existing Gmail adapter.
pub type EmailInvitationExtractor = email_core::invitation_extraction::InvitationExtractionService<
    email_outbound::invitation_pg::InvitationPgRepository,
    crate::outbound::invitation_extraction::InvitationProvider,
>;

/// Compose invitation snapshot persistence and provider reads at worker startup.
pub fn invitation_extractor(
    db: sqlx::PgPool,
    provider: crate::outbound::email_api::GmailApi,
) -> EmailInvitationExtractor {
    email_core::invitation_extraction::InvitationExtractionService {
        repository: email_outbound::invitation_pg::InvitationPgRepository(db),
        provider: crate::outbound::invitation_extraction::InvitationProvider(provider),
    }
}

/// Scheduled delivery composed with its persistence and provider capabilities.
pub type ScheduledDelivery = email_core::scheduled_delivery::ScheduledDeliveryService<
    crate::outbound::scheduled_delivery::ScheduledDeliveryAdapter,
>;

/// Poll durable Gmail label refreshes without waiting for mailbox history.
pub async fn run_label_refresh(
    db: sqlx::PgPool,
    gmail: crate::outbound::email_api::GmailApi,
    queue: sqs_client::SQS,
    cancellation: tokio_util::sync::CancellationToken,
) {
    crate::mailbox_sync_worker::run_label_refresh(
        super::label_rename(db, gmail, queue),
        cancellation,
    )
    .await;
}
