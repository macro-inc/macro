pub(crate) use super::email::init::InitFailureObserver;
use crate::calendar_request_gate::RedisCalendarRequestGate;
use crate::calendar_tokens::CalendarTokenProviderAdapter;
use axum::extract::FromRef;
use calendar_events::{
    domain::{mutations::CalendarMutationServiceImpl, service::CalendarService},
    outbound::{google::GoogleCalendarClient, pg::PgCalendarRepository},
};
use email::{
    domain::service::EmailServiceImpl,
    inbound::axum::{
        axum_impls::GmailTokenState, get_thread_router::EmailThreadRouterState,
        previews_router::EmailRouterState,
    },
    outbound::{EmailPgRepo, GmailTokenProviderImpl},
};

use crate::config::Config;
use crate::outbound::mailbox_init::{MicrosoftGrantSource, PgMailboxInitialization};
use entity_access::{domain::service::EntityAccessServiceImpl, outbound::PgAccessRepository};
use entity_access_management::domain::service::EntityAccessManagementServiceImpl;
use frecency::{domain::services::FrecencyQueryServiceImpl, outbound::postgres::FrecencyPgStorage};
use macro_auth::InternalApiKey;
use macro_authorization::{
    MacroAuthJwtValidator, MacroAuthorizationServiceImpl, MacroAuthorizationState,
};
use macro_event_broker::{KafkaEventPublisher, MacroEventBrokerService};
use std::sync::Arc;
use tokio_util::task::TaskTracker;

pub(crate) type AuthorizationService = MacroAuthorizationServiceImpl<MacroAuthJwtValidator>;
pub(crate) type CalendarGrantService = CalendarService<PgCalendarRepository>;
pub(crate) type CalendarMutationSvc = CalendarMutationServiceImpl<
    PgCalendarRepository,
    calendar_events::domain::providers::CalendarProviders<
        GoogleCalendarClient<RedisCalendarRequestGate>,
        email_api_client::OutlookApiClientRepository,
    >,
    CalendarTokenProviderAdapter,
    EmailEventBroker,
    calendar_events::outbound::gateway_refresh::GatewayCalendarRefresh,
>;
pub(crate) type EmailEntityAccessService = EntityAccessServiceImpl<PgAccessRepository>;
pub(crate) type EmailEntityAccessManagementService =
    EntityAccessManagementServiceImpl<entity_access_management::outbound::PgRepository>;
pub(crate) type EmailEventBroker = MacroEventBrokerService<KafkaEventPublisher, TaskTracker>;
pub(crate) type MailboxInitializer =
    email::domain::mailbox::initialization::MailboxInitializationService<
        PgMailboxInitialization,
        MicrosoftGrantSource,
    >;
pub(crate) type ImapConnectionSvc = email::domain::mailbox::imap_connection::ImapConnectionService<
    crate::outbound::imap_connection::PgImapConnections,
    crate::outbound::imap_connection::ImapConnectionClient,
    crate::outbound::imap_connection::ImapEnrollment,
>;

pub(crate) type EmailSvc = EmailServiceImpl<
    EmailPgRepo,
    FrecencyQueryServiceImpl<FrecencyPgStorage>,
    sqs_client::SQS,
    crm::domain::service::CrmServiceImpl<
        crm::outbound::companies_repo::CompaniesRepositoryImpl,
        crm::outbound::no_op_resolver::NoOpCompanyMetadataResolver,
    >,
    EmailEntityAccessManagementService,
    EmailEventBroker,
>;

pub(crate) type EventForwardSender = email::domain::service::attachments::StagedAttachmentSender<
    EmailSvc,
    EmailPgRepo,
    crate::outbound::draft_attachment_storage::DraftAttachmentS3,
>;

pub(crate) type DraftAttachmentSvc = email::domain::draft_attachments::DraftAttachmentService<
    EmailPgRepo,
    crate::outbound::draft_attachment_storage::DraftAttachmentS3,
    EmailEntityAccessService,
>;

pub(crate) type MicrosoftTokens = email::domain::mailbox::credentials::MailboxCredentials<
    email::outbound::mailbox_pg::PgMailboxSync,
    crate::outbound::email_api::MicrosoftCredentialsClient,
>;

pub(crate) type OutlookApi = email_api_client::domain::service::mailbox::MailboxApiService<
    email_api_client::OutlookApiClientRepository,
    MicrosoftTokens,
    email_api_client::domain::ports::AlwaysAllowRateLimiter,
