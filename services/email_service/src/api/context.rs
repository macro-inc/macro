pub(crate) use super::email::init::InitFailureObserver;
use crate::calendar_request_gate::RedisCalendarRequestGate;
use crate::calendar_tokens::CalendarTokenProviderAdapter;
use axum::extract::FromRef;
use {
    calendar_events_core::mutations::CalendarMutationServiceImpl,
    calendar_events_core::service::CalendarService,
    calendar_events_outbound::google::GoogleCalendarClient,
    calendar_events_outbound::pg::PgCalendarRepository,
};
use {
    email_core::service::EmailServiceImpl, email_inbound::axum::axum_impls::GmailTokenState,
    email_inbound::axum::get_thread_router::EmailThreadRouterState,
    email_inbound::axum::previews_router::EmailRouterState, email_outbound::EmailPgRepo,
    email_outbound::GmailTokenProviderImpl,
};

use crate::config::Config;
use crate::outbound::mailbox_init::{MicrosoftGrantSource, PgMailboxInitialization};
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_management_core::service::EntityAccessManagementServiceImpl;
use entity_access_outbound::PgAccessRepository;
use macro_auth::InternalApiKey;
use std::sync::Arc;
use {
    frecency_core::services::FrecencyQueryServiceImpl,
    frecency_outbound::postgres::FrecencyPgStorage,
};
use {
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::MacroAuthJwtValidator,
};
use {
    macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
};

pub(crate) type AuthorizationService = MacroAuthorizationServiceImpl<MacroAuthJwtValidator>;
pub(crate) type CalendarGrantService = CalendarService<PgCalendarRepository>;
pub(crate) type CalendarMutationSvc = CalendarMutationServiceImpl<
    PgCalendarRepository,
    calendar_events_core::providers::CalendarProviders<
        GoogleCalendarClient<RedisCalendarRequestGate>,
        email_api_client_outbound::OutlookApiClientRepository,
    >,
    CalendarTokenProviderAdapter,
    EmailEventBroker,
    calendar_events_outbound::gateway_refresh::GatewayCalendarRefresh,
>;
pub(crate) type EmailEntityAccessService = EntityAccessServiceImpl<PgAccessRepository>;
pub(crate) type EmailEntityAccessManagementService =
    EntityAccessManagementServiceImpl<entity_access_management_outbound::PgRepository>;
pub(crate) type EmailEventBroker = MacroEventBrokerService<
    KafkaEventPublisher,
    macro_event_broker_outbound::spawner::TrackedSpawner,
>;
pub(crate) type MailboxInitializer =
    email_core::mailbox::initialization::MailboxInitializationService<
        PgMailboxInitialization,
        MicrosoftGrantSource,
    >;
pub(crate) type ImapConnectionSvc = email_core::mailbox::imap_connection::ImapConnectionService<
    crate::outbound::imap_connection::PgImapConnections,
    crate::outbound::imap_connection::ImapConnectionClient,
    crate::outbound::imap_connection::ImapEnrollment,
>;

pub(crate) type EmailSvc = EmailServiceImpl<
    EmailPgRepo,
    FrecencyQueryServiceImpl<FrecencyPgStorage>,
    email_outbound::sqs_enqueuer::SqsEmailEnqueuer,
    crm_core::service::CrmServiceImpl<
        crm_outbound::companies_repo::CompaniesRepositoryImpl,
        crm_outbound::no_op_resolver::NoOpCompanyMetadataResolver,
    >,
    EmailEntityAccessManagementService,
    EmailEventBroker,
>;

pub(crate) type EventForwardSender = email_core::service::attachments::StagedAttachmentSender<
    EmailSvc,
    EmailPgRepo,
    crate::outbound::draft_attachment_storage::DraftAttachmentS3,
>;

pub(crate) type DraftAttachmentSvc = email_core::draft_attachments::DraftAttachmentService<
    EmailPgRepo,
    crate::outbound::draft_attachment_storage::DraftAttachmentS3,
    EmailEntityAccessService,
