//! Committed-post consumer that emits agent-session trigger events.

use agent_session_core::lineage::SessionLineageRepo;
use agent_session_outbound::postgres::PgAgentSessionRepo;
use agent_trigger_core::processing::process_message_event;
use agent_trigger_core::project_assignment::ProjectAssignmentService;
use agent_trigger_core::service::AgentTriggerService;
use bots_core::assignee_agents::BotRepoAgentAssignees;
use bots_outbound::pg_bots_repo::PgBotsRepo;
use channels_outbound::pg_channels_repo::PgChannelsRepo;
use document_storage_service_client::DocumentStorageServiceClient;
use entity_access_outbound::PgAccessRepository;
use entity_registry_core::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use kafka_util::{GroupName, InitialOffset, KafkaEventConsumer, consumer_span, record_span_error};
use lexical_client::LexicalClient;
use macro_event_broker_core::{
    MacroEventBrokerService, MacroEventCollection, MacroEventConsumerService,
};
use macro_event_broker_inbound::kafka_event_consumer::KafkaConsumerAdapter;
use macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher;
use messages_core::api::MessageServiceApi;
use messages_outbound::pg_message_repo::PgMessageRepository;
use rdkafka::consumer::CommitMode;
use rdkafka::message::{BorrowedMessage, Message as _};
use service_urls::{DocumentStorageServiceUrl, LexicalServiceUrl, StaticFileServiceUrl};
use sqlx::PgPool;
use std::sync::Arc;
use tokio::time::{Duration, sleep};
use tracing::Instrument as _;
use {agent_trigger_core::context::DiscussionReader, agent_trigger_core::context::PeopleDirectory};
use {agent_trigger_core::fanout::FanoutGuard, agent_trigger_core::fanout::MAX_FANOUT_DEPTH};
use {
    agent_trigger_core::sources::MessageTriggerEvents, agent_trigger_core::sources::TriggerEvents,
};
use {
    agent_trigger_core::task_assignment::ProjectTaskAssignmentContext,
    agent_trigger_core::task_assignment::TaskAssignmentContext,
    agent_trigger_core::task_assignment::process_task_assignment,
};
use {
    agent_trigger_outbound::BotRepoAgentLookup, agent_trigger_outbound::ChannelRepoTypeLookup,
    agent_trigger_outbound::DssTaskAssignmentContext, agent_trigger_outbound::JevTriggerJudge,
    agent_trigger_outbound::LexicalExplicitReplyExtractor,
    agent_trigger_outbound::MessageDiscussionReader, agent_trigger_outbound::MessageThreadHistory,
    agent_trigger_outbound::ParentNameReader, agent_trigger_outbound::PgPeopleDirectory,
    agent_trigger_outbound::VisionImageCaptioner,
};
use {
    entity_access_core::ports::EntityAccessService,
    entity_access_core::service::EntityAccessServiceImpl,
};
use {
    properties_core::PropertiesService, properties_core::PropertiesServiceImpl,
    properties_outbound::permission_service::PermissionServiceImpl,
    properties_outbound::properties_pg_repo::PropertiesPgRepo,
};
use {
    system_properties_core::service::SystemPropertiesService,
    system_properties_core::service::SystemPropertiesServiceImpl,
    system_properties_outbound::pgpool::PgSystemPropertiesRepository,
};

struct AgentTriggerConsumerGroup;

impl GroupName for AgentTriggerConsumerGroup {
    const GROUP_NAME: &'static str = "agent-trigger-service";
    // Existing partitions resume committed offsets. Newly subscribed topics
    // start with future events, without assigning agents to historical tasks.
    const INITIAL_OFFSET: InitialOffset = InitialOffset::Latest;
}

/// The concrete trigger service this binary composes.
type Trigger = AgentTriggerService<
    PgAgentSessionRepo<PgBotsRepo>,
    BotRepoAgentLookup<PgBotsRepo>,
    BotRepoAgentLookup<PgBotsRepo>,
    BotRepoAgentLookup<PgBotsRepo>,
    LexicalExplicitReplyExtractor,
    Option<JevTriggerJudge<TriggerClassifier>>,
    MessageThreadHistory<
        entity_access_core::service::EntityAccessServiceImpl<
            entity_access_outbound::PgAccessRepository,
        >,
        PgPeopleDirectory<PgBotsRepo>,
    >,
