use ai_chat_core::service::ChatServiceImpl;
use ai_chat_inbound::toolset::ChatToolContext;
use ai_chat_outbound::postgres::PgChatRepo;
use axum::extract::FromRef;
use calendar_events_inbound::team_toolset::TeamCalendarToolContext;
use calendar_events_inbound::toolset::CalendarToolContext;
use call_core::ports::CallRtcClient;
use call_inbound::toolset::CallToolContext;
use call_outbound::pg_call_repo::PgCallRepo;
use call_outbound::s3_recording_storage::S3RecordingStorage;
use channels_core::ports::ChannelEventDispatcher;
use channels_core::service::NoopChannelEventDispatcher;
use channels_inbound::toolset::ChannelToolContext;
use channels_outbound::{
    connection_gateway_realtime::ConnectionGatewayChannelRealtimePublisher,
    contacts_dispatcher::ContactsChannelDispatcher, notification_sender::NotificationChannelSender,
    pg_channel_reference_share_permissions::PgChannelReferenceSharePermissions,
    pg_channels_repo::PgChannelsRepo, pg_side_effect_context::PgChannelSideEffectContext,
};
pub use cognition_inbound::toolset::CognitionToolContext as ToolCognitionToolContext;
use connection_core::ports::ConnectionService;
use connection_gateway_client::ConnectionGatewayClient;
use contacts_outbound::gateway::ConnectionGatewayNotifier;
use contacts_outbound::ingress::SqsContactsQueue;
use contacts_outbound::repository::DbContactsRepository;
use crm_inbound::toolset::CrmToolContext;
use database_sql_runner_inbound::toolset::DatabasesSqlToolContext;
use databases_inbound::toolset::DatabasesToolContext;
use entity_access_core::ports::EntityAccessService as _;
use entity_registry_core::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use folder_inbound::toolset::ProjectToolContext;
use lexical_mention_extractor::LexicalMentionExtractor;
use macro_user_id::user_id::MacroUserIdStr;
use notification_core::service::SqsNotificationIngress;
use notification_inbound::ai_tool::NotificationToolContext;
use properties_inbound::toolset::PropertiesToolContext;
use properties_types::service::property_change_source::PropertyChangeSource;
use properties_types::service::property_value::PropertyValue;
use skills_inbound::toolset::SkillToolContext;
use std::sync::Arc;
use {
    bots_core::service::BotServiceImpl, bots_inbound::toolset::BotToolContext,
    bots_outbound::pg_bots_repo::PgBotsRepo,
};
use {
    call_core::models::CallError, call_core::models::CallWebhookEvent,
    call_core::models::EgressS3Config,
};
use {call_core::service::CallRecordQueryServiceImpl, call_core::service::CallServiceImpl};
use {
    channels_core::list_service::ChannelListServiceImpl, channels_core::service::ChannelServiceImpl,
};
use {
    channels_core::side_effects::ChannelSideEffectService,
    channels_core::side_effects::SpawnedChannelEventDispatcher,
};
use {contacts_core::list_reads::ContactListReads, contacts_core::list_reads::FlaggedContactReads};
use {contacts_core::list_writes::ContactListWrites, contacts_core::list_writes::ListWritesGate};
use {contacts_core::service::ContactsDomainService, contacts_core::service::SqsContactsIngress};
use {database_sql_runner_core::DatabasesSql, database_sql_runner_core::ViewOnlyAccess};
use {
    documents_core::ports::TaskPropertiesPort, documents_core::ports::credited_task_edit_receipt,
    documents_core::ports::task_property_edit_receipt,
    documents_inbound::toolset::DocumentToolContext,
};
use {
    email_core::service::EmailServiceImpl, email_inbound::toolset::EmailToolContext,
    email_outbound::EmailPgRepo,
};
use {
    entity_access_core::models::EditAccessLevel, entity_access_core::models::EntityAccessAuth,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::ViewAccessLevel,
};
use {
    foreign_entity_core::service::ForeignEntityServiceImpl,
    foreign_entity_outbound::pg_foreign_entity_repo::PgForeignEntityRepo,
};
use {
    github_pull_requests_core::service::GithubPullRequestServiceImpl,
    github_pull_requests_outbound::pg_github_pull_request_repo::PgGithubPullRequestRepo,
};
use {
    macro_event_broker_core::EventBrokerError, macro_event_broker_core::MacroEvent,
    macro_event_broker_core::MacroEventBroker, macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_core::NoopMacroEventBroker,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
};
use {soup_core::service::SoupImpl, soup_inbound::toolset::SoupToolContext};
use {
    system_properties_core::model::PriorityOption,
    system_properties_core::service::SystemPropertiesService as _,
    system_properties_core::service::SystemPropertiesServiceImpl,
    system_properties_outbound::pgpool::PgSystemPropertiesRepository,
};
use {teams_inbound::toolset::TeamToolContext, teams_outbound::team_repo::TeamRepositoryImpl};

mod activity_metadata;
mod agent_name;
mod call_meeting_links;
mod channel_media;
#[cfg(any(test, feature = "test-support"))]
pub use channel_media::build_channel_media_upload_tool_context_test;
pub use channel_media::{
    ToolChannelMediaUploadToolContext, build_channel_media_upload_tool_context,
};
mod agent_sessions;
mod coding_agents;
pub use agent_sessions::{ToolReadAgentSessionContext, build_read_agent_session_context};
pub use coding_agents::{ToolCodingAgentToolContext, build_coding_agent_tool_context};
mod images;
#[cfg(any(test, feature = "test-support"))]
pub use images::build_image_generation_tool_context_test;
pub use images::{ToolImageGenerationToolContext, build_image_generation_tool_context};

mod forms;
pub use {forms::FormsToolConfig, forms::ToolFormsToolContext, forms::build_forms_tool_context};

mod initiatives;
pub use initiatives::{
    ToolInitiativeService, ToolInitiativeToolContext, build_initiative_tool_context,
};

mod time_entries;
pub use time_entries::{ToolTimeTrackingToolContext, build_time_tracking_tool_context};

use activity_metadata::ToolActivityMetadataResolver;
pub use ai_toolset::RequestContext;

/// Type alias for the frecency service implementation
pub type ToolFrecencyService = frecency_core::services::FrecencyQueryServiceImpl<
    frecency_outbound::postgres::FrecencyPgStorage,
>;

/// Type alias for the CRM service implementation used by tools.
///
/// Tools only read CRM rows; the populate path runs in the email-service
/// pubsub worker. The no-op resolver keeps reqwest/scraper out of the
/// tool binary at the cost of a silent negative cache if populate is
/// ever invoked here.
pub type ToolCrmService = crm_core::service::CrmServiceImpl<
    crm_outbound::companies_repo::CompaniesRepositoryImpl,
    crm_outbound::no_op_resolver::NoOpCompanyMetadataResolver,
>;

/// Type alias for the entity access management service implementation.
pub type ToolEamService = entity_access_management_core::service::EntityAccessManagementServiceImpl<
    entity_access_management_outbound::PgRepository,
>;

/// Type alias for the email service implementation
pub type ToolEmailService = EmailServiceImpl<
    EmailPgRepo,
    ToolFrecencyService,
    email_core::ports::NoOpEnqueuer,
    ToolCrmService,
    ToolEamService,
>;

/// Event broker used by AI tools, with spawned publish tasks tracked for
/// graceful shutdown by the hosting process.
pub type ToolEventBroker = MacroEventBrokerService<
    KafkaEventPublisher,
    macro_event_broker_outbound::spawner::TrackedSpawner,
>;

/// Event broker for tool domains (bots, properties, databases) across hosts that either do or do
/// not have Kafka lifecycle publishing configured.
#[derive(Clone)]
pub enum MaybeToolEventBroker {
    /// Publish lifecycle events through the shared Kafka broker.
    Real(ToolEventBroker),
    /// Drop lifecycle events in hosts that do not configure Kafka.
    NoOp(NoopMacroEventBroker),
}

impl MacroEventBroker for MaybeToolEventBroker {
    fn send_event<E: MacroEvent + ?Sized>(
        &self,
        event: &E,
    ) -> Result<tokio::task::JoinHandle<Result<(), EventBrokerError>>, EventBrokerError> {
        match self {
            Self::Real(broker) => broker.send_event(event),
            Self::NoOp(broker) => broker.send_event(event),
        }
    }
}

/// Concrete bot domain service used by AI tools.
pub type ToolBotService = BotServiceImpl<
    PgBotsRepo,
    MaybeToolEventBroker,
    harnesses_core::service::HarnessServiceImpl<
        harnesses_outbound::pg_harness_repo::PgHarnessRepo,
        hosted_runtimes_outbound::pg::PgComputerAgents,
    >,
    crate::mcp_app_catalog::ConnectorsAppCatalog<integrations_core::mcp_runtime::Connectors>,
>;

/// Bot-management AI tool context.
pub type ToolBotToolContext = BotToolContext<ToolBotService, ToolEntityAccessService>;

/// Build bot-management tools over the canonical Postgres repository and
/// entity-access service. `connectors` confirms the apps an agent pins;
/// without them every pin is refused.
pub fn build_bot_tool_context(
    pool: sqlx::PgPool,
    event_broker: MaybeToolEventBroker,
    entity_access_service: Arc<ToolEntityAccessService>,
    document_storage_service_url: String,
    connectors: Option<integrations_core::mcp_runtime::Connectors>,
) -> ToolBotToolContext {
    BotToolContext {
        service: Arc::new(
            BotServiceImpl::new(
                PgBotsRepo::new(pool.clone()),
                event_broker,
                harnesses_core::service::HarnessServiceImpl::new(
                    harnesses_outbound::pg_harness_repo::PgHarnessRepo::new(pool.clone()),
                    hosted_runtimes_outbound::pg::PgComputerAgents::new(pool.clone()),
                ),
            )
            .with_mcp_apps(crate::mcp_app_catalog::ConnectorsAppCatalog::new(
                connectors,
            )),
        ),
        entity_access_service,
        document_storage_service_url: document_storage_service_url
            .trim_end_matches('/')
            .to_string(),
    }
}

/// Type alias for the send-capable email service implementation used by user
/// tools. Carries the real event broker: these tools mutate email state, and
/// the Gmail-echo suppression means events skipped here are never recovered.
pub type ToolUserEmailService = EmailServiceImpl<
    EmailPgRepo,
    ToolFrecencyService,
    email_outbound::sqs_enqueuer::SqsEmailEnqueuer,
    ToolCrmService,
    ToolEamService,
    ToolEventBroker,
>;

/// Type alias for the channel list service implementation.
pub type ToolCommsService = ChannelListServiceImpl<
    PgChannelsRepo,
    PgChannelsRepo,
    frecency_outbound::postgres::FrecencyPgStorage,
>;

/// A channel event dispatcher injected into the tool service, wired via
/// [`build_channel_tool_context_with_side_effects`] (or a host-owned
/// side-effect service, as in the document-storage service) so agent-sent
/// messages notify and broadcast. The no-op variant exists for tests and
/// hosts without the side-effect clients.
pub type ToolChannelEventDispatcher = std::sync::Arc<dyn ChannelEventDispatcher>;

/// Channel reference-sharing adapter used by AI tools, including `ShareWithChannel`.
pub type ToolChannelSharePermissions = PgChannelReferenceSharePermissions<ToolEntityAccessService>;

/// Type alias for the channel messages service implementation used by AI tools.
pub type ToolChannelMessagesService =
    ChannelServiceImpl<PgChannelsRepo, ToolChannelEventDispatcher, ToolChannelSharePermissions>;

/// Type alias for the channel AI tool context.
pub type ToolChannelToolContext =
    ChannelToolContext<ToolChannelMessagesService, ToolEntityAccessService>;

/// Build the channel AI tool context from a Postgres pool with no side
/// effects. Messages sent through it are persisted, but never notify connected
/// clients or publish the channel macro events that drive live search indexing.
/// Only for tests and hosts that genuinely lack the side-effect clients;
/// production hosts should use [`build_channel_tool_context_with_side_effects`].
/// `lexical_client` derives the mention list for messages the agent sends,
/// since bot-authored content arrives without the editor-tracked mentions.
pub fn build_channel_tool_context_without_side_effects(
    pool: sqlx::PgPool,
    lexical_client: Arc<lexical_client::LexicalClient>,
) -> ToolChannelToolContext {
    let messages = Arc::new(shared_message_service(
        pool.clone(),
        messages_core::ports::NoMessageEventPublisher,
        lexical_client.clone(),
    ));
    build_channel_tool_context_with_dispatcher(
        pool,
        std::sync::Arc::new(NoopChannelEventDispatcher),
        messages,
    )
}