>;

pub(crate) type MicrosoftTokens = email_core::mailbox::credentials::MailboxCredentials<
    email_outbound::mailbox_pg::PgMailboxSync,
    crate::outbound::email_api::MicrosoftCredentialsClient,
>;

pub(crate) type OutlookApi = email_api_client_core::service::mailbox::MailboxApiService<
    email_api_client_outbound::OutlookApiClientRepository,
    MicrosoftTokens,
    email_api_client_core::ports::AlwaysAllowRateLimiter,
>;
pub(crate) type AttachmentReadSvc = email_core::attachment_access::AttachmentReadService<
    EmailPgRepo,
    crate::outbound::attachment_access::ProviderAttachmentBytes<
        crate::outbound::email_api::ProviderMailboxGateway<
            email_api_client_outbound::OutlookApiClientRepository,
            MicrosoftTokens,
            email_api_client_core::ports::AlwaysAllowRateLimiter,
        >,
    >,
    crate::outbound::attachment_access::MailAttachmentFiles,
    EmailEntityAccessService,
>;

pub(crate) type MessageSourceSvc = email_core::message_source::MessageSourceService<
    EmailPgRepo,
    crate::outbound::message_source::ProviderMessageSource<
        email_api_client_outbound::OutlookApiClientRepository,
        MicrosoftTokens,
        email_api_client_core::ports::AlwaysAllowRateLimiter,
    >,
    EmailEntityAccessService,
>;

pub(crate) type RecentInboxSvc = email_core::recent_inbox::RecentInboxService<
    crate::outbound::recent_inbox::PgRecentInboxes,
    crate::outbound::recent_inbox::ProviderRecentInbox<
        email_api_client_outbound::OutlookApiClientRepository,
        MicrosoftTokens,
        email_api_client_core::ports::AlwaysAllowRateLimiter,
    >,
>;

pub(crate) type CalendarDisconnectSvc =
    email_core::mailbox::calendar_disconnect::CalendarDisconnectService<
        crate::outbound::inbox_catalog::PgInboxCatalog,
        crate::outbound::calendar_disconnect::CalendarDisconnect<CalendarMutationSvc>,
    >;
pub(crate) type ContactListSvc = email_core::mailbox::contacts::list::ContactListService<
    crate::outbound::inbox_catalog::PgInboxCatalog,
    crate::outbound::inbox_contacts::PgInboxContacts,
>;
pub(crate) type ScheduledDraftSvc = email_core::scheduled::drafts::ScheduledDraftService<
    crate::outbound::scheduled_drafts::PgScheduledDrafts,
>;
pub(crate) type SignatureSettingsSvc = email_core::signature_settings::SignatureSettingsService<
    crate::outbound::signature_settings::PgSignatureSettings,
    crate::outbound::signature_settings::SignatureImageRehoster,
    crate::outbound::signature_settings::GmailSignatures,
>;

pub(crate) type BackfillJobSvc = email_core::backfill_jobs::BackfillJobService<
    crate::outbound::backfill_jobs::PgBackfillJobs,
    crate::outbound::backfill_jobs::BackfillInitializationQueue,
>;

pub(crate) type InitialConnectionBackfill =
    crate::outbound::inbox_connection::InitialConnectionBackfill<
        crate::outbound::backfill_jobs::PgBackfillJobs,
        crate::outbound::backfill_jobs::BackfillInitializationQueue,
        crate::outbound::inbox_connection::ConnectionHistory,
        crate::outbound::inbox_connection::ConnectionEvents<EmailEventBroker>,
    >;