>;
type Publisher = MacroEventBrokerService<
    KafkaEventPublisher,
    macro_event_broker_outbound::spawner::GlobalSpawner,
>;
type ChannelTypes = ChannelRepoTypeLookup<PgChannelsRepo>;

type TriggerKafkaAdapter<M> = KafkaConsumerAdapter<AgentTriggerConsumerGroup, M>;
type TriggerConsumer<M> = MacroEventConsumerService<M, TriggerKafkaAdapter<M>>;

// Project inheritance adds agents only, which do not receive human notifications.
struct SilentAssignmentNotifications;

impl properties_core::NotificationService for SilentAssignmentNotifications {
    type Err = anyhow::Error;

    async fn send_task_assigned<'a>(
        &self,
        _: properties_core::model::TaskAssignedNotification<'a>,
    ) -> Result<(), Self::Err> {
        Ok(())
    }
}

fn commit_message<M: MacroEventCollection + 'static>(
    consumer: &TriggerConsumer<M>,
    message: &BorrowedMessage<'_>,
) -> anyhow::Result<()> {
    consumer
        .inner()
        .commit_message(message, CommitMode::Sync)
        .map_err(|error| anyhow::anyhow!("failed to commit trigger event offset: {error:?}"))
}

/// The Jev classifier behind implicit trigger judgement.
pub type TriggerClassifier =
    jev_classifier_core::JevClassifier<jev_classifier_outbound::SystemOneJev>;

/// Shared domain services retained across trigger-consumer restarts.
#[derive(Clone)]
pub struct TriggerServices {
    /// Recorder configured with the host's quota policy.
    pub recorder: Arc<dyn ai_usage_core::UsageRecorder>,
    /// Classifier judging which live agent an unmentioned thread reply is
    /// for; `None` when `TYPESAFE_API_KEY` is unset, so only mentions and
    /// explicit replies reach agents.
    pub classifier: Option<Arc<TriggerClassifier>>,
    /// Admission gate for Macro-funded inference.
    pub admission: Arc<dyn ai_billing_core::AiAdmissionService>,
    /// Message service used to announce task assignments.
    pub messages: Arc<dyn MessageServiceApi>,
}

/// Keeps the trigger consumer running across transient failures.
pub async fn supervise(
    pool: PgPool,
    kafka_brokers: String,
    internal_api_key: String,
    document_storage_service_auth_key: String,
    services: TriggerServices,
) {
    loop {
        if let Err(error) = run(
            pool.clone(),
            kafka_brokers.clone(),
            internal_api_key.clone(),
            document_storage_service_auth_key.clone(),
            services.clone(),
        )
        .await
        {
            tracing::error!(error = ?error, "agent trigger stopped; restarting");
            sleep(Duration::from_secs(1)).await;
        }
    }
}