/// Shared message service with no side effects. Messages posted through it
/// are persisted but notify no one, so it is only for tests and read paths.
pub fn build_message_service_without_side_effects(
    pool: sqlx::PgPool,
    lexical_client: Arc<lexical_client::LexicalClient>,
) -> Arc<dyn messages_core::api::MessageServiceApi> {
    Arc::new(shared_message_service(
        pool,
        messages_core::ports::NoMessageEventPublisher,
        lexical_client,
    ))
}

/// Shared message service used by agent tools: the same persistence, reference
/// authorization, and group-mention policy as the channel HTTP API, over the
/// delivery `effects` a host composed.
pub fn shared_message_service<E: messages_core::ports::MessageEventPublisher>(
    pool: sqlx::PgPool,
    effects: E,
    lexical_client: Arc<lexical_client::LexicalClient>,
) -> messages_core::service::MessageService<
    messages_outbound::pg_message_repo::PgMessageRepository,
    E,
> {
    messages_core::service::MessageService::new(
        messages_outbound::pg_message_repo::PgMessageRepository::new(pool.clone())
            .with_initiatives(project_outbound::InitiativeMessageParentReader::new(
                project_outbound::PgInitiativeRepo::new(pool.clone()),
            ))
            .with_crm(crm_outbound::lookup::PgCrmParentReader::new(pool.clone())),
        effects,
    )
    .with_group_recipients(channels_core::group_mentions::ChannelGroupRecipients(
        PgChannelsRepo::new(pool.clone()),
    ))
    .with_mention_extractor(LexicalMentionExtractor::new(lexical_client))
    .with_references(
        messages_outbound::entity_access_audience::EntityAccessMessageReferences(
            entity_access_core::service::EntityAccessServiceImpl::new(
                entity_access_outbound::PgAccessRepository::new(pool),
            ),
        ),
    )
}

/// Clients a host provides to wire the real channel side effects for AI
/// tools. Notification-ingress and contacts queue names are resolved through
/// `macro_queues`, so hosts only supply the shared clients.
pub struct ChannelSideEffectClients {
    /// Connection gateway client used to fan realtime updates out to
    /// connected clients.
    pub connection_gateway: Arc<ConnectionGatewayClient>,
    /// SQS client used for the notification-ingress and contacts queues.
    pub sqs: aws_sdk_sqs::Client,
    /// Broker publishing channel events to the `macro.channels` topic.
    pub macro_event_broker: ToolEventBroker,
    /// The host's environment, which turns list-aware contact changes on in
    /// a local stack.
    pub environment: macro_env::Environment,
    /// Reads `contacts-list-writes` and other rollouts; `None` keeps them off.
    pub feature_flags: Option<feature_flags_outbound::FeatureFlagsClient>,
    /// How often cached flag answers are re-read.
    pub flag_refresh: feature_flags_core::FlagRefresh,
    /// Reads the size of images and videos an agent attaches without one.
    /// Build it with a timeout: it runs while a message is being sent.
    pub static_files: static_file_service_client::StaticFileServiceClient,
}

/// Build the channel AI tool context dispatching the same side effects as the
/// document-storage channel API: realtime updates via the connection gateway,
/// notifications via the notification-ingress queue, contact sync via the
/// contacts queue, and channel events on the macro event broker. Those channel
/// macro events drive live search indexing. Hosts that let the agent send
/// channel messages need this so mentions and replies notify their recipients.
pub fn build_channel_tool_context_with_side_effects(
    pool: sqlx::PgPool,
    lexical_client: Arc<lexical_client::LexicalClient>,
    clients: &ChannelSideEffectClients,
) -> ToolChannelToolContext {
    let dispatcher = channel_event_dispatcher(&pool, clients);
    let messages = message_service_with_side_effects(
        pool.clone(),
        lexical_client.clone(),
        clients,
        dispatcher.clone(),
    );
    build_channel_tool_context_with_dispatcher(pool, dispatcher, messages)
}

/// Build the shared message service with the same delivery as the
/// document-storage message API: channel side effects for channel messages,
/// and realtime updates and comment notifications for document discussions.
/// Hosts that let the agent comment on documents need this so participants
/// are notified.
pub fn build_message_service_with_side_effects(
    pool: sqlx::PgPool,
    lexical_client: Arc<lexical_client::LexicalClient>,
    clients: &ChannelSideEffectClients,
) -> Arc<dyn messages_core::api::MessageServiceApi> {
    let dispatcher = channel_event_dispatcher(&pool, clients);
    message_service_with_side_effects(pool, lexical_client, clients, dispatcher)
}

fn notification_ingress(
    clients: &ChannelSideEffectClients,
) -> Arc<SqsNotificationIngress<notification_outbound::queue::SqsQueue>> {
    Arc::new(SqsNotificationIngress {
        queue: notification_outbound::queue::SqsQueue::new(
            clients.sqs.clone(),
            macro_queues::NotificationIngressQueue::new().to_string(),
        ),
    })
}

fn channel_event_dispatcher(
    pool: &sqlx::PgPool,
    clients: &ChannelSideEffectClients,
) -> ToolChannelEventDispatcher {
    let contacts_ingress = Arc::new(ListWritesGate {
        inner: SqsContactsIngress {
            queue: SqsContactsQueue::new(
                clients.sqs.clone(),
                macro_queues::ContactsQueue::new().to_string(),
            ),
        },
        writes: ContactListWrites::new(clients.feature_flags.clone(), clients.flag_refresh),
    });
    let side_effects = ChannelSideEffectService::new(
        PgChannelSideEffectContext::new(pool.clone()),
        ConnectionGatewayChannelRealtimePublisher::new(clients.connection_gateway.clone()),
        NotificationChannelSender::new(notification_ingress(clients)),
        ContactsChannelDispatcher::new(contacts_ingress),
    )
    .with_macro_event_broker(clients.macro_event_broker.clone());
    Arc::new(SpawnedChannelEventDispatcher::new(side_effects))
}

fn message_service_with_side_effects(
    pool: sqlx::PgPool,
    lexical_client: Arc<lexical_client::LexicalClient>,
    clients: &ChannelSideEffectClients,
    dispatcher: ToolChannelEventDispatcher,
) -> Arc<dyn messages_core::api::MessageServiceApi> {
    let access = entity_access_core::service::EntityAccessServiceImpl::new(
        entity_access_outbound::PgAccessRepository::new(pool.clone()),
    );
    let realtime = messages_outbound::connection_gateway::ConnectionGatewayMessages(
        clients.connection_gateway.clone(),
    );
    let effects = messages_core::effects::MessageEffects::new(
        messages_outbound::broker::BrokerMessagePublisher::new(clients.macro_event_broker.clone()),
        messages_core::ports::NoMessageEventPublisher,
        messages_core::delivery::ParentMessagePublisher::new(
            channels_core::message_delivery::ChannelMessageDelivery::new(
                PgChannelsRepo::new(pool.clone()),
                dispatcher,
                channels_outbound::pg_channel_reference_share_permissions::PgChannelReferenceSharePermissions::new(
                    pool.clone(),
                    Arc::new(access.clone()),
                ),
                realtime.clone(),
                channels_outbound::pg_agent_creations::PgAgentCreations::new(
                    pool.clone(),
                ),
            ),
            messages_core::delivery::DiscussionDelivery::new(
                messages_outbound::pg_discussion_context::PgDiscussionContext(pool.clone())
                    .with_initiatives(
                        project_outbound::InitiativeMessageParentReader::new(
                            project_outbound::PgInitiativeRepo::new(pool.clone()),
                        ),
                        build_properties_service(pool.clone(), Arc::new(access.clone())),
                    )
                    .with_crm(crm_outbound::lookup::PgCrmParentReader::new(pool.clone())),
                messages_outbound::entity_access_audience::EntityAccessMessageAudience(access),
                realtime,
                messages_outbound::notification_sender::MessageNotificationSender(
                    notification_ingress(clients),
                ),
            )
            .with_sharing(messages_outbound::pg_discussion_context::PgDiscussionContext(
                pool.clone(),
            )),
        ),
    );
    Arc::new(
        shared_message_service(pool, effects, lexical_client).with_media_sizes(
            messages_outbound::static_media_sizes::StaticFileMediaSizes::new(
                clients.static_files.clone(),
            ),
        ),
    )
}

/// Build the channel AI tool context wired to `dispatcher`, so messages sent by
/// agent tools fire the host's notification, realtime, and macro-event side
/// effects. Channel macro events drive live search indexing.
pub fn build_channel_tool_context_with_dispatcher(
    pool: sqlx::PgPool,
    dispatcher: ToolChannelEventDispatcher,
    messages: Arc<dyn messages_core::api::MessageServiceApi>,
) -> ToolChannelToolContext {
    let access = entity_access_core::service::EntityAccessServiceImpl::new(
        entity_access_outbound::PgAccessRepository::new(pool.clone()),
    );
    ChannelToolContext::new(
        messages,
        ChannelServiceImpl::with_dependencies(
            PgChannelsRepo::new(pool.clone()),
            dispatcher,
            PgChannelReferenceSharePermissions::new(pool, Arc::new(access.clone())),
        ),
        access,
    )
}

/// Type alias for the calendar occurrence read service used by AI tools.
pub type ToolCalendarReadService = calendar_events_core::service::CalendarService<
    calendar_events_outbound::pg::PgCalendarRepository,
>;

/// Type alias for the calendar mutation client used by AI tools. Mutations
/// call the calendar service — the calendar write authority holding the Google
/// client, token minting, and request gate — with internal auth on behalf
/// of the requesting user, so tool-driven edits behave identically to
/// UI-driven ones.
pub type ToolCalendarMutationService =
    calendar_events_outbound::calendar_service_mutations::CalendarServiceMutations;

/// Type alias for the meeting-link provider used by AI tools. Macro calls
/// attached to events are minted through the same call service the call
/// tools run on, owned by the requesting user.
pub type ToolCalendarMeetingLinks = call_meeting_links::CallServiceMeetingLinks<ToolCallService>;

/// Type alias for the calendar AI tool context.
pub type ToolCalendarToolContext = CalendarToolContext<
    ToolCalendarMutationService,
    ToolCalendarReadService,
    ToolCalendarMeetingLinks,
>;

/// Source-scoped team calendar domain service for read-only AI availability.
pub type ToolTeamCalendarService = calendar_events_core::team::CalendarTeamServiceImpl<
    calendar_events_outbound::pg_team::PgCalendarTeamRepository,
>;

/// Team availability tool dependencies, separate from provider mutation access.
pub type ToolTeamCalendarToolContext = TeamCalendarToolContext<ToolTeamCalendarService>;

/// Construct the authorized availability service at the AI composition root.
pub fn build_team_calendar_tool_context(
    pool: sqlx::PgPool,
    enabled: bool,
) -> ToolTeamCalendarToolContext {
    TeamCalendarToolContext {
        service: Arc::new(calendar_events_core::team::CalendarTeamServiceImpl::new(
            calendar_events_outbound::pg_team::PgCalendarTeamRepository::new(pool),
            enabled,
        )),
    }
}

/// Build the calendar AI tool context: reads query the local occurrence
/// projections from `pool`; mutations call the calendar service at
/// `service_urls::CalendarServiceUrl` with the shared internal API key; Macro calls
/// attached to new events are minted through `call_service` and linked on
/// `app_url`, the browser origin users open meetings on.
/// `shared_event_copies` lets the agent add copies of channel-shared events.
pub fn build_calendar_tool_context(
    pool: sqlx::PgPool,
    calendar_service_url: service_urls::CalendarServiceUrl,
    internal_api_key: String,
    call_service: Arc<ToolCallService>,
    app_url: service_urls::AppServiceUrl,
    shared_event_copies: bool,
) -> ToolCalendarToolContext {
    CalendarToolContext::new(
        Arc::new(
            calendar_events_outbound::calendar_service_mutations::CalendarServiceMutations::new(
                calendar_service_url.to_string(),
                internal_api_key,
            ),
        ),
        Arc::new(calendar_events_core::service::CalendarService::new(
            calendar_events_outbound::pg::PgCalendarRepository::new(pool),
        )),
        Arc::new(call_meeting_links::CallServiceMeetingLinks::new(
            call_service,
            app_url.as_str(),
        )),
    )
    .with_shared_event_copies(shared_event_copies)
}