pub(crate) type InboxConnectionSvc = email_core::mailbox::connection::InboxConnectionService<
    crate::outbound::inbox_connection::PgConnectionLinks<EmailPgRepo>,
    crate::outbound::inbox_connection::PgConnectionTransactions,
    crate::outbound::inbox_connection::GoogleConnectionProvider,
    crate::outbound::inbox_connection::GoogleConnectionGrants<PgCalendarRepository>,
    MailboxInitializer,
    InitialConnectionBackfill,
    crate::outbound::inbox_connection::LoginEmailIdentity,
    InitFailureObserver,
>;

pub(crate) type GmailPushAuth = email_core::mailbox::gmail_push::GooglePushAuthentication<
    crate::outbound::gmail_push::GooglePushKeyCache,
    crate::outbound::gmail_push::GooglePushKeySource,
    crate::outbound::gmail_push::GooglePushTokenVerifier,
>;
pub(crate) type GmailPushSvc = email_core::mailbox::gmail_push::GmailPushService<
    GmailPushAuth,
    crate::outbound::gmail_push::PgPushInboxes,
    crate::outbound::gmail_push::GmailPushNotifications,
>;
pub(crate) type UserInboxDeletionSvc = email_core::mailbox::lifecycle::InboxLifecycleService<
    crate::outbound::user_deletion::PgDeletedUserInboxes,
    crate::outbound::user_deletion::DeletedUserNotifications,
>;

pub(crate) type InvitationSvc = email_core::invitations::InvitationService<
    email_outbound::invitation_pg::InvitationPgRepository,
    calendar_events_core::invitations::CalendarInvitationResolver<PgCalendarRepository>,
    CalendarMutationSvc,
>;

#[derive(Clone, FromRef)]
pub(crate) struct ApiContext {
    pub imap_connections: Arc<ImapConnectionSvc>,
    pub gmail_push: Arc<GmailPushSvc>,
    pub agent_mailboxes: Arc<crate::composition::agent_mailboxes::AgentMailboxSvc>,
    /// Snapshots of agent mail for channel cards.
    pub agent_mail_snapshots: Arc<crate::composition::agent_mailboxes::MailSnapshotsSvc>,
    /// The operator's `mail` commands.
    pub agent_mail_admin: Arc<crate::composition::agent_mailboxes::MailAdminSvc>,
    /// Mail arriving in agent mailboxes, from the provider's webhook.
    pub agent_mail_arrivals: Arc<crate::composition::agent_mailboxes::MailArrivalsSvc>,
    /// The provider webhook's signing secret.
    pub deadsimple_webhook_secret: agent_mailbox_inbound::webhook::WebhookSecret,
    pub user_inbox_deletion: Arc<UserInboxDeletionSvc>,
    pub inbox_connection: Arc<InboxConnectionSvc>,
    pub backfill_jobs: Arc<BackfillJobSvc>,
    pub calendar_disconnect: Arc<CalendarDisconnectSvc>,
    pub contacts: Arc<ContactListSvc>,
    pub scheduled_drafts: Arc<ScheduledDraftSvc>,
    pub signature_settings: Arc<SignatureSettingsSvc>,
    pub mailbox_notifications: Arc<
        email_core::mailbox::watches::MailboxWatchNotifications<
            email_outbound::mailbox_pg::PgMailboxSync,
        >,
    >,

    pub mailbox_settings: Arc<
        email_core::mailbox::settings::MailboxSettingsService<
            email_outbound::mailbox_pg::PgMailboxSync,
            crate::outbound::mailbox_settings::ProviderMailboxSettings<
                email_api_client_outbound::OutlookApiClientRepository,
                MicrosoftTokens,
                email_api_client_core::ports::AlwaysAllowRateLimiter,
            >,
        >,
    >,
    pub label_rename: Arc<crate::outbound::label_rename::RenameLabels>,