async fn run(
    pool: PgPool,
    kafka_brokers: String,
    internal_api_key: String,
    document_storage_service_auth_key: String,
    services: TriggerServices,
) -> anyhow::Result<()> {
    let TriggerServices {
        recorder,
        classifier,
        admission,
        messages,
    } = services;
    let lexical = LexicalClient::new(internal_api_key, LexicalServiceUrl::new()?.to_string());
    let documents = DocumentStorageServiceClient::new(
        document_storage_service_auth_key,
        DocumentStorageServiceUrl::new()?.to_string(),
    );
    let task_context = ProjectTaskAssignmentContext::new(
        DssTaskAssignmentContext::new(
            documents.clone(),
            lexical.clone(),
            PropertiesServiceImpl::new(
                PropertiesPgRepo::new(pool.clone()),
                Some(PermissionServiceImpl::new(
                    pool.clone(),
                    Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
                        pool.clone(),
                    ))),
                )),
                None::<SilentAssignmentNotifications>,
            )
            .with_agent_assignees(Arc::new(BotRepoAgentAssignees::new(
                PgBotsRepo::new(pool.clone()),
            ))),
        ),
        SystemPropertiesServiceImpl::new(PgSystemPropertiesRepository::new(pool.clone())),
        EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone())),
        project_core::lookup::InitiativeLookup::new(project_outbound::PgInitiativeRepo::new(
            pool.clone(),
        )),
    );
    let message_reader = Arc::new(messages_core::service::MessageService::new(
        PgMessageRepository::new(pool.clone())
            .with_initiatives(project_outbound::InitiativeMessageParentReader::new(
                project_outbound::PgInitiativeRepo::new(pool.clone()),
            ))
            .with_crm(crm_outbound::lookup::PgCrmParentReader::new(pool.clone())),
        messages_core::ports::NoMessageEventPublisher,
    ));
    let people = PgPeopleDirectory::new(pool.clone(), PgBotsRepo::new(pool.clone()));
    let discussions = MessageDiscussionReader::new(
        message_reader.clone(),
        PgPeopleDirectory::new(pool.clone(), PgBotsRepo::new(pool.clone())),
        ParentNameReader::new(
            PgChannelsRepo::new(pool.clone()),
            documents,
            project_core::lookup::InitiativeLookup::new(project_outbound::PgInitiativeRepo::new(
                pool.clone(),
            )),
            crm_outbound::lookup::PgCrmParentReader::new(pool.clone()),
            call_outbound::pg_call_repo::PgCallRepo::new(
                pool.clone(),
                std::sync::Arc::new(channels_outbound::channel_name::PgChannelNames::new(
                    pool.clone(),
                )),
            ),
        ),
        lexical.clone(),
    );
    let images = VisionImageCaptioner::new(
        static_file_outbound::CdnStaticFileRepo::new(StaticFileServiceUrl::new()?.to_string()),
        recorder,
    );
    let trigger = AgentTriggerService::new(
        PgAgentSessionRepo::new(
            pool.clone(),
            OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(pool.clone()))),
        ),
        BotRepoAgentLookup::new(PgBotsRepo::new(pool.clone())),
        BotRepoAgentLookup::new(PgBotsRepo::new(pool.clone())),
        BotRepoAgentLookup::new(PgBotsRepo::new(pool.clone())),
        LexicalExplicitReplyExtractor::new(lexical),
        classifier.map(|classifier| JevTriggerJudge::new(classifier, images)),
        MessageThreadHistory::new(
            message_reader,
            entity_access_core::service::EntityAccessServiceImpl::new(
                entity_access_outbound::PgAccessRepository::new(pool.clone()),
            ),
            PgPeopleDirectory::new(pool.clone(), PgBotsRepo::new(pool.clone())),
        ),
    )
    .with_conversations(std::sync::Arc::new(
        agent_trigger_core::conversations::ConversationRouter::new(
            PgChannelsRepo::new(pool.clone()),
            bots_core::service::BotServiceImpl::new(
                PgBotsRepo::new(pool.clone()),
                macro_event_broker_core::NoopMacroEventBroker,
                crate::computers::harness_service(&pool),
            ),
            PgAgentSessionRepo::new(
                pool.clone(),
                OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(pool.clone()))),
            ),
        ),
    ))
    .with_admission(admission);
    let channel_types = ChannelRepoTypeLookup::new(PgChannelsRepo::new(pool.clone()));
    let publisher = MacroEventBrokerService::new(
        KafkaEventPublisher::new(&kafka_brokers)?,
        macro_event_broker_outbound::spawner::GlobalSpawner,
    );
    let project_assignments = ProjectAssignmentService::new(
        PropertiesServiceImpl::new(
            PropertiesPgRepo::new(pool.clone()),
            Some(PermissionServiceImpl::new(
                pool.clone(),
                Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
                    pool.clone(),
                ))),
            )),
            None::<SilentAssignmentNotifications>,
        )
        .with_agent_assignees(Arc::new(BotRepoAgentAssignees::new(PgBotsRepo::new(
            pool.clone(),
        ))))
        .with_event_broker(publisher.clone()),
        SystemPropertiesServiceImpl::new(PgSystemPropertiesRepository::new(pool.clone())),
        EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone())),
    );
    let consumer = KafkaEventConsumer::<AgentTriggerConsumerGroup>::from_env(&kafka_brokers)?;
    let consumer = KafkaConsumerAdapter::<AgentTriggerConsumerGroup, ()>::new(consumer);
    consume::<MessageTriggerEvents>(
        consumer,
        &trigger,
        &publisher,
        &ContextReaders {
            channel_types,
            discussions,
            people,
            fanout: FanoutGuard::new(
                std::sync::Arc::new(agent_correlation_outbound::PgCorrelationRepository(
                    pool.clone(),
                )),
                PgAgentSessionRepo::new(
                    pool.clone(),
                    OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(pool))),
                ),
                MAX_FANOUT_DEPTH,
            ),
        },
        messages.as_ref(),
        &task_context,
        &project_assignments,
    )
    .await
}