>;
pub(crate) type AttachmentReadSvc = email::domain::attachment_access::AttachmentReadService<
    EmailPgRepo,
    crate::outbound::attachment_access::ProviderAttachmentBytes<
        crate::outbound::email_api::ProviderMailboxGateway<
            email_api_client::OutlookApiClientRepository,
            MicrosoftTokens,
            email_api_client::domain::ports::AlwaysAllowRateLimiter,
        >,
    >,
    crate::outbound::attachment_access::MailAttachmentFiles,
    EmailEntityAccessService,
>;

pub(crate) type MessageSourceSvc = email::domain::message_source::MessageSourceService<
    EmailPgRepo,
    crate::outbound::message_source::ProviderMessageSource<
        email_api_client::OutlookApiClientRepository,
        MicrosoftTokens,
        email_api_client::domain::ports::AlwaysAllowRateLimiter,
    >,
    EmailEntityAccessService,
>;

pub(crate) type RecentInboxSvc = email::domain::recent_inbox::RecentInboxService<
    crate::outbound::recent_inbox::PgRecentInboxes,
    crate::outbound::recent_inbox::ProviderRecentInbox<
        email_api_client::OutlookApiClientRepository,
        MicrosoftTokens,
        email_api_client::domain::ports::AlwaysAllowRateLimiter,
    >,
>;

pub(crate) type CalendarDisconnectSvc =
    email::domain::mailbox::calendar_disconnect::CalendarDisconnectService<
        crate::outbound::inbox_catalog::PgInboxCatalog,
        crate::outbound::calendar_disconnect::CalendarDisconnect<CalendarMutationSvc>,
    >;
pub(crate) type ContactListSvc = email::domain::mailbox::contacts::list::ContactListService<
    crate::outbound::inbox_catalog::PgInboxCatalog,
    crate::outbound::inbox_contacts::PgInboxContacts,
>;
pub(crate) type ScheduledDraftSvc = email::domain::scheduled::drafts::ScheduledDraftService<
    crate::outbound::scheduled_drafts::PgScheduledDrafts,
>;
pub(crate) type SignatureSettingsSvc = email::domain::signature_settings::SignatureSettingsService<
    crate::outbound::signature_settings::PgSignatureSettings,
    crate::outbound::signature_settings::SignatureImageRehoster,
    crate::outbound::signature_settings::GmailSignatures,
>;

pub(crate) type BackfillJobSvc = email::domain::backfill_jobs::BackfillJobService<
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
pub(crate) type InboxConnectionSvc = email::domain::mailbox::connection::InboxConnectionService<
    crate::outbound::inbox_connection::PgConnectionLinks<EmailPgRepo>,
    crate::outbound::inbox_connection::PgConnectionTransactions,
    crate::outbound::inbox_connection::GoogleConnectionProvider,
    crate::outbound::inbox_connection::GoogleConnectionGrants<PgCalendarRepository>,
    MailboxInitializer,
    InitialConnectionBackfill,
    crate::outbound::inbox_connection::LoginEmailIdentity,
    InitFailureObserver,
>;

pub(crate) type GmailPushAuth = email::domain::mailbox::gmail_push::GooglePushAuthentication<
    crate::outbound::gmail_push::GooglePushKeyCache,
    crate::outbound::gmail_push::GooglePushKeySource,
    crate::outbound::gmail_push::GooglePushTokenVerifier,
>;
pub(crate) type GmailPushSvc = email::domain::mailbox::gmail_push::GmailPushService<
    GmailPushAuth,
    crate::outbound::gmail_push::PgPushInboxes,
    crate::outbound::gmail_push::GmailPushNotifications,
>;
pub(crate) type UserInboxDeletionSvc = email::domain::mailbox::lifecycle::InboxLifecycleService<
    crate::outbound::user_deletion::PgDeletedUserInboxes,
    crate::outbound::user_deletion::DeletedUserNotifications,
>;