/// Settings-only scheduling service; no provider/calendar writes are exposed
/// here, only the connected accounts a personal link can book on.
pub type ToolBookingLinkService = calendar_scheduling_core::service::Service<
    calendar_scheduling_outbound::postgres::PostgresRepository,
    calendar_scheduling_outbound::macro_services::MacroBookingAccounts<ToolCalendarReadService>,
    calendar_scheduling_outbound::macro_services::MacroDirectory<ToolTeamService>,
>;
/// Booking-link tool dependencies.
pub type ToolBookingLinkToolContext =
    calendar_scheduling_inbound::toolset::BookingLinkToolContext<ToolBookingLinkService>;
/// Construct scheduling adapters at the AI composition root.
pub fn build_booking_link_tool_context(
    pool: sqlx::PgPool,
    environment: macro_env::Environment,
) -> ToolBookingLinkToolContext {
    calendar_scheduling_inbound::toolset::BookingLinkToolContext {
        service: Arc::new(calendar_scheduling_core::service::Service::new(
            calendar_scheduling_outbound::postgres::PostgresRepository::new(pool.clone()),
            calendar_scheduling_outbound::macro_services::MacroBookingAccounts(Arc::new(
                calendar_events_core::service::CalendarService::new(
                    calendar_events_outbound::pg::PgCalendarRepository::new(pool.clone()),
                ),
            )),
            calendar_scheduling_outbound::macro_services::MacroDirectory(TeamRepositoryImpl::new(
                pool,
            )),
        )),
        public_origin: match environment {
            macro_env::Environment::Production => "https://macro.com",
            macro_env::Environment::Develop => "https://dev.macro.com",
            macro_env::Environment::Local => "",
        }
        .into(),
    }
}

/// Booking administration is executed by the calendar service, including provider recovery.
pub type ToolBookingManagementToolContext =
    calendar_scheduling_inbound::toolset::BookingManagementToolContext<
        calendar_scheduling_outbound::administration_client::SchedulingAdministrationClient,
    >;
/// Construct the authenticated scheduling client at the host composition root.
pub fn build_booking_management_tool_context(
    calendar_url: service_urls::CalendarServiceUrl,
    internal_api_key: String,
    environment: macro_env::Environment,
) -> ToolBookingManagementToolContext {
    calendar_scheduling_inbound::toolset::BookingManagementToolContext {
        service: Arc::new(calendar_scheduling_outbound::administration_client::SchedulingAdministrationClient::new(calendar_url.to_string(), internal_api_key)),
        public_origin: match environment {
            macro_env::Environment::Production => "https://macro.com",
            macro_env::Environment::Develop => "https://dev.macro.com",
            macro_env::Environment::Local => "",
        }.into(),
    }
}

/// Type alias for the CRM AI tool context.
pub type ToolCrmToolContext =
    CrmToolContext<ToolCrmService, ToolEntityAccessService, ToolPropertiesService>;

/// Build the CRM AI tool context from a Postgres pool. `record_changes`, the
/// host's, tells the people who can see a record its tools and imports
/// create or change, as the host's own CRM service does.
pub fn build_crm_tool_context(
    pool: sqlx::PgPool,
    flags: Option<feature_flags_outbound::FeatureFlagsClient>,
    logo_images: Arc<dyn crm_core::company_logo::CompanyLogoImages>,
    record_changes: Option<Arc<dyn crm_core::record_changes::RecordChanges>>,
) -> ToolCrmToolContext {
    let entity_access_service =
        Arc::new(entity_access_core::service::EntityAccessServiceImpl::new(
            entity_access_outbound::PgAccessRepository::new(pool.clone()),
        ));
    // This CRM-only context does not assign tasks. Task writes use the host's
    // shared properties context, which carries its lifecycle event broker.
    let properties = build_properties_service(pool.clone(), entity_access_service.clone());
    let mut service = crm_core::service::CrmServiceImpl::new(
        crm_outbound::companies_repo::CompaniesRepositoryImpl::new(pool.clone()),
        crm_outbound::no_op_resolver::NoOpCompanyMetadataResolver,
    )
    .with_company_logo_images(logo_images);
    if let Some(flags) = flags {
        service = service
            .with_phone_rollout(Arc::new(crm_outbound::phone_rollout::FlaggedContactPhones(
                flags.clone(),
            )))
            .with_multi_inbox_email_gate(Arc::new(
                crm_outbound::multi_inbox::FlaggedMultiInboxEmail(flags),
            ));
    }
    if let Some(record_changes) = record_changes {
        service = service.with_record_changes(record_changes);
    }
    CrmToolContext {
        service: Arc::new(service),
        entity_access_service,
        properties,
    }
}

/// CRM pipelines over the databases service and access the database tools
/// use, so a pipeline write reaches open clients the same way.
pub type ToolPipelineService = crm_core::pipelines::PipelineServiceImpl<
    crm_outbound::pipelines::PgPipelineRepo<
        databases_outbound::pg_cell_store::PgCellStore<
            properties_outbound::properties_pg_repo::PropertiesPgRepo,
        >,
    >,
    ToolDatabasesService,
    ToolEntityAccessService,
    crm_outbound::companies_repo::CompaniesRepositoryImpl,
>;

/// Pipeline workflows: entries by record and fields by name, for agents.
pub type ToolPipelineWorkflows = crm_core::pipeline_workflows::PipelineWorkflowServiceImpl<
    ToolPipelineService,
    ToolCrmService,
    ToolEntityAccessService,
>;

/// Type alias for the CRM pipeline AI tool context.
pub type ToolPipelineToolContext =
    crm_inbound::toolset::pipelines::PipelineToolContext<ToolPipelineWorkflows>;

/// Build the pipeline tools over the database tools' service and access, the
/// CRM tools' records, and the team's default stages.
pub fn build_pipeline_tool_context(
    pool: sqlx::PgPool,
    databases: &ToolDatabasesToolContext,
    crm: &ToolCrmToolContext,
) -> ToolPipelineToolContext {
    let pipelines = crm_core::pipelines::PipelineServiceImpl::new(
        crm_outbound::pipelines::PgPipelineRepo::new(
            pool.clone(),
            databases_outbound::pg_cell_store::PgCellStore::new(
                pool.clone(),
                properties_outbound::properties_pg_repo::PropertiesPgRepo::new(pool.clone()),
            ),
        ),
        databases.service.clone(),
        databases.entity_access_service.clone(),
        crm_outbound::companies_repo::CompaniesRepositoryImpl::new(pool),
    );
    crm_inbound::toolset::pipelines::PipelineToolContext {
        service: Arc::new(
            crm_core::pipeline_workflows::PipelineWorkflowServiceImpl::new(
                Arc::new(pipelines),
                crm.service.clone(),
                databases.entity_access_service.clone(),
            ),
        ),
        actor: databases.actor,
    }
}

/// Merging duplicate CRM records, moving pipeline cells through the database
/// tools' service.
pub type ToolMergeService = crm_core::record_merge::service::RecordMergeService<
    crm_outbound::record_merge::PgRecordMergeRepository<ToolDatabasesService>,
>;

/// Type alias for the CRM merge AI tool context.
pub type ToolMergeToolContext =
    crm_inbound::toolset::merge::MergeToolContext<ToolMergeService, ToolEntityAccessService>;

/// The notices a merge sends members whose sharing rules it changed, through
/// `ingress`.
pub fn merge_sharing_notices<I: notification_core::service::NotificationIngress>(
    ingress: Arc<I>,
) -> Arc<dyn crm_core::record_merge::service::MergeNotices> {
    Arc::new(crm_outbound::record_merge::SharingNotices(ingress))
}

/// Build the merge tools over the database tools' service and access. Without
/// a feature flag client, or without `notices` to tell members whose sharing
/// rules a merge rewrites, merging stays off.
pub fn build_merge_tool_context(
    pool: sqlx::PgPool,
    databases: &ToolDatabasesToolContext,
    feature_flags: Option<feature_flags_outbound::FeatureFlagsClient>,
    event_broker: MaybeToolEventBroker,
    notices: Option<Arc<dyn crm_core::record_merge::service::MergeNotices>>,
) -> ToolMergeToolContext {
    let mut merges = crm_core::record_merge::service::RecordMergeService::new(
        crm_outbound::record_merge::PgRecordMergeRepository::new(
            pool.clone(),
            databases.service.clone(),
        ),
    )
    .with_effects(Arc::new(crm_outbound::record_merge::PropertyMergeEffects(
        event_broker,
    )))
    .with_pipeline_access(Arc::new(crm_outbound::record_merge::PipelineGrants(
        databases.entity_access_service.clone(),
    )))
    .with_reference_access(Arc::new(crm_outbound::record_merge::ReferenceGrants::new(
        pool,
        databases.entity_access_service.clone(),
    )));
    if let (Some(flags), Some(notices)) = (feature_flags, notices) {
        merges = merges
            .with_gate(Arc::new(crm_outbound::record_merge::FlaggedMerge(flags)))
            .with_notices(notices);
    }
    crm_inbound::toolset::merge::MergeToolContext {
        merges: Arc::new(merges),
        entity_access_service: databases.entity_access_service.clone(),
    }
}

/// CRM CSV imports and exports over the pipeline workflows, the CRM's
/// records and Macro documents.
pub type ToolCrmTransferService = crm_core::crm_transfer::CrmTransferServiceImpl<
    ToolPipelineWorkflows,
    crm_core::crm_transfer::CrmTransferRecords<ToolCrmService, ToolEntityAccessService>,
    crate::crm_csv_files::DocumentCsvFiles<ToolDocumentService, ToolEntityAccessService>,
>;

/// Type alias for the CRM CSV AI tool context.
pub type ToolCrmTransferToolContext =
    crm_inbound::toolset::transfer::CrmTransferToolContext<ToolCrmTransferService>;

/// Build the CRM CSV tools over the pipeline tools' workflows, the CRM
/// tools' records, and the document tools' files.
pub fn build_crm_transfer_tool_context(
    pipelines: &ToolPipelineToolContext,
    crm: &ToolCrmToolContext,
    documents: &ToolDocumentToolContext,
) -> ToolCrmTransferToolContext {
    crm_inbound::toolset::transfer::CrmTransferToolContext {
        service: Arc::new(crm_core::crm_transfer::CrmTransferServiceImpl::new(
            pipelines.service.clone(),
            crm_core::crm_transfer::CrmTransferRecords::new(
                crm.service.clone(),
                crm.entity_access_service.clone(),
            ),
            crate::crm_csv_files::DocumentCsvFiles::new(
                documents.service.clone(),
                documents.creator.clone(),
                documents.entity_access_service.clone(),
            ),
        )),
        actor: pipelines.actor,
    }
}

/// Type alias for the skill service implementation used by AI tools.
pub type ToolSkillService = skills_core::service::SkillServiceImpl<
    skills_outbound::search_service_searcher::SearchServiceSkillSearcher,
    skills_outbound::soup_skill_lister::SoupSkillLister<ToolSoupService>,
    skills_outbound::document_skill_reader::DocumentSkillReader<
        ToolDocumentService,
        ToolEntityAccessService,
    >,
>;

/// Type alias for the skill AI tool context.
pub type ToolSkillToolContext = SkillToolContext<ToolSkillService>;

/// Build the skill AI tool context from a search client (skill search), soup
/// service (listing), and document services (reading).
pub fn build_skill_tool_context(
    search_client: Arc<dyn document_storage_rpc::DynSearch>,
    soup_service: Arc<ToolSoupService>,
    documents: &ToolDocumentToolContext,
) -> ToolSkillToolContext {
    SkillToolContext::new(skills_core::service::SkillServiceImpl::new(
        skills_outbound::search_service_searcher::SearchServiceSkillSearcher::new(search_client),
        skills_outbound::soup_skill_lister::SoupSkillLister::new(soup_service),
        skills_outbound::document_skill_reader::DocumentSkillReader::new(
            documents.service.clone(),
            documents.entity_access_service.clone(),
            documents.lexical_client.clone(),
        ),
    ))
}

/// Type alias for the team member listing service used by AI tools.
pub type ToolTeamService = TeamRepositoryImpl;

/// Type alias for the team AI tool context.
pub type ToolTeamToolContext = TeamToolContext<ToolTeamService, ToolEntityAccessService>;

/// Build the team repository used for roster lookups (e.g. resolving
/// imported items' emails to teammates).
pub fn build_team_repository(pool: sqlx::PgPool) -> Arc<ToolTeamService> {
    Arc::new(TeamRepositoryImpl::new(pool))
}