    pub inbox_lifecycle: Arc<crate::composition::InboxLifecycle>,
    pub inbox_catalog: Arc<
        email_core::mailbox::catalog::InboxCatalogService<
            crate::outbound::inbox_catalog::PgInboxCatalog,
        >,
    >,
    pub inbox_health: Arc<crate::composition::InboxHealth>,
    pub attachment_reads: Arc<AttachmentReadSvc>,
    pub message_sources: Arc<MessageSourceSvc>,
    pub message_labels: Arc<
        email_core::message_labels::MessageLabelService<
            crate::outbound::message_labels::PgMessageLabels<email_outbound::EmailPgRepo>,
            email_outbound::sqs_enqueuer::SqsEmailEnqueuer,
            EmailEventBroker,
        >,
    >,
    pub message_reads: Arc<
        email_core::message_reads::MessageReadService<
            crate::outbound::message_reads::PgMessageReads,
        >,
    >,
    /// Reads the top of a user's inboxes straight from the providers.
    pub recent_inbox: Arc<RecentInboxSvc>,
    pub draft_attachments: Arc<DraftAttachmentSvc>,
    pub event_forward_sender: Arc<EventForwardSender>,
    pub draft_transfers: Arc<
        email_core::draft_transfer::DraftTransferService<
            EmailPgRepo,
            crate::outbound::draft_attachment_storage::DraftAttachmentS3,
        >,
    >,
    pub mailbox_initializer: Arc<MailboxInitializer>,
    pub read_receipts: crate::composition::ReadReceipts,
    pub draft_replies: Arc<crate::composition::DraftReplies>,
    pub invitations: Arc<InvitationSvc>,
    pub correlation: agent_correlation_inbound::CorrelationState,
    pub authorization_state: MacroAuthorizationState<AuthorizationService>,
    pub config: Arc<Config>,
    pub internal_api_key: InternalApiKey,
    pub email_service: EmailRouterState<EmailSvc>,
    pub entity_access_service: Arc<EmailEntityAccessService>,
    pub email_thread_state:
        EmailThreadRouterState<EmailSvc, EmailEntityAccessService, AuthorizationService>,
    pub gmail_token_state: GmailTokenState<GmailTokenProviderImpl>,
    pub calendar_service: Arc<CalendarGrantService>,
}

impl ApiContext {
    /// The agent mailbox routes' state: its service and request authorization.
    pub(crate) fn agent_mailbox_router_state(
        &self,
    ) -> agent_mailbox_inbound::axum_router::AgentMailboxRouterState<
        crate::composition::agent_mailboxes::AgentMailboxSvc,
        AuthorizationService,
    > {
        agent_mailbox_inbound::axum_router::AgentMailboxRouterState {
            service: self.agent_mailboxes.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }

    /// The agent mail snapshot routes' state.
    pub(crate) fn agent_mail_snapshot_router_state(
        &self,
    ) -> agent_mailbox_inbound::axum_router::MailSnapshotRouterState<
        crate::composition::agent_mailboxes::MailSnapshotsSvc,
        AuthorizationService,
    > {
        agent_mailbox_inbound::axum_router::MailSnapshotRouterState {
            snapshots: self.agent_mail_snapshots.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }

    /// The operator mail route's state: the mail admin and request
    /// authorization.
    pub(crate) fn mail_admin_router_state(
        &self,
    ) -> agent_mailbox_inbound::admin_router::MailAdminRouterState<
        Arc<crate::composition::agent_mailboxes::AgentMailboxSvc>,
        agent_mailbox_outbound::deadsimple::DeadSimple,
        AuthorizationService,
    > {
        agent_mailbox_inbound::admin_router::MailAdminRouterState {
            admin: self.agent_mail_admin.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }

    /// The provider webhook's state: the arrivals service and its secret.
    pub(crate) fn agent_mail_webhook_state(
        &self,
    ) -> agent_mailbox_inbound::webhook::WebhookState<
        crate::composition::agent_mailboxes::MailArrivalsSvc,
    > {
        agent_mailbox_inbound::webhook::WebhookState::new(
            self.agent_mail_arrivals.clone(),
            self.deadsimple_webhook_secret.clone(),
        )
    }
}
