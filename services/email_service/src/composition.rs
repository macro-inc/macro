//! Shared composition for the HTTP API and background workers.

pub(crate) mod agent_mailboxes;
pub(crate) mod api;
pub mod workers;

use crate::outbound::{
    email_api::{GmailApi, MicrosoftCredentialsClient},
    inbox_health::{PgInboxHealth, ProviderInboxHealth},
};
use feature_flags_outbound::posthog::PostHogFeatureFlags;
use {
    contacts_core::list_writes::ContactListWrites, contacts_core::list_writes::ListWritesGate,
    contacts_core::service::SqsContactsIngress, contacts_outbound::ingress::SqsContactsQueue,
};
use {
    email_core::mailbox::credentials::MailboxCredentials,
    email_core::mailbox::health::InboxHealthService, email_outbound::mailbox_pg::PgMailboxSync,
};
use {
    macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
};

/// The contacts queue every email path publishes through: legacy messages
/// always, list-aware ones only once `contacts-list-writes` is on.
pub type ContactsProducer =
    ListWritesGate<SqsContactsIngress<SqsContactsQueue>, PostHogFeatureFlags>;

/// The contacts producer for `queue_url`. `flags` is `None` without a PostHog
/// key, which leaves list-aware messages off outside a local stack.
pub fn contacts_producer(
    sqs: aws_sdk_sqs::Client,
    queue_url: String,
    environment: macro_env::Environment,
    flags: Option<PostHogFeatureFlags>,
) -> ContactsProducer {
    ListWritesGate {
        inner: SqsContactsIngress {
            queue: SqsContactsQueue::new(sqs, queue_url),
        },
        writes: ContactListWrites::new(environment, flags),
    }
}

pub type InboxLifecycle = email_core::mailbox::lifecycle::InboxLifecycleService<
    PgMailboxSync,
    crate::outbound::inbox_lifecycle::InboxLifecycleClients,
>;
pub fn inbox_lifecycle(
    outlook: email_api_client_outbound::OutlookApiClientRepository,
    db: sqlx::PgPool,
    auth: authentication_service_client::AuthServiceClient,
    queue: sqs_client::SQS,
    gateway: connection_gateway_client::client::ConnectionGatewayClient,
) -> InboxLifecycle {
    email_core::mailbox::lifecycle::InboxLifecycleService::new(
        PgMailboxSync::new(db),
        crate::outbound::inbox_lifecycle::InboxLifecycleClients {
            outlook,
            auth,
            queue,
            gateway,
        },
    )
}

pub type MicrosoftTokens = MailboxCredentials<PgMailboxSync, MicrosoftCredentialsClient>;
pub type InboxHealth = InboxHealthService<
    PgInboxHealth,
    ProviderInboxHealth<
        MicrosoftTokens,
        MacroEventBrokerService<
            KafkaEventPublisher,
            macro_event_broker_outbound::spawner::TrackedSpawner,
        >,
        ContactsProducer,
    >,
>;

pub fn inbox_health(
    db: sqlx::PgPool,
    gmail: GmailApi,
    auth: authentication_service_client::AuthServiceClient,
    redis: crate::util::redis::RedisClient,
    queue: sqs_client::SQS,
    broker: MacroEventBrokerService<
        KafkaEventPublisher,
        macro_event_broker_outbound::spawner::TrackedSpawner,
    >,
    contacts: std::sync::Arc<ContactsProducer>,
) -> InboxHealth {
    InboxHealthService::new(
        PgInboxHealth {
            db: db.clone(),
            redis,
            queue: queue.clone(),
        },
        ProviderInboxHealth {
            gmail,
            outlook: MicrosoftTokens::new(
                PgMailboxSync::new(db.clone()),
                MicrosoftCredentialsClient(auth),
            ),
            db,
            queue,
            broker,
            contacts,
        },
    )
}

pub type DraftReplies = email_core::draft_reply::DraftReplyService<
    email_outbound::draft_reply_pg::DraftReplyPg,
    crate::outbound::draft_reply::HarnessReplyWriter,
    std::sync::Arc<crate::api::context::EmailSvc>,
    crate::outbound::draft_reply::FlagDraftReplyRollout,
>;

pub type ReadReceipts = email_core::read_receipts::ReadReceiptService<
    email_outbound::read_receipts_pg::ReadReceiptPgRepository,
>;

/// Pixels point at this service's public URL, which serves `/opens/{token}`.
pub fn read_receipts(
    db: sqlx::PgPool,
    environment: macro_env::Environment,
) -> anyhow::Result<ReadReceipts> {
    let base = service_urls::EmailServiceUrl::new_for_environment(environment)?;
    Ok(email_core::read_receipts::ReadReceiptService::new(
        email_outbound::read_receipts_pg::ReadReceiptPgRepository(db),
        email_core::read_receipts::PixelUrlPrefix::new(base.as_str()),
    ))
}