/// Build the import ledger for hosts that run Notion workspace imports: it
/// tells the agent session presenting a plan's review when the plan is ready
/// and when its write ends.
pub fn build_import_repo(pool: sqlx::PgPool) -> import_outbound::pg_import_repo::PgImportRepo {
    import_outbound::pg_import_repo::PgImportRepo::new(pool.clone()).with_session_notifications(
        Arc::new(agent_session_outbound::notifications::PgNotificationStore(
            pool,
        )),
    )
}

/// Build the team AI tool context from a Postgres pool.
pub fn build_team_tool_context(pool: sqlx::PgPool) -> ToolTeamToolContext {
    TeamToolContext::new(
        TeamRepositoryImpl::new(pool.clone()),
        entity_access_core::service::EntityAccessServiceImpl::new(
            entity_access_outbound::PgAccessRepository::new(pool),
        ),
    )
}

/// No-op task properties service for tests and contexts that do not create tasks.
#[derive(Clone)]
pub struct NoOpTaskProperties;

impl TaskPropertiesPort for NoOpTaskProperties {
    async fn update_task_status(
        &self,
        _access: &EntityAccessReceipt<EditAccessLevel>,
        _credited_user: Option<&MacroUserIdStr<'static>>,
        _source: Option<&PropertyChangeSource>,
        _status: &str,
    ) -> anyhow::Result<()> {
        Ok(())
    }
    async fn attach_task_properties(&self, _entity_ids: Vec<String>) -> anyhow::Result<()> {
        Ok(())
    }
    async fn set_entity_property(
        &self,
        _principal: &model_owner::CreationPrincipal,
        _entity_id: &str,
        _property_definition_id: uuid::Uuid,
        _value: Option<properties_types::api::requests::SetPropertyValue>,
    ) -> anyhow::Result<()> {
        Ok(())
    }
    async fn check_new_task_assignees(
        &self,
        _principal: &model_owner::CreationPrincipal,
        _value: &properties_types::api::requests::SetPropertyValue,
    ) -> Result<(), documents_core::models::DocumentError> {
        Ok(())
    }
    async fn attach_entity_property(
        &self,
        _principal: &model_owner::CreationPrincipal,
        _entity_id: &str,
        _property_definition_id: uuid::Uuid,
    ) -> anyhow::Result<()> {
        Ok(())
    }
    async fn copy_task_properties(
        &self,
        _from_task_id: &str,
        _to_task_id: &str,
    ) -> anyhow::Result<()> {
        Ok(())
    }
}

/// Adapter implementing [`TaskPropertiesPort`] with the real properties services.
#[derive(Clone)]
pub struct TaskPropertiesAdapter {
    /// System properties service used to attach/copy task property rows.
    pub system_properties: Arc<ToolSystemPropertiesService>,
    /// Properties service used to assign concrete task property values.
    pub properties: Arc<ToolPropertiesService>,
    /// Canonical entity access service used to authorize task property writes.
    pub entity_access_service: Arc<ToolEntityAccessService>,
}

impl TaskPropertiesPort for TaskPropertiesAdapter {
    async fn attach_task_properties(&self, entity_ids: Vec<String>) -> anyhow::Result<()> {
        self.system_properties
            .attach_task_properties(entity_ids)
            .await
            .map_err(Into::into)
    }

    #[tracing::instrument(
        skip_all,
        fields(
            task_id = %access.entity().entity_id,
            status,
            unchanged = tracing::field::Empty,
            credited = tracing::field::Empty
        ),
        err
    )]
    async fn update_task_status(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        credited_user: Option<&MacroUserIdStr<'static>>,
        source: Option<&PropertyChangeSource>,
        status: &str,
    ) -> anyhow::Result<()> {
        use properties_core::PropertiesService as _;

        let option_id = self
            .properties
            .catalog_status_option_by_name(access, source, status)
            .await?;
        let current = self
            .properties
            .get_system_property_value(
                &access.clone().try_into_requirement::<ViewAccessLevel>()?,
                system_properties_core::model::SystemPropertyKey::Status,
            )
            .await?;
        // PR edits and comments re-send In Review; an unchanged status publishes nothing.
        if current == Some(PropertyValue::SelectOption(vec![option_id])) {
            tracing::Span::current().record("unchanged", true);
            return Ok(());
        }
        let access =
            credited_task_edit_receipt(self.entity_access_service.as_ref(), access, credited_user)
                .await;
        tracing::Span::current().record(
            "credited",
            matches!(access.auth(), EntityAccessAuth::Authenticated(_)),
        );
        self.properties
            .set_entity_property_with_source(
                &access,
                system_properties_core::model::SystemPropertyKey::STATUS_UUID,
                Some(properties_types::api::requests::SetPropertyValue::SelectOption { option_id }),
                source.cloned(),
            )
            .await
            .map(|_| ())
            .map_err(Into::into)
    }

    async fn set_entity_property(
        &self,
        principal: &model_owner::CreationPrincipal,
        entity_id: &str,
        property_definition_id: uuid::Uuid,
        value: Option<properties_types::api::requests::SetPropertyValue>,
    ) -> anyhow::Result<()> {
        use properties_core::PropertiesService as _;

        let entity_access_receipt =
            task_property_edit_receipt(self.entity_access_service.as_ref(), principal, entity_id)
                .await?;
        self.properties
            .set_entity_property(&entity_access_receipt, property_definition_id, value)
            .await
            .map(|_| ())
            .map_err(Into::into)
    }

    async fn check_new_task_assignees(
        &self,
        principal: &model_owner::CreationPrincipal,
        value: &properties_types::api::requests::SetPropertyValue,
    ) -> Result<(), documents_core::models::DocumentError> {
        use documents_core::models::DocumentError;
        use properties_core::PropertiesService as _;

        match self
            .properties
            .check_new_entity_assignees(principal.user(), properties_types::EntityType::Task, value)
            .await
        {
            Ok(()) => Ok(()),
            Err(properties_core::PropertiesErr::Validation(reason)) => {
                Err(DocumentError::BadRequest(reason))
            }
            Err(error) => Err(DocumentError::Internal(error.into())),
        }
    }

    async fn attach_entity_property(
        &self,
        principal: &model_owner::CreationPrincipal,
        entity_id: &str,
        property_definition_id: uuid::Uuid,
    ) -> anyhow::Result<()> {
        use properties_core::PropertiesService as _;

        let entity_access_receipt =
            task_property_edit_receipt(self.entity_access_service.as_ref(), principal, entity_id)
                .await?;
        self.properties
            .attach_entity_property(&entity_access_receipt, property_definition_id)
            .await
            .map_err(Into::into)
    }

    async fn copy_task_properties(
        &self,
        from_task_id: &str,
        to_task_id: &str,
    ) -> anyhow::Result<()> {
        self.system_properties
            .copy_task_properties(from_task_id, to_task_id)
            .await
            .map_err(Into::into)
    }
}

/// No-op connection service
#[derive(Clone)]
pub struct NoOpConnectionService;

impl ConnectionService for NoOpConnectionService {
    async fn send_invalidation_event<'a, T: std::fmt::Debug + serde::Serialize + Send>(
        &self,
        _invalidation_event: connection_core::models::InvalidationEvent<'a, T>,
    ) -> Result<(), connection_core::models::ConnectionError> {
        Ok(())
    }

    async fn send_channel_message<'a>(
        &self,
        _users: &[MacroUserIdStr<'a>],
        _message_type: &str,
        _message: serde_json::Value,
    ) -> Result<(), connection_core::models::ConnectionError> {
        Ok(())
    }
}

/// No-op RTC client used by the call tool context — the AI read-only tools
/// never touch RTC, so token/egress methods bail rather than silently succeed.
#[derive(Clone)]
pub struct NoOpCallRtcClient;

impl CallRtcClient for NoOpCallRtcClient {
    async fn prepare_room(&self, room_name: &str) -> anyhow::Result<()> {
        self.create_room(room_name).await
    }
    async fn generate_guest_token(
        &self,
        _room_name: &str,
        _guest_id: call_core::meetings::GuestId,
        _display_name: &str,
    ) -> anyhow::Result<String> {
        anyhow::bail!("call RTC client not configured")
    }

    async fn remove_guest(
        &self,
        _room_name: &str,
        _guest_id: call_core::meetings::GuestId,
    ) -> anyhow::Result<()> {
        anyhow::bail!("call RTC client not configured")
    }

    async fn create_room(&self, _room_name: &str) -> anyhow::Result<()> {
        Ok(())
    }

    async fn delete_room(&self, _room_name: &str) -> anyhow::Result<()> {
        Ok(())
    }

    async fn list_rooms(&self) -> anyhow::Result<Vec<call_core::models::RtcRoom>> {
        Ok(Vec::new())
    }

    async fn generate_token<'a>(
        &self,
        _room_name: &str,
        _participant_identity: MacroUserIdStr<'a>,
    ) -> anyhow::Result<String> {
        anyhow::bail!("call RTC client not configured")
    }

    async fn list_live_participants(
        &self,
        _room_name: &str,
    ) -> anyhow::Result<Option<Vec<call_core::models::LiveCallParticipant>>> {
        anyhow::bail!("call RTC client not configured")
    }

    async fn generate_bot_token(
        &self,
        _room_name: &str,
        _bot_id: bot_id::BotId,
        _name: Option<String>,
    ) -> anyhow::Result<String> {
        anyhow::bail!("call RTC client not configured")
    }

    async fn remove_bot(&self, _room_name: &str, _bot_id: bot_id::BotId) -> anyhow::Result<()> {
        anyhow::bail!("call RTC client not configured")
    }

    async fn generate_named_token<'a>(
        &self,
        _room_name: &str,
        _participant_identity: MacroUserIdStr<'a>,
        _name: &str,
    ) -> anyhow::Result<String> {
        anyhow::bail!("call RTC client not configured")
    }

    async fn generate_program_token<'a>(
        &self,
        _room_name: &str,
        _participant_identity: MacroUserIdStr<'a>,
        _program: &str,
        _name: Option<String>,
    ) -> anyhow::Result<String> {
        anyhow::bail!("call RTC client not configured")
    }

    async fn build_voip_push_payloads<'a>(
        &self,
        _request: call_core::models::VoipPushPayloadRequest<'a>,
    ) -> Vec<(
        MacroUserIdStr<'static>,
        notification_core::models::apple::VoipPushPayload,
    )> {
        Vec::new()
    }

    async fn remove_participant<'a>(
        &self,
        _room_name: &str,
        _participant_identity: MacroUserIdStr<'a>,
    ) -> anyhow::Result<()> {
        Ok(())
    }

    async fn list_meeting_participants(
        &self,
        _room_name: &str,
    ) -> anyhow::Result<Option<Vec<call_core::meetings::MeetingRtcParticipant>>> {
        Ok(None)
    }

    async fn list_participant_identities(
        &self,
        _room_name: &str,
    ) -> anyhow::Result<Option<Vec<String>>> {
        Ok(Some(Vec::new()))
    }

    async fn start_room_composite_egress(
        &self,
        _room_name: &str,
        _s3_config: &EgressS3Config,
    ) -> anyhow::Result<String> {
        anyhow::bail!("call RTC client not configured")
    }

    async fn stop_egress(&self, _egress_id: &str) -> anyhow::Result<()> {
        Ok(())
    }

    fn receive_webhook(
        &self,
        _body: &str,
        _auth_token: &str,
    ) -> Result<CallWebhookEvent, CallError> {
        Err(CallError::Auth)
    }

    fn verify_access_token(
        &self,
        _token: &str,
    ) -> anyhow::Result<call_core::models::VerifiedRingToken> {
        anyhow::bail!("call RTC client not configured")
    }

    async fn dispatch_transcription_agent(&self, _room_name: &str) -> anyhow::Result<()> {
        Ok(())
    }

    async fn stop_transcription(&self, _room_name: &str) -> anyhow::Result<()> {
        Ok(())
    }

    async fn announce_recording_stopped(
        &self,
        _room_name: &str,
        _resume_failed: bool,
    ) -> anyhow::Result<()> {
        Ok(())
    }

    async fn announce_recording_resumed(
        &self,
        _room_name: &str,
        _consent_required: bool,
    ) -> anyhow::Result<()> {
        Ok(())
    }
}

/// No-op notification ingress used by the call tool context — reads never
/// push notifications.
#[derive(Clone)]
pub struct NoOpNotificationIngress;

impl notification_core::service::NotificationIngress for NoOpNotificationIngress {
    async fn send_notification<
        'a,
        T: notification_core::models::Notification + Clone + 'static,
        U: serde::Serialize + Send + Sync + 'static,
    >(
        &'a self,
        _req: notification_core::models::SendNotificationRequest<'a, T, U>,
    ) -> Result<
        Option<notification_core::models::NotificationResult<'a>>,
        rootcause::Report<notification_core::service::SendNotificationError>,
    > {
        Ok(None)
    }
}