pub(crate) type InvitationSvc = email::domain::invitations::InvitationService<
    email::outbound::invitation_pg::InvitationPgRepository,
    calendar_events::domain::invitations::CalendarInvitationResolver<PgCalendarRepository>,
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
    pub deadsimple_webhook_secret: agent_mailbox::inbound::webhook::WebhookSecret,
    pub user_inbox_deletion: Arc<UserInboxDeletionSvc>,
    pub inbox_connection: Arc<InboxConnectionSvc>,
    pub backfill_jobs: Arc<BackfillJobSvc>,
    pub calendar_disconnect: Arc<CalendarDisconnectSvc>,
    pub contacts: Arc<ContactListSvc>,
    pub scheduled_drafts: Arc<ScheduledDraftSvc>,
    pub signature_settings: Arc<SignatureSettingsSvc>,
    pub mailbox_notifications: Arc<
        email::domain::mailbox::watches::MailboxWatchNotifications<
            email::outbound::mailbox_pg::PgMailboxSync,
        >,
    >,

    pub mailbox_settings: Arc<
        email::domain::mailbox::settings::MailboxSettingsService<
            email::outbound::mailbox_pg::PgMailboxSync,
            crate::outbound::mailbox_settings::ProviderMailboxSettings<
                email_api_client::OutlookApiClientRepository,
                MicrosoftTokens,
                email_api_client::domain::ports::AlwaysAllowRateLimiter,
            >,
        >,
    >,

    pub inbox_lifecycle: Arc<crate::composition::InboxLifecycle>,
    pub inbox_catalog: Arc<
        email::domain::mailbox::catalog::InboxCatalogService<
            crate::outbound::inbox_catalog::PgInboxCatalog,
        >,
    >,
    pub inbox_health: Arc<crate::composition::InboxHealth>,
    pub attachment_reads: Arc<AttachmentReadSvc>,
    pub message_sources: Arc<MessageSourceSvc>,
    pub message_labels: Arc<
        email::domain::message_labels::MessageLabelService<
            crate::outbound::message_labels::PgMessageLabels<email::outbound::EmailPgRepo>,
            sqs_client::SQS,
            EmailEventBroker,
        >,
    >,
    pub message_reads: Arc<
        email::domain::message_reads::MessageReadService<
            crate::outbound::message_reads::PgMessageReads,
        >,
    >,
    /// Reads the top of a user's inboxes straight from the providers.
    pub recent_inbox: Arc<RecentInboxSvc>,
    pub draft_attachments: Arc<DraftAttachmentSvc>,
    pub event_forward_sender: Arc<EventForwardSender>,
    pub draft_transfers: Arc<
        email::domain::draft_transfer::DraftTransferService<
            EmailPgRepo,
            crate::outbound::draft_attachment_storage::DraftAttachmentS3,
        >,
    >,
    pub mailbox_initializer: Arc<MailboxInitializer>,
    pub read_receipts: crate::composition::ReadReceipts,
    pub draft_replies: Arc<crate::composition::DraftReplies>,
    pub invitations: Arc<InvitationSvc>,
    pub correlation: agent_correlation::inbound::CorrelationState,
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
    ) -> agent_mailbox::inbound::axum_router::AgentMailboxRouterState<
        crate::composition::agent_mailboxes::AgentMailboxSvc,
        AuthorizationService,
    > {
        agent_mailbox::inbound::axum_router::AgentMailboxRouterState {
            service: self.agent_mailboxes.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }

    /// The agent mail snapshot routes' state.
    pub(crate) fn agent_mail_snapshot_router_state(
        &self,
    ) -> agent_mailbox::inbound::axum_router::MailSnapshotRouterState<
        crate::composition::agent_mailboxes::MailSnapshotsSvc,
        AuthorizationService,
    > {
        agent_mailbox::inbound::axum_router::MailSnapshotRouterState {
            snapshots: self.agent_mail_snapshots.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }

    /// The operator mail route's state: the mail admin and request
    /// authorization.
    pub(crate) fn mail_admin_router_state(
        &self,
    ) -> agent_mailbox::inbound::admin_router::MailAdminRouterState<
        Arc<crate::composition::agent_mailboxes::AgentMailboxSvc>,
        agent_mailbox::outbound::deadsimple::DeadSimple,
        AuthorizationService,
    > {
        agent_mailbox::inbound::admin_router::MailAdminRouterState {
            admin: self.agent_mail_admin.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }

    /// The provider webhook's state: the arrivals service and its secret.
    pub(crate) fn agent_mail_webhook_state(
        &self,
    ) -> agent_mailbox::inbound::webhook::WebhookState<
        crate::composition::agent_mailboxes::MailArrivalsSvc,
    > {
        agent_mailbox::inbound::webhook::WebhookState::new(
            self.agent_mail_arrivals.clone(),
            self.deadsimple_webhook_secret.clone(),
        )
    }
}