/// What the trigger reads beside the post to describe the agents it calls.
struct ContextReaders<Discussions, People, Lineage> {
    channel_types: ChannelTypes,
    discussions: Discussions,
    people: People,
    /// Attributes and depth-limits the sessions agents open.
    fanout: FanoutGuard<Lineage>,
}

/// Read the trigger topic until it fails, evaluating every committed post.
async fn consume<Events: TriggerEvents>(
    consumer: KafkaConsumerAdapter<AgentTriggerConsumerGroup, ()>,
    trigger: &Trigger,
    publisher: &Publisher,
    readers: &ContextReaders<impl DiscussionReader, impl PeopleDirectory, impl SessionLineageRepo>,
    messages: &dyn MessageServiceApi,
    task_context: &impl TaskAssignmentContext,
    project_assignments: &ProjectAssignmentService<
        impl PropertiesService,
        impl SystemPropertiesService,
        impl EntityAccessService,
    >,
) -> anyhow::Result<()> {
    let consumer = consumer
        .subscribe::<Events>()
        .map_err(|error| anyhow::anyhow!("failed to subscribe to trigger events: {error:?}"))?;
    let consumer = TriggerConsumer::<Events>::new(consumer);

    tracing::info!(
        topics = ?Events::topics(),
        group = AgentTriggerConsumerGroup::GROUP_NAME,
        "agent trigger listening"
    );

    loop {
        let message = match consumer.recv().await {
            Ok(message) => message,
            Err(error) => {
                tracing::error!(error = ?error, "failed to receive trigger event");
                sleep(Duration::from_secs(1)).await;
                continue;
            }
        };
        let span = consumer_span(&**message.inner(), AgentTriggerConsumerGroup::GROUP_NAME);
        let result = async {
            let kafka_message = &**message.inner();
            let decoded = match message.decode_payload() {
                Ok(decoded) => decoded.into_trigger(),
                Err(error) => {
                    record_span_error(&tracing::Span::current(), &error);
                    tracing::error!(
                        error = ?error,
                        partition = kafka_message.partition(),
                        offset = kafka_message.offset(),
                        "dropping undecodable trigger event"
                    );
                    commit_message(&consumer, kafka_message)?;
                    return Ok::<(), anyhow::Error>(());
                }
            };
            tracing::Span::current()
                .record("macro.event.id", tracing::field::display(decoded.event_id));
            tracing::Span::current().record("macro.event.type", decoded.event_type);

            if let Some(posted) = &decoded.posted {
                decoded
                    .in_cascade(process_message_event(
                        trigger,
                        publisher,
                        &readers.channel_types,
                        &readers.discussions,
                        posted,
                    ))
                    .await?;
            }
            if let Some(assignment) = &decoded.assignment {
                decoded
                    .in_cascade(process_task_assignment(
                        trigger,
                        publisher,
                        messages,
                        task_context,
                        &readers.people,
                        &readers.fanout,
                        assignment,
                    ))
                    .await?;
            }
            if let Some(added) = &decoded.project_task {
                project_assignments.process(added, &readers.fanout).await?;
            }
            commit_message(&consumer, kafka_message)?;
            Ok(())
        }
        .instrument(span.clone())
        .await;
        if let Err(error) = &result {
            record_span_error(&span, error);
        }
        result?;
    }
}