/// No-op SNS endpoint manager used by AI notification tools.
///
/// The exposed AI tools list and update notifications. Updating notifications
/// can clear existing push notifications via the notification delivery queue,
/// but it does not create or mutate SNS platform endpoints. Device
/// registration APIs are not exposed through the AI toolset, so SNS endpoint
/// operations intentionally fail if called accidentally.
#[derive(Clone)]
pub struct NoOpSnsEndpointManager;

impl notification_core::ports::SnsEndpointManager for NoOpSnsEndpointManager {
    async fn create_platform_endpoint(
        &self,
        _platform_arn: &str,
        _token: &str,
    ) -> Result<String, rootcause::Report> {
        rootcause::bail!("SNS endpoint manager not configured for AI tools")
    }

    async fn get_endpoint_attributes(
        &self,
        _endpoint_arn: &str,
    ) -> Result<std::collections::HashMap<String, String>, rootcause::Report> {
        rootcause::bail!("SNS endpoint manager not configured for AI tools")
    }

    async fn set_endpoint_attributes(
        &self,
        _endpoint_arn: &str,
        _attributes: std::collections::HashMap<String, String>,
    ) -> Result<(), rootcause::Report> {
        rootcause::bail!("SNS endpoint manager not configured for AI tools")
    }

    async fn delete_endpoint(&self, _endpoint_arn: &str) -> Result<(), rootcause::Report> {
        rootcause::bail!("SNS endpoint manager not configured for AI tools")
    }
}

/// Notification delivery queue used by AI tools.
///
/// Most production contexts provide the real notification SQS queue so marking
/// notifications seen/done can clear mobile pushes. Some auxiliary binaries
/// that expose the shared tool context do not have a notification queue
/// configured; those can use `NoOp`, which still updates database state but
/// skips push-clearing delivery messages.
#[derive(Clone)]
pub enum ToolNotificationQueue {
    Sqs(notification_outbound::queue::SqsQueue),
    NoOp,
}

impl notification_core::ports::NotificationQueue for ToolNotificationQueue {
    async fn publish<'a, T: serde::Serialize + Send + Sync, U: serde::Serialize + Send + Sync>(
        &self,
        messages: Vec<notification_core::models::queue_message::QueueMessage<'a, T, U>>,
    ) -> Result<(), rootcause::Report> {
        match self {
            ToolNotificationQueue::Sqs(queue) => {
                notification_core::ports::NotificationQueue::publish(queue, messages).await
            }
            ToolNotificationQueue::NoOp => Ok(()),
        }
    }

    async fn receive_messages(
        &self,
    ) -> Result<Vec<notification_core::models::queue_message::RawQueueMessage>, rootcause::Report>
    {
        match self {
            ToolNotificationQueue::Sqs(queue) => {
                notification_core::ports::NotificationQueue::receive_messages(queue).await
            }
            ToolNotificationQueue::NoOp => Ok(Vec::new()),
        }
    }

    async fn delete_message(&self, receipt_handle: &str) -> Result<(), rootcause::Report> {
        match self {
            ToolNotificationQueue::Sqs(queue) => {
                notification_core::ports::NotificationQueue::delete_message(queue, receipt_handle)
                    .await
            }
            ToolNotificationQueue::NoOp => Ok(()),
        }
    }
}

/// Type alias for the entity access management service implementation used by AI tools
pub type ToolEntityAccessManagementService =
    entity_access_management_core::service::EntityAccessManagementServiceImpl<
        entity_access_management_outbound::PgRepository,
    >;

/// Type alias for the document service implementation used by AI tools
pub type ToolDocumentService = documents_core::service::DocumentServiceImpl<
    documents_outbound::pg_document_repo::PgDocumentRepo<PgBotsRepo>,
    documents_outbound::s3_upload_url::S3UploadUrlAdapter,
    TaskPropertiesAdapter,
    NoOpConnectionService,
    ToolEntityAccessManagementService,
    ToolForeignEntityService,
    ToolEventBroker,
    documents_outbound::clients::SyncServiceDocuments,
>;

/// Type alias for the entity access service implementation
pub type ToolEntityAccessService = entity_access_core::service::EntityAccessServiceImpl<
    entity_access_outbound::PgAccessRepository,
>;

/// Type alias for the document tool context
pub type ToolDocumentToolContext = DocumentToolContext<
    ToolDocumentService,
    ToolEntityAccessService,
    documents_outbound::editing_worker_client::ReqwestEditingWorkerClient,
    documents_outbound::adapters::ClientDocumentAdapters,
>;

/// Type alias for the discussion tool context.
pub type ToolMessageToolContext =
    messages_inbound::toolset::MessageToolContext<ToolEntityAccessService>;

/// Build the discussion tool context over the message service and access
/// checks the document tools comment through, so a host wires one message
/// service for every Discussion.
pub fn build_message_tool_context(documents: &ToolDocumentToolContext) -> ToolMessageToolContext {
    messages_inbound::toolset::MessageToolContext::new(
        documents.messages.clone(),
        documents.entity_access_service.clone(),
    )
    .with_actor(documents.actor)
}

/// Type alias for the foreign entity service implementation used by AI tools.
pub type ToolForeignEntityService = ForeignEntityServiceImpl<PgForeignEntityRepo>;

/// Type alias for the GitHub pull request service used by AI tools.
pub type ToolGithubPullRequestService =
    GithubPullRequestServiceImpl<ToolForeignEntityService, PgGithubPullRequestRepo>;

/// Type alias for the soup service implementation
pub type ToolSoupService = SoupImpl<
    soup_outbound::pg_soup_repo::PgSoupRepo,
    ToolFrecencyService,
    email_core::ports::ReadonlyEmailPreviewAdapter<ToolEmailService>,
    ToolCommsService,
    ToolCallRecordQueryService,
    crm_core::service::NoOpCrmService,
    ToolGithubPullRequestService,
>;

/// No-op notification service for properties (tools don't send assignment notifications)
#[derive(Clone)]
pub struct NoOpNotificationService;

impl properties_core::NotificationService for NoOpNotificationService {
    type Err = anyhow::Error;

    async fn send_task_assigned<'a>(
        &self,
        _notification: properties_core::model::TaskAssignedNotification<'a>,
    ) -> Result<(), Self::Err> {
        Ok(())
    }
}

/// Type alias for the system properties service implementation used by AI tools.
pub type ToolSystemPropertiesService = SystemPropertiesServiceImpl<PgSystemPropertiesRepository>;

/// Type alias for the properties service implementation used by AI tools
pub type ToolPropertiesService = properties_core::PropertiesServiceImpl<
    properties_outbound::properties_pg_repo::PropertiesPgRepo,
    properties_outbound::permission_service::PermissionServiceImpl<ToolEntityAccessService>,
    NoOpNotificationService,
    MaybeToolEventBroker,
>;

/// Imported-document property enrichment backed by the AI tool host's Properties service.
pub type ToolDocumentPropertiesApplicator =
    import_outbound::document_properties::DocumentPropertiesApplicator<ToolPropertiesService>;

/// Type alias for the properties tool context
pub type ToolPropertiesToolContext =
    PropertiesToolContext<ToolPropertiesService, ToolEntityAccessService>;

/// Build the properties service shared by the properties tools and task adapter.
pub fn build_properties_service(
    pool: sqlx::PgPool,
    entity_access_service: Arc<ToolEntityAccessService>,
) -> Arc<ToolPropertiesService> {
    properties_service_with_events(
        pool,
        entity_access_service,
        MaybeToolEventBroker::NoOp(Default::default()),
    )
}

/// Build canonical property tools with committed changes published to activity.
pub fn build_properties_service_with_broker(
    pool: sqlx::PgPool,
    entity_access_service: Arc<ToolEntityAccessService>,
    broker: ToolEventBroker,
) -> Arc<ToolPropertiesService> {
    properties_service_with_events(
        pool,
        entity_access_service,
        MaybeToolEventBroker::Real(broker),
    )
}

fn properties_service_with_events(
    pool: sqlx::PgPool,
    entity_access_service: Arc<ToolEntityAccessService>,
    broker: MaybeToolEventBroker,
) -> Arc<ToolPropertiesService> {
    Arc::new(
        properties_core::PropertiesServiceImpl::new(
            properties_outbound::properties_pg_repo::PropertiesPgRepo::new(pool.clone()),
            Some(
                properties_outbound::permission_service::PermissionServiceImpl::new(
                    pool.clone(),
                    entity_access_service,
                ),
            ),
            Some(NoOpNotificationService),
        )
        .with_agent_assignees(Arc::new(
            bots_core::assignee_agents::BotRepoAgentAssignees::new(
                bots_outbound::pg_bots_repo::PgBotsRepo::new(pool.clone()),
            ),
        ))
        .with_initiative_assignees(Arc::new(project_outbound::InitiativeAssigneeAdapter::new(
            project_outbound::PgInitiativeRepo::new(pool),
        )))
        .with_event_broker(broker),
    )
}

/// Build the real task properties adapter used by document creation tools.
pub fn build_task_properties_adapter(
    pool: sqlx::PgPool,
    properties: Arc<ToolPropertiesService>,
    entity_access_service: Arc<ToolEntityAccessService>,
) -> TaskPropertiesAdapter {
    TaskPropertiesAdapter {
        system_properties: Arc::new(SystemPropertiesServiceImpl::new(
            PgSystemPropertiesRepository::new(pool),
        )),
        properties,
        entity_access_service,
    }
}

/// Build a properties tool context from shared domain and access services.
pub fn build_properties_tool_context(
    properties: Arc<ToolPropertiesService>,
    entity_access_service: Arc<ToolEntityAccessService>,
) -> ToolPropertiesToolContext {
    PropertiesToolContext {
        service: properties,
        entity_access_service,
        actor: bot_id::MACRO_AI_BOT_ID,
        whole_days: Arc::new(properties_core::ports::WholeDayDatesOff),
    }
}

/// Type alias for the email tool context
pub type ToolEmailToolContext = EmailToolContext<
    ToolUserEmailService,
    email_core::ports::NoOpGmailTokenProvider,
    entity_access_core::service::EntityAccessServiceImpl<
        entity_access_outbound::PgAccessRepository,
    >,
>;

/// Type alias for the call service implementation used by AI tools.
/// Wired with NoOp RTC/connection/notification clients and no recording
/// storage — the AI tools are read-only, so those capabilities are never
/// exercised.
pub type ToolCallService = CallServiceImpl<
    PgCallRepo,
    NoOpCallRtcClient,
    NoOpConnectionService,
    ToolEntityAccessService,
    NoOpNotificationIngress,
    Option<S3RecordingStorage>,
>;

/// Type alias for the read-only call record query service.
pub type ToolCallRecordQueryService = CallRecordQueryServiceImpl<PgCallRepo>;

/// Type alias for the call tool context
pub type ToolCallToolContext = CallToolContext<ToolCallService, ToolEntityAccessService>;

/// Type alias for the notification reader service used by AI tools.
pub type ToolNotificationService = notification_core::service::NotificationReaderService<
    notification_outbound::repository::DbNotificationRepository<sqlx::PgPool>,
    ToolNotificationQueue,
    NoOpSnsEndpointManager,
>;

/// Type alias for the notification tool context.
pub type ToolNotificationToolContext = NotificationToolContext<ToolNotificationService>;

/// Type alias for the user's per-item notification mute and snooze tool context.
pub type ToolItemNotificationPreferenceToolContext =
    notification_inbound::ai_tool::ItemNotificationPreferenceToolContext<
        notification_outbound::item_preferences::PgItemNotificationPreferenceRepository,
    >;

/// Build the per-item notification preference tool context.
pub fn build_item_notification_preference_tool_context(
    pool: sqlx::PgPool,
) -> ToolItemNotificationPreferenceToolContext {
    notification_inbound::ai_tool::ItemNotificationPreferenceToolContext::new(
        notification_outbound::item_preferences::PgItemNotificationPreferenceRepository(pool),
    )
}

/// Table-changed fan-out for AI tool hosts, the databases crate's publisher.
pub use databases_outbound::gateway_event_publisher::MaybeGatewayTableEventPublisher as ToolTableEventPublisher;

/// Type alias for the databases service implementation used by AI tools:
/// the same port implementations the HTTP surface runs on.
pub type ToolDatabasesService = databases_outbound::wiring::PgDatabasesService<
    ToolTableEventPublisher,
    MaybeToolEventBroker,
    ToolEntityAccessService,
>;

