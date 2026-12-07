//! Shared composition for the HTTP API and background workers.

pub(crate) mod agent_mailboxes;
pub(crate) mod api;
pub mod imap;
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

pub use imap::{imap_engine, imap_provider_hints};

/// The IMAP gateway over this process's engine, for interactive work; workers
/// derive their background classes with `with_operation_class`.
pub fn imap_gateway(
    engine: std::sync::Arc<imap_engine_core::service::Engine>,
    db: sqlx::PgPool,
) -> crate::outbound::email_api::imap::ImapMailboxGateway {
    crate::outbound::email_api::imap::ImapMailboxGateway {
        engine,
        class: imap_engine_core::models::OperationClass::Interactive,
        health: PgMailboxSync::new(db, email_core::models::UserProvider::Imap),
    }
}

/// Construct the shared flag loader; a missing project key fails the rollout closed.
pub fn imap_enrollment(
    config: &crate::config::Config,
) -> anyhow::Result<crate::outbound::imap_connection::ImapEnrollment> {
    Ok(crate::outbound::imap_connection::ImapEnrollment(
        crate::outlook_flags::posthog(config)?,
    ))
}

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
    imap: std::sync::Arc<dyn imap_engine_core::inbound_ports::ImapAccounts>,
    outlook: email_api_client_outbound::OutlookApiClientRepository,
    db: sqlx::PgPool,
    auth: authentication_service_client::AuthServiceClient,
    queue: sqs_client::SQS,
    gateway: connection_gateway_client::client::ConnectionGatewayClient,
) -> InboxLifecycle {
    email_core::mailbox::lifecycle::InboxLifecycleService::new(
        PgMailboxSync::new(db, email_core::models::UserProvider::Outlook),
        crate::outbound::inbox_lifecycle::InboxLifecycleClients {
            imap,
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
    repository: PgInboxHealth,
    imap: crate::outbound::email_api::imap::ImapMailboxGateway,
    gmail: GmailApi,
    auth: authentication_service_client::AuthServiceClient,
    broker: MacroEventBrokerService<
        KafkaEventPublisher,
        macro_event_broker_outbound::spawner::TrackedSpawner,
    >,
    contacts: std::sync::Arc<ContactsProducer>,
) -> InboxHealth {
    let db = repository.db.clone();
    let queue = repository.queue.clone();
    InboxHealthService::new(
        repository,
        ProviderInboxHealth {
            imap,
            gmail,
            outlook: MicrosoftTokens::new(
                PgMailboxSync::new(db.clone(), email_core::models::UserProvider::Outlook),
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

/// Compose label publication once for the API or its durable refresh worker.
pub(crate) fn label_rename(
    db: sqlx::PgPool,
    gmail: GmailApi,
    queue: sqs_client::SQS,
) -> crate::outbound::label_rename::RenameLabels {
    let repository = crate::outbound::label_rename::PgLabelRenameAccess {
        mailbox: PgMailboxSync::new(db.clone(), email_core::models::UserProvider::Gmail),
        db,
    };
    email_core::mailbox::label_rename::LabelRenameService {
        access: repository.clone(),
        repository,
        gateway: crate::outbound::label_rename::GmailLabelRename(gmail),
        queue: crate::outbound::inbox_lifecycle::inbox_sync::InboxSyncSqs(queue),
    }
}