/// Type alias for the databases tool context.
pub type ToolDatabasesToolContext =
    DatabasesToolContext<ToolDatabasesService, ToolEntityAccessService>;

/// Build the databases tool context: `events` reaches open clients, `broker`
/// the acting user's activity feed.
pub fn build_databases_tool_context(
    pool: sqlx::PgPool,
    entity_access_service: Arc<ToolEntityAccessService>,
    events: ToolTableEventPublisher,
    broker: MaybeToolEventBroker,
) -> ToolDatabasesToolContext {
    DatabasesToolContext::new(
        databases_outbound::wiring::build_service(
            pool,
            entity_access_service.clone(),
            events,
            broker,
        ),
        entity_access_service,
    )
}

/// The contacts the SQL tools read `macro.people` from: the legacy graph or
/// the list-aware tables, by the session user's `contacts-list-reads` flag.
/// Reads only, so nothing is ever invalidated through a notifier.
pub type ToolContactsService = FlaggedContactReads<
    ContactsDomainService<DbContactsRepository, Option<ConnectionGatewayNotifier>>,
    DbContactsRepository,
    feature_flags_outbound::FeatureFlagsClient,
>;

/// Type alias for the SQL tools' context: SQL over the same databases
/// service the schema tools use, reading rows through Soup.
pub type ToolDatabasesSqlToolContext = DatabasesSqlToolContext<
    ToolDatabasesService,
    ToolEntityAccessService,
    ToolSoupService,
    ToolContactsService,
>;

/// The SQL tools' context with access capped at view, for document answers:
/// the same QueryDatabase, whose writes the access check refuses.
pub type ToolViewOnlyDatabasesSqlToolContext = DatabasesSqlToolContext<
    ToolDatabasesService,
    ViewOnlyAccess<ToolEntityAccessService>,
    ToolSoupService,
    ToolContactsService,
>;

/// Build the SQL tools' context over the schema tools' databases service
/// and entity access, and the host's Soup. `flags` selects each user's
/// `macro.people` reads; without a provider every user reads the legacy graph.
pub fn build_databases_sql_tool_context(
    databases: &ToolDatabasesToolContext,
    soup_service: Arc<ToolSoupService>,
    pool: sqlx::PgPool,
    flags: Option<feature_flags_outbound::FeatureFlagsClient>,
) -> ToolDatabasesSqlToolContext {
    let hydrator = Arc::new(
        databases_outbound::pg_entity_property_hydrator::PgEntityPropertyHydrator::new(
            pool.clone(),
        ),
    );
    DatabasesSqlToolContext::new(
        DatabasesSql::new(
            databases.service.clone(),
            databases.entity_access_service.clone(),
            soup_service,
            Arc::new(FlaggedContactReads::new(
                Arc::new(ContactsDomainService {
                    repository: DbContactsRepository::new(pool.clone()),
                    notifier: None,
                }),
                Arc::new(DbContactsRepository::new(pool)),
                ContactListReads::optional(flags),
            )),
        )
        .with_entity_property_hydrator(hydrator),
    )
}

/// Type alias for the chat service implementation used by AI tools.
/// Uses an empty toolset — the read-only tool never invokes tool execution.
pub type ToolChatService =
    ChatServiceImpl<PgChatRepo<PgBotsRepo>, (), ToolEntityAccessManagementService>;

/// Type alias for the project service implementation used by AI tools.
/// Upload, content-hash, and search-cleanup ports are unwired — project
/// tools only create, read, and move projects, never run upload or purge
/// flows.
pub type ToolProjectService = folder_core::service::ProjectServiceImpl<
    folder_outbound::PgProjectRepo<PgBotsRepo>,
    folder_core::ports::UnavailableProjectUploadUrlPort,
    folder_core::ports::UnavailableBulkUploadRequestPort,
    folder_core::ports::UnavailableShaCounterPort,
    ToolEntityAccessManagementService,
    folder_core::ports::UnavailableProjectSearchIndexer,
    folder_core::ports::UnavailableFiledItemsUnfiler,
    ToolEventBroker,
>;

/// Type alias for the project tool context. Move dispatch uses the same
/// domain services the other tool contexts run on, so moves fire the same
/// events and side effects as the REST/GraphQL paths.
pub type ToolProjectToolContext = ProjectToolContext<
    ToolProjectService,
    ToolEntityAccessService,
    ToolDocumentService,
    ToolUserEmailService,
    ToolDatabasesService,
>;

/// Build the project tool context from shared domain and access services.
/// The move services must be the same instances the document, email and
/// databases tool contexts run on so mutations share their side-effect wiring.
pub fn build_project_tool_context(
    pool: sqlx::PgPool,
    macro_event_broker: ToolEventBroker,
    entity_access_service: Arc<ToolEntityAccessService>,
    document_service: Arc<ToolDocumentService>,
    email_service: Arc<ToolUserEmailService>,
    databases_service: Arc<ToolDatabasesService>,
) -> ToolProjectToolContext {
    let project_service = folder_core::service::ProjectServiceImpl::new(
        folder_outbound::PgProjectRepo::new(
            pool.clone(),
            OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(pool.clone()))),
        ),
        folder_core::ports::UnavailableProjectUploadUrlPort,
        folder_core::ports::UnavailableBulkUploadRequestPort,
        folder_core::ports::UnavailableShaCounterPort,
        entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
            entity_access_management_outbound::PgRepository::new(pool),
        ),
        folder_core::ports::UnavailableProjectSearchIndexer,
        folder_core::ports::UnavailableFiledItemsUnfiler,
        None,
        macro_event_broker,
    );
    ProjectToolContext::new(
        Arc::new(project_service),
        entity_access_service,
        document_service,
        email_service,
        databases_service,
    )
}

/// Type alias for the favorites service used by AI tools and soup's
/// favorites-only filter.
pub type ToolFavoritesService = favorites_core::service::FavoritesServiceImpl<
    favorites_outbound::pg_favorites_repo::PgFavoritesRepo,
>;

/// Type alias for the favorites tool context.
pub type ToolFavoritesToolContext = favorites_inbound::toolset::FavoritesToolContext<
    favorites_core::mutation_service::FavoritesMutationServiceImpl<
        ToolFavoritesService,
        ToolEntityAccessService,
    >,
>;

/// Build the favorites service shared by the favorites tools and soup.
pub fn build_favorites_service(pool: sqlx::PgPool) -> Arc<ToolFavoritesService> {
    Arc::new(favorites_core::service::FavoritesServiceImpl::new(
        favorites_outbound::pg_favorites_repo::PgFavoritesRepo::new(pool),
    ))
}

/// Build the favorites tool context, authorizing favorites with the same
/// entity access service as the other tools.
pub fn build_favorites_tool_context(
    favorites: Arc<ToolFavoritesService>,
    entity_access_service: Arc<ToolEntityAccessService>,
) -> ToolFavoritesToolContext {
    favorites_inbound::toolset::FavoritesToolContext::new(Arc::new(
        favorites_core::mutation_service::FavoritesMutationServiceImpl::new(
            favorites,
            entity_access_service,
        ),
    ))
}

/// Type alias for the chat tool context
pub type ToolChatToolContext = ChatToolContext<ToolChatService, ToolEntityAccessService>;

/// What an imported document holds.
pub(crate) enum ImportedContent {
    /// Macro markdown.
    Markdown(String),
    /// A Notion page, converted by lexical-service.
    Notion(documents_core::notion_markdown::NotionMarkdown),
}

/// Creates the Macro entities the import pipeline's fixed mapping calls for
/// (linear → task, notion → md, slack → channel), reusing the same document
/// creator and channel service the other AI tools run on. Task system
/// properties (status, priority, due date, assignee) and channel teammate
/// invites are applied best-effort — an enrichment that fails never fails
/// the import itself.
#[derive(Clone)]
pub struct ToolEntityCreator {
    /// Internal link-only editing for newly imported markdown.
    pub notion_link_editor: Option<crate::import_workspace::NotionLinkEditor>,
    /// Backend-owned document creation use case (shared with document tools).
    pub document_creator: documents_inbound::toolset::DocumentToolCreator<
        ToolDocumentService,
        documents_outbound::adapters::ClientDocumentAdapters,
    >,
    /// Team lookup so imported tasks get the user's team task numbering.
    pub entity_access_service: Arc<ToolEntityAccessService>,
    /// Channel creation service.
    pub channel_service: Arc<ToolChannelMessagesService>,
    /// Task system-property writes (status / priority / due date / assignees).
    pub task_properties: TaskPropertiesAdapter,
    /// Notion document property and tag enrichment.
    pub document_properties: ToolDocumentPropertiesApplicator,
    /// Team roster lookups, to resolve source-tool emails to teammates.
    pub team_repository: Arc<ToolTeamService>,
    /// Project lifecycle for reviewed issue tracker imports.
    pub initiative_service: Arc<ToolInitiativeService>,
    /// Folder creation for workspace imports (shared with project tools).
    pub project_service: Arc<ToolProjectService>,
    /// Database creation and writes for workspace imports (shared with
    /// database tools).
    pub databases_service: Arc<ToolDatabasesService>,
    /// Team sharing of documents workspace imports write (shared with
    /// document tools).
    pub document_service: Arc<ToolDocumentService>,
}

/// Build imported metadata before any document creation side effect.
fn imported_document_metadata(
    name: &str,
    visibility: import_core::ports::ImportVisibility,
) -> documents_core::create::NewDocumentMetadataBuilder {
    let metadata = documents_core::create::NewDocumentMetadata::builder(name);
    match imported_link_share(visibility) {
        permissions_types::share_permission::InitialLinkShare::Exact(state) => {
            metadata.initial_link_share(state)
        }
        permissions_types::share_permission::InitialLinkShare::EntityDefault => metadata,
    }
}

/// Translate the reviewed import policy into an exact link override when needed.
pub(crate) fn imported_link_share(
    visibility: import_core::ports::ImportVisibility,
) -> permissions_types::share_permission::InitialLinkShare {
    match visibility {
        import_core::ports::ImportVisibility::Personal => {
            permissions_types::share_permission::InitialLinkShare::Exact(
                permissions_types::share_permission::LinkShareState::Off,
            )
        }
        import_core::ports::ImportVisibility::Shared => {
            permissions_types::share_permission::InitialLinkShare::EntityDefault
        }
    }
}

impl ToolEntityCreator {
    pub(crate) fn creation_principal(
        user: &MacroUserIdStr<'static>,
    ) -> model_owner::CreationPrincipal {
        model_owner::CreationPrincipal::BotForUser {
            bot: bot_id::MACRO_AI_BOT_ID,
            user: user.clone(),
        }
    }

    /// Require `user` to hold edit access on `folder`, as the project and
    /// document tools do before creating inside one.
    pub(crate) async fn authorize_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        folder: uuid::Uuid,
    ) -> anyhow::Result<()> {
        self.entity_access_service
            .generate_entity_access_receipt::<EditAccessLevel>(
                user,
                None,
                &folder.to_string(),
                entity_kind::EntityType::Project,
            )
            .await
            .map_err(|error| anyhow::anyhow!("no edit access to folder {folder}: {error:?}"))?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn create_doc(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Option<uuid::Uuid>,
        name: &str,
        content: ImportedContent,
        subtype: documents_core::create::MarkdownSubtype,
        folder: Option<uuid::Uuid>,
        dates: Option<import_core::ports::SourceDates>,
        visibility: import_core::ports::ImportVisibility,
    ) -> anyhow::Result<documents_core::create::CreatedDocument> {
        use std::str::FromStr as _;
        let mut metadata = imported_document_metadata(name, visibility);
        if let Some(id) = id {
            metadata = metadata.id(id);
        }
        if let Some(dates) = dates {
            metadata = metadata
                .created_at(dates.created)
                .updated_at(dates.last_edited);
        }
        if let Some(folder) = folder {
            self.authorize_folder(user, folder).await?;
            metadata = metadata.project_id(folder);
        }
        let ai_for_user = Self::creation_principal(user);
        let created = match content {
            ImportedContent::Markdown(markdown) => {
                let document =
                    documents_core::create::NewPlainTextDocument::builder(metadata.build())
                        .file_type(
                            shared_types::document::FileType::from_str("md")
                                .expect("md is a valid file type"),
                        )
                        .text(markdown)
                        .markdown_subtype(subtype)
                        .build()?;
                self.document_creator
                    .create_plain_text(&ai_for_user, document)
                    .await?
            }
            ImportedContent::Notion(notion) => {
                self.document_creator
                    .create_notion_markdown(
                        &ai_for_user,
                        documents_core::create::NewNotionDocument {
                            metadata: metadata.build(),
                            notion,
                            subtype,
                        },
                    )
                    .await?
            }
        };
        Ok(created)
    }

    /// The user's team id (when they have one) and its member ids.
    pub(crate) async fn team_roster(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> (Option<uuid::Uuid>, Vec<MacroUserIdStr<'static>>) {
        use teams_core::team_repo::TeamRepository as _;
        let team_id = match self.entity_access_service.get_user_team(user).await {
            Ok(team) => team.map(|team| team.team_id),
            Err(e) => {
                // The user id is an email: never logged.
                tracing::warn!(error = ?e, "failed to get user's team");
                None
            }
        };
        let Some(team_id) = team_id else {
            return (None, Vec::new());
        };
        match self.team_repository.get_team_members(&team_id).await {
            Ok(members) => (
                Some(team_id),
                members
                    .into_iter()
                    .map(|member| macro_user_id::cowlike::CowLike::into_owned(member.user_id))
                    .collect(),
            ),
            Err(e) => {
                tracing::warn!(%team_id, error = ?e, "failed to list team members");
                (Some(team_id), Vec::new())
            }
        }
    }

    /// Create an imported task (with `id` when given), in `folder` when
    /// given, numbered within the user's team and shared with it when
    /// `share_with_team`, then apply its properties best-effort.
    #[expect(
        clippy::too_many_arguments,
        reason = "a task carries its id, content, properties, folder, dates and sharing"
    )]
    pub(crate) async fn create_imported_task(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Option<uuid::Uuid>,
        name: &str,
        content: ImportedContent,
        properties: &import_core::ports::ImportedTaskProperties,
        folder: Option<uuid::Uuid>,
        dates: Option<import_core::ports::SourceDates>,
        share_with_team: bool,
        visibility: import_core::ports::ImportVisibility,
    ) -> anyhow::Result<import_core::ports::CreatedImportTask> {
        // Same team resolution as the CreateDocument tool, so imported tasks
        // number correctly within the user's team; the roster doubles as the
        // assignee-email lookup. A teamless user gets a private task.
        let (team_id, roster) = self.team_roster(user).await;
        let subtype = documents_core::create::MarkdownSubtype::Task {
            property_values: None,
            pinned_property_definition_ids: None,
            share_with_team: share_with_team && team_id.is_some(),
            team_id,
        };
        let task_id = self
            .create_doc(user, id, name, content, subtype, folder, dates, visibility)
            .await?
            .document_id()
            .to_owned();
        let notice = self
            .apply_task_properties(user, &task_id, properties, &roster, visibility)
            .await;
        Ok(import_core::ports::CreatedImportTask {
            id: task_id,
            notice,
        })
    }

    /// Create an imported markdown document, in `folder` when given and with
    /// its source's `dates` when known, then apply its properties best-effort.
    #[expect(
        clippy::too_many_arguments,
        reason = "an imported document carries its id, name, content, properties, folder and dates"
    )]
    pub(crate) async fn create_imported_document(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Option<uuid::Uuid>,
        name: &str,
        notion: documents_core::notion_markdown::NotionMarkdown,
        properties: &import_core::ports::ImportedDocumentProperties,
        folder: Option<uuid::Uuid>,
        dates: Option<import_core::ports::SourceDates>,
        visibility: import_core::ports::ImportVisibility,
    ) -> anyhow::Result<import_core::ports::CreatedImportDocument> {
        let created = self
            .create_doc(
                user,
                id,
                name,
                ImportedContent::Notion(notion),
                documents_core::create::MarkdownSubtype::Note,
                folder,
                dates,
                visibility,
            )
            .await?;
        let document_id = created.document_id().to_owned();
        let link_revision = match (id, &self.notion_link_editor, created.initial_snapshot()) {
            (Some(_), Some(editor), Some(snapshot)) => editor.initial_revision(snapshot).await,
            _ => None,
        };
        let output = import_core::ports::CreatedImportDocument {
            id: document_id.clone(),
            link_revision,
        };
        let access = match self
            .entity_access_service
            .generate_entity_access_receipt::<EditAccessLevel>(
                user,
                None,
                &document_id,
                entity_kind::EntityType::Document,
            )
            .await
        {
            Ok(access) => access,
            Err(error) => {
                tracing::warn!(
                    document_id,
                    error = ?error,
                    "failed to authorize imported document properties"
                );
                return Ok(output);
            }
        };
        self.document_properties
            .apply(user, &access, &document_id, properties)
            .await;
        Ok(output)
    }

    /// Apply imported task properties best-effort: each one logs and is
    /// skipped on failure so a bad label or unknown assignee never sinks
    /// the import.
    pub(crate) async fn apply_task_properties(
        &self,
        user: &MacroUserIdStr<'static>,
        task_id: &str,
        properties: &import_core::ports::ImportedTaskProperties,
        roster: &[MacroUserIdStr<'static>],
        visibility: import_core::ports::ImportVisibility,
    ) -> Option<import_core::ports::TaskImportNoticeReason> {
        use properties_types::api::requests::SetPropertyValue;
        use system_properties_core::model::SystemPropertyKey;

        let principal = Self::creation_principal(user);

        if let Some(status) = properties.status.as_deref()
            && let Err(e) = self
                .task_properties
                .system_properties
                .update_task_status(task_id, status)
                .await
        {
            tracing::warn!(task_id, status, error = ?e, "failed to set imported task status");
        }

        if let Some(priority) = properties.priority.as_deref() {
            let option = match priority {
                "Low" => Some(PriorityOption::Low),
                "Medium" => Some(PriorityOption::Medium),
                "High" => Some(PriorityOption::High),
                "Urgent" => Some(PriorityOption::Urgent),
                _ => None,
            };
            match option {
                Some(option) => {
                    if let Err(e) = self
                        .task_properties
                        .set_entity_property(
                            &principal,
                            task_id,
                            SystemPropertyKey::Priority.uuid(),
                            Some(SetPropertyValue::SelectOption {
                                option_id: option.uuid(),
                            }),
                        )
                        .await
                    {
                        tracing::warn!(task_id, priority, error = ?e, "failed to set imported task priority");
                    }
                }
                None => tracing::warn!(task_id, priority, "unknown imported task priority label"),
            }
        }

        if let Some(due_date) = properties.due_date.as_deref() {
            match chrono::NaiveDate::parse_from_str(due_date, "%Y-%m-%d") {
                Ok(date) => {
                    let value = date.and_time(chrono::NaiveTime::MIN).and_utc();
                    if let Err(e) = self
                        .task_properties
                        .set_entity_property(
                            &principal,
                            task_id,
                            SystemPropertyKey::DueDate.uuid(),
                            Some(SetPropertyValue::Date {
                                value,
                                has_time: false,
                                time_zone: None,
                            }),
                        )
                        .await
                    {
                        tracing::warn!(task_id, due_date, error = ?e, "failed to set imported task due date");
                    }
                }
                Err(e) => {
                    tracing::warn!(task_id, due_date, error = ?e, "unparseable imported task due date");
                }
            }
        }

        match self
            .apply_task_assignee(
                user,
                task_id,
                properties.assignee_email.as_deref(),
                roster,
                visibility,
            )
            .await
        {
            Ok(notice) => notice,
            Err(error) => {
                tracing::warn!(task_id, error = ?error, "failed to set imported task assignee");
                None
            }
        }
    }

    /// Apply only the assignee, sharing the same visibility policy with strict retries.
    pub(crate) async fn apply_task_assignee(
        &self,
        user: &MacroUserIdStr<'static>,
        task_id: &str,
        email: Option<&str>,
        roster: &[MacroUserIdStr<'static>],
        visibility: import_core::ports::ImportVisibility,
    ) -> anyhow::Result<Option<import_core::ports::TaskImportNoticeReason>> {
        use properties_types::api::requests::SetPropertyValue;
        use system_properties_core::model::SystemPropertyKey;
        let Some(assignee) = email.and_then(|email| {
            roster
                .iter()
                .find(|member| member.email_str().eq_ignore_ascii_case(email))
        }) else {
            return Ok(None);
        };
        if let Some(notice) = visibility.task_assignee_notice(user, assignee) {
            return Ok(Some(notice));
        }
        let reference = properties_types::EntityReference::new(
            assignee.as_ref().to_string(),
            properties_types::EntityType::User,
        );
        self.task_properties
            .set_entity_property(
                &Self::creation_principal(user),
                task_id,
                SystemPropertyKey::Assignees.uuid(),
                Some(SetPropertyValue::MultiEntityReference {
                    references: vec![reference],
                }),
            )
            .await?;
        Ok(None)
    }
}

/// The entity-access type an import from `source` is recorded as. Linear,
/// Jira and Asana issues become tasks, which are documents.
fn imported_entity_type(source: import_core::models::ImportSource) -> entity_kind::EntityType {
    use import_core::models::ImportSource;
    match source {
        ImportSource::Linear
        | ImportSource::Jira
        | ImportSource::Asana
        | ImportSource::Clickup
        | ImportSource::Notion => entity_kind::EntityType::Document,
        ImportSource::Slack => entity_kind::EntityType::Channel,
        ImportSource::Hubspot | ImportSource::Attio => entity_kind::EntityType::CrmCompany,
        ImportSource::GoogleDrive => entity_kind::EntityType::Document,
    }
}

/// Whether an access-check failure means the caller cannot see the entity,
/// as opposed to the check itself failing. A malformed id names nothing the
/// caller can see, so it is refused too.
pub(crate) fn refuses_view(error: &entity_access_core::models::AccessError) -> bool {
    use entity_access_core::models::AccessError;
    matches!(
        error,
        AccessError::Unauthorized
            | AccessError::UnauthorizedWithMessage(_)
            | AccessError::NotFound(_)
            | AccessError::BadRequest(_)
    )
}

impl import_core::ports::EntityCreator for ToolEntityCreator {
    async fn can_view(
        &self,
        user: &MacroUserIdStr<'static>,
        source: import_core::models::ImportSource,
        entity_id: &str,
    ) -> anyhow::Result<bool> {
        match self
            .entity_access_service
            .generate_entity_access_receipt::<ViewAccessLevel>(
                user,
                None,
                entity_id,
                imported_entity_type(source),
            )
            .await
        {
            Ok(_) => Ok(true),
            Err(error) if refuses_view(&error) => Ok(false),
            Err(error) => Err(anyhow::Error::new(error).context(format!(
                "could not check access to imported entity {entity_id}"
            ))),
        }
    }

    async fn create_task(
        &self,
        user: &MacroUserIdStr<'static>,
        name: &str,
        markdown: &str,
        properties: &import_core::ports::ImportedTaskProperties,
    ) -> anyhow::Result<String> {
        self.create_imported_task(
            user,
            None,
            name,
            ImportedContent::Markdown(markdown.to_string()),
            properties,
            None,
            None,
            // Single tracked tasks (Linear) are shared with the team, as
            // tasks the user makes are.
            true,
            import_core::ports::ImportVisibility::Shared,
        )
        .await
        .map(|created| created.id)
    }

    async fn create_notion_document(
        &self,
        user: &MacroUserIdStr<'static>,
        name: &str,
        notion_markdown: &str,
        links: &import_core::ports::NotionLinks,
        properties: &import_core::ports::ImportedDocumentProperties,
    ) -> anyhow::Result<String> {
        self.create_imported_document(
            user,
            None,
            name,
            crate::import_workspace::notion_markdown(notion_markdown, links),
            properties,
            None,
            None,
            import_core::ports::ImportVisibility::Shared,
        )
        .await
        .map(|document| document.id)
    }

    async fn create_channel(
        &self,
        user: &MacroUserIdStr<'static>,
        name: &str,
        target: &import_core::models::ImportTargetReservation,
        participant_emails: &[String],
    ) -> anyhow::Result<uuid::Uuid> {
        let (_, roster) = self.team_roster(user).await;
        crate::import_channels::create_channel(
            self.channel_service.as_ref(),
            user,
            name,
            target,
            participant_emails,
            &roster,
        )
        .await
    }
}

/// Type alias for the import service implementation used by AI tools.
pub type ToolImportService = import_core::service::ImportServiceImpl<
    import_outbound::pg_import_repo::PgImportRepo,
    integrations_core::mcp_runtime::Connectors,
    ToolEntityCreator,
    import_outbound::mcp_slack_source::McpSlackSource<integrations_core::mcp_runtime::Connectors>,
    import_notion_outbound::connected::ConnectedNotion<integrations_core::mcp_runtime::Connectors>,
>;

/// Type alias for the import tool context, wired by hosts with connector access.
pub type ToolImportToolContext = import_core::toolset::ImportToolContext<ToolImportService>;

/// The acting user's own activity, as `GET /activity` serves it.
pub type ToolActivityReadService = activity_core::ActivityReadService<
    activity_core::visible_reads::VisibleActivityReads<
        activity_outbound::pg_activity_repo::PgActivityRepo,
        activity_outbound::entity_access_audience::EntityAccessActivityAudience<
            ToolEntityAccessService,
        >,
    >,
>;

pub fn build_activity_read_service(
    pool: sqlx::PgPool,
    properties: Arc<ToolPropertiesService>,
    entity_access_service: Arc<ToolEntityAccessService>,
) -> Arc<ToolActivityReadService> {
    Arc::new(
        activity_core::ActivityReadService::new(
            activity_core::visible_reads::VisibleActivityReads::new(
                activity_outbound::pg_activity_repo::PgActivityRepo::new(pool),
                activity_outbound::entity_access_audience::EntityAccessActivityAudience::new(
                    entity_access_service.clone(),
                ),
                properties.clone(),
            ),
        )
        .with_metadata_resolver(ToolActivityMetadataResolver::new(
            properties,
            entity_access_service,
        )),
    )
}

pub use routines_inbound::RoutineToolContext;

/// Build the routine client from standard service URL and auth configuration.
pub fn build_routine_tool_context() -> anyhow::Result<RoutineToolContext> {
    Ok(RoutineToolContext {
        service: Some(routines_outbound::RoutineClient::new(
            service_urls::ScheduledActionServiceUrl::new()?.as_ref(),
            &macro_auth::InternalApiKey::new()?,
        )?),
    })
}

#[cfg(any(test, feature = "test-support"))]
pub fn no_op_schedule_context() -> RoutineToolContext {
    RoutineToolContext::default()
}

/// The full service context containing all API clients.
/// Individual tools should extract only the clients they need via `FromRef`.
#[derive(Clone, FromRef)]
pub struct ToolServiceContext {
    /// Private explicit memory edits and current-team activity reads.
    pub memory_tool_context: crate::memory::ToolMemoryContext,
    /// Read-only discovery of connectors the caller has not yet authorized.
    pub connector_tool_context: ToolConnectorToolContext,
    pub search_service_client: Arc<dyn document_storage_rpc::DynSearch>,
    pub soup_service: Arc<ToolSoupService>,
    pub email_service: Arc<ToolEmailService>,
    #[from_ref(skip)]
    pub activity_service: Arc<ToolActivityReadService>,
    #[from_ref(skip)]
    pub document_tool_context: ToolDocumentToolContext,
    #[from_ref(skip)]
    pub image_generation_tool_context: ToolImageGenerationToolContext,
    /// Shared cognition-backed generation and decisions, attributed per request.
    pub cognition_tool_context: ToolCognitionToolContext,
    pub properties_tool_context: ToolPropertiesToolContext,
    pub email_tool_context: ToolEmailToolContext,
    pub call_tool_context: ToolCallToolContext,
    pub calendar_tool_context: ToolCalendarToolContext,
    pub team_calendar_tool_context: ToolTeamCalendarToolContext,
    pub booking_link_tool_context: ToolBookingLinkToolContext,
    /// Calendar-service-backed booking administration.
    pub booking_management_tool_context: ToolBookingManagementToolContext,
    pub notification_tool_context: ToolNotificationToolContext,
    /// The user's own per-item notification mutes and snoozes.
    pub item_notification_preference_tool_context: ToolItemNotificationPreferenceToolContext,
    pub databases_tool_context: ToolDatabasesToolContext,
    pub forms_tool_context: ToolFormsToolContext,
    pub databases_sql_tool_context: ToolDatabasesSqlToolContext,
    /// Import staging/tracking tools. `unwired` in hosts that can't build
    /// the import service — calls there fail with a clear error.
    pub import_tool_context: ToolImportToolContext,
    /// Built per-request via a manual `FromRef` below so it can carry the
    /// running chat's id — the derive's field-clone would freeze it at
    /// startup with no chat id set.
    #[from_ref(skip)]
    pub chat_tool_context: ToolChatToolContext,
    pub channel_tool_context: ToolChannelToolContext,
    /// Direct uploads of channel images and videos; exposed to MCP clients only.
    pub channel_media_upload_tool_context: ToolChannelMediaUploadToolContext,
    pub bot_tool_context: ToolBotToolContext,
    pub coding_agent_tool_context: ToolCodingAgentToolContext,
    /// Authorized agent-session conversation reads.
    pub read_agent_session_context: ToolReadAgentSessionContext,
    pub project_tool_context: ToolProjectToolContext,
    /// Favorite toggles; the same favorites back `soup_service`'s favorites filter.
    pub favorites_tool_context: ToolFavoritesToolContext,
    /// The Discussion of any item: the same message service the document
    /// tools comment through.
    pub message_tool_context: ToolMessageToolContext,
    /// Native task project lifecycle, properties, sharing and history.
    pub initiative_tool_context: ToolInitiativeToolContext,
    /// Time logged on tasks.
    pub time_tracking_tool_context: ToolTimeTrackingToolContext,
    pub team_tool_context: ToolTeamToolContext,
    pub crm_tool_context: ToolCrmToolContext,
    /// CRM pipelines: deals by record, fields by name.
    pub pipeline_tool_context: ToolPipelineToolContext,
    /// Merging duplicate CRM records.
    pub merge_tool_context: ToolMergeToolContext,
    /// CRM CSV imports and exports.
    pub crm_transfer_tool_context: ToolCrmTransferToolContext,
    pub skill_tool_context: ToolSkillToolContext,
    pub schedule_tool_context: RoutineToolContext,
    /// The web search vendor behind `WebSearch` and `WebFetch`.
    #[from_ref(skip)]
    pub web_search_provider: Arc<dyn web_search_core::ports::SearchProvider>,
    /// Shared admission for independently initiated AI work. Hosts must inject
    /// their configured service; request identity always comes from RequestContext.
    pub admission: Arc<dyn ai_billing_core::admission::AiAdmissionService>,
    /// Records token usage / cost for AI calls made with this context.
    pub recorder: std::sync::Arc<dyn ai_usage_core::UsageRecorder>,
    /// The usage context (feature/user/entity) of the request currently using
    /// this context. Set per-session by the caller so AI calls made by tools
    /// (e.g. GenerateObject) are attributed to the feature that spawned them.
    pub usage_context: ai_usage_core::UsageContext,
}

/// The connector tools (`DiscoverConnectors`, `ConnectMcpServer`) over the
/// host's one connectors composition.
pub type ToolConnectorToolContext = integrations_inbound::toolset::ConnectorToolContext<
    integrations_core::mcp_runtime::Connectors,
    integrations_core::mcp_runtime::Connectors,
>;

/// The connector tools over the host's `connectors` (which are also the
/// catalog they browse), or unwired (every call fails with a clear error) on
/// a host without connectors.
pub fn build_connector_tool_context(
    connectors: Option<&integrations_core::mcp_runtime::Connectors>,
) -> ToolConnectorToolContext {
    match connectors {
        Some(connectors) => ToolConnectorToolContext::wired(connectors.clone(), connectors.clone()),
        None => ToolConnectorToolContext::unwired(),
    }
}

impl FromRef<ToolServiceContext> for web_search_inbound::toolset::WebToolContext {
    fn from_ref(context: &ToolServiceContext) -> Self {
        Self {
            service: Arc::new(web_search_core::service::WebSearchService::new(
                context.web_search_provider.clone(),
                context.admission.clone(),
                context.recorder.clone(),
            )),
            entity: context.usage_context.entity,
        }
    }
}

impl FromRef<ToolServiceContext> for ToolImageGenerationToolContext {
    fn from_ref(context: &ToolServiceContext) -> Self {
        context
            .image_generation_tool_context
            .clone()
            .with_agent_session(context.usage_context.agent_session_id)
    }
}

impl FromRef<ToolServiceContext> for ToolDocumentToolContext {
    fn from_ref(context: &ToolServiceContext) -> Self {
        context
            .document_tool_context
            .clone()
            .with_admission(context.admission.clone())
            .with_recorder(context.recorder.clone())
    }
}

impl ToolServiceContext {
    /// Run the mutating tools as `actor`, delegated for the requesting user,
    /// instead of the default Macro AI bot. Hosts running a specific agent
    /// call this once when they build the context for that agent's session.
    pub fn with_actor(mut self, actor: bot_id::BotId) -> Self {
        self.document_tool_context = self.document_tool_context.with_actor(actor);
        self.message_tool_context = self.message_tool_context.with_actor(actor);
        self.image_generation_tool_context = self.image_generation_tool_context.with_actor(actor);
        self.properties_tool_context = self.properties_tool_context.with_actor(actor);
        self.project_tool_context = self.project_tool_context.with_actor(actor);
        self.initiative_tool_context = self.initiative_tool_context.with_actor(actor);
        self.channel_tool_context = self.channel_tool_context.with_actor(actor);
        self.databases_tool_context = self.databases_tool_context.with_actor(actor);
        self.forms_tool_context.actor = actor;
        self.pipeline_tool_context.actor = actor;
        self.crm_transfer_tool_context.actor = actor;
        self.databases_sql_tool_context = self.databases_sql_tool_context.with_actor(actor);
        self
    }

    /// Run the tools for `caller`, as the public MCP authenticated it: an
    /// agent writes as itself, under its own name; an MCP client writes as the
    /// Macro bot with its name on the post, shown as the author ("Claude Code ·
    /// Agent"); a pasted API key writes as the Macro bot.
    pub async fn for_caller(self, caller: &ai_toolset::ToolCaller) -> Self {
        match caller {
            ai_toolset::ToolCaller::Agent(agent) => {
                let name =
                    agent_name::agent_name(self.bot_tool_context.service.as_ref(), *agent).await;
                let context = self.with_actor(*agent);
                match name {
                    Some(name) => context.with_actor_name(&name),
                    None => context,
                }
            }
            ai_toolset::ToolCaller::McpClient { .. } | ai_toolset::ToolCaller::ApiKey => {
                match caller.via() {
                    Some(client) => self.with_via(client),
                    None => self,
                }
            }
        }
    }

    /// Label the posts the tools make with the client the user works
    /// through.
    fn with_via(mut self, client: &str) -> Self {
        self.message_tool_context = self.message_tool_context.with_via(client.to_owned());
        self.channel_tool_context = self.channel_tool_context.with_via(client.to_owned());
        self.document_tool_context = self.document_tool_context.with_via(client.to_owned());
        self
    }

    /// Name the actor set with [`Self::with_actor`], so what the tools write
    /// is presented under the agent's own name where a reader sees it live -
    /// the cursor the editing worker draws while it types. First-party bots
    /// present under their constant names without this; a user- or
    /// team-owned bot has no name the tools can find on their own.
    pub fn with_actor_name(mut self, name: &str) -> Self {
        self.document_tool_context = self.document_tool_context.with_actor_name(name);
        self
    }
}

impl FromRef<ToolServiceContext> for ToolViewOnlyDatabasesSqlToolContext {
    fn from_ref(context: &ToolServiceContext) -> Self {
        context.databases_sql_tool_context.view_only()
    }
}

impl FromRef<ToolServiceContext> for ai_toolset::NoContext {
    fn from_ref(_ctx: &ToolServiceContext) -> Self {
        ai_toolset::NoContext()
    }
}

impl FromRef<ToolServiceContext> for SoupToolContext<ToolSoupService, ToolEmailService> {
    fn from_ref(ctx: &ToolServiceContext) -> Self {
        SoupToolContext {
            service: ctx.soup_service.clone(),
            email_service: ctx.email_service.clone(),
            self_chat_id: self_chat_id(ctx),
        }
    }
}

impl FromRef<ToolServiceContext> for ToolChatToolContext {
    fn from_ref(ctx: &ToolServiceContext) -> Self {
        ChatToolContext {
            service: ctx.chat_tool_context.service.clone(),
            entity_access_service: ctx.chat_tool_context.entity_access_service.clone(),
            self_chat_id: self_chat_id(ctx),
        }
    }
}

/// Entity id of the chat this request belongs to, when the request is an
/// interactive chat session. `None` for every other feature, in which case
/// nothing about the running chat should be excluded/blocked.
fn self_chat_id(ctx: &ToolServiceContext) -> Option<uuid::Uuid> {
    matches!(ctx.usage_context.feature, ai_usage_core::AiFeature::Chat)
        .then_some(ctx.usage_context.entity)
        .flatten()
}

#[cfg(test)]
mod test;
