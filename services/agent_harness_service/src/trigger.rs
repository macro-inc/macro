//! Committed-post consumer that emits agent-session trigger events.

use agent_session::domain::lineage::SessionLineageRepo;
use agent_session::outbound::postgres::PgAgentSessionRepo;
use agent_trigger::domain::context::{DiscussionReader, PeopleDirectory};
use agent_trigger::domain::fanout::{FanoutGuard, MAX_FANOUT_DEPTH};
use agent_trigger::domain::processing::process_message_event;
use agent_trigger::domain::project_assignment::ProjectAssignmentService;
use agent_trigger::domain::service::AgentTriggerService;
use agent_trigger::domain::sources::{MessageTriggerEvents, TriggerEvents};
use agent_trigger::domain::task_assignment::{
    ProjectTaskAssignmentContext, TaskAssignmentContext, process_task_assignment,
};
use agent_trigger::domain::text_mentions::TextMentionRollout;
use agent_trigger::outbound::{
    BotRepoAgentLookup, ChannelRepoTypeLookup, DssTaskAssignmentContext, JevTriggerJudge,
    LexicalExplicitReplyExtractor, MessageDiscussionReader, MessageThreadHistory, ParentNameReader,
    PgPeopleDirectory, VisionImageCaptioner,
};
use bots::outbound::pg_bots_repo::PgBotsRepo;
use channels::outbound::pg_channels_repo::PgChannelsRepo;
use document_storage_service_client::DocumentStorageServiceClient;
use entity_access::domain::{ports::EntityAccessService, service::EntityAccessServiceImpl};
use entity_access::outbound::PgAccessRepository;
use entity_registry::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use feature_flags::FeatureFlags as _;
use feature_flags::outbound::posthog::PostHogFeatureFlags;
use kafka_util::{GroupName, InitialOffset, KafkaEventConsumer, consumer_span, record_span_error};
use lexical_client::LexicalClient;
use macro_event_broker::{
    KafkaConsumerAdapter, KafkaEventPublisher, MacroEventBrokerService, MacroEventCollection,
    MacroEventConsumerService,
};
use macro_service_urls::{DocumentStorageServiceUrl, LexicalServiceUrl, StaticFileServiceUrl};
use macro_user_id::user_id::MacroUserIdStr;
use messages::domain::api::MessageServiceApi;
use messages::outbound::pg_message_repo::PgMessageRepository;
use properties::{
    PermissionServiceImpl, PropertiesPgRepo, PropertiesService, PropertiesServiceImpl,
};
use rdkafka::consumer::CommitMode;
use rdkafka::message::{BorrowedMessage, Message as _};
use sqlx::PgPool;
use std::sync::Arc;
use system_properties::{
    PgSystemPropertiesRepository, SystemPropertiesService, SystemPropertiesServiceImpl,
};
use tokio::time::{Duration, sleep};
use tracing::Instrument as _;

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
        entity_access::domain::service::EntityAccessServiceImpl<
            entity_access::outbound::PgAccessRepository,
        >,
        PgPeopleDirectory<PgBotsRepo>,
    >,
>;
type Publisher = MacroEventBrokerService<KafkaEventPublisher, macro_event_broker::GlobalSpawner>;
type ChannelTypes = ChannelRepoTypeLookup<PgChannelsRepo>;

type TriggerKafkaAdapter<M> = KafkaConsumerAdapter<AgentTriggerConsumerGroup, M>;
type TriggerConsumer<M> = MacroEventConsumerService<M, TriggerKafkaAdapter<M>>;

// Project inheritance adds agents only, which do not receive human notifications.
struct SilentAssignmentNotifications;

impl properties::NotificationService for SilentAssignmentNotifications {
    type Err = anyhow::Error;

    async fn send_task_assigned<'a>(
        &self,
        _: properties::domain::model::TaskAssignedNotification<'a>,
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
pub type TriggerClassifier = jev::domain::JevClassifier<jev::outbound::SystemOneJev>;

/// Shared domain services retained across trigger-consumer restarts.
#[derive(Clone)]
pub struct TriggerServices {
    /// Recorder configured with the host's quota policy.
    pub recorder: Arc<dyn ai_usage::UsageRecorder>,
    /// Classifier judging which live agent an unmentioned thread reply is
    /// for; `None` when `TYPESAFE_API_KEY` is unset, so only mentions and
    /// explicit replies reach agents.
    pub classifier: Option<Arc<TriggerClassifier>>,
    /// Admission gate for Macro-funded inference.
    pub admission: Arc<dyn ai_billing::AiAdmissionService>,
    /// Message service used to announce task assignments.
    pub messages: Arc<dyn MessageServiceApi>,
    /// Per-user flags; `None` (no PostHog key) leaves typed `@handle`s
    /// reaching no one.
    pub feature_flags: Option<PostHogFeatureFlags>,
}

/// The rollout Grok Build's mention menu entry follows on the web; its typed
/// handle follows the same one.
const GROK_BUILD_ROLLOUT_FLAG: &str = "enable-cursor-agents";

/// Typed `@handle`s reach a bot only for people in its rollout: Grok Build's
/// `@build`/`@cursor` for people in `enable-cursor-agents`.
struct FlaggedTextMentions(PostHogFeatureFlags);

#[async_trait::async_trait]
impl TextMentionRollout for FlaggedTextMentions {
    async fn reaches(&self, user: &MacroUserIdStr<'static>, bot: bot_id::BotId) -> bool {
        if bot != bot_id::CURSOR_BOT_ID {
            return false;
        }
        match self.0.load(user).await {
            Ok(flags) => flags.is_enabled(GROK_BUILD_ROLLOUT_FLAG),
            Err(error) => {
                tracing::warn!(error = ?error, "grok build rollout unreadable; ignoring a typed handle");
                false
            }
        }
    }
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
        feature_flags,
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
            ),
        ),
        SystemPropertiesServiceImpl::new(PgSystemPropertiesRepository::new(pool.clone())),
        EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone())),
        initiative::domain::lookup::InitiativeLookup::new(
            initiative::outbound::PgInitiativeRepo::new(pool.clone()),
        ),
    );
    let message_reader = Arc::new(messages::domain::service::MessageService::new(
        PgMessageRepository::new(pool.clone())
            .with_initiatives(initiative::domain::lookup::InitiativeLookup::new(
                initiative::outbound::PgInitiativeRepo::new(pool.clone()),
            ))
            .with_crm(crm::outbound::lookup::PgCrmParentReader::new(pool.clone())),
        messages::domain::ports::NoMessageEventPublisher,
    ));
    let people = PgPeopleDirectory::new(pool.clone(), PgBotsRepo::new(pool.clone()));
    let discussions = MessageDiscussionReader::new(
        message_reader.clone(),
        PgPeopleDirectory::new(pool.clone(), PgBotsRepo::new(pool.clone())),
        ParentNameReader::new(
            PgChannelsRepo::new(pool.clone()),
            documents,
            initiative::domain::lookup::InitiativeLookup::new(
                initiative::outbound::PgInitiativeRepo::new(pool.clone()),
            ),
            crm::outbound::lookup::PgCrmParentReader::new(pool.clone()),
            call::outbound::pg_call_repo::PgCallRepo::new(pool.clone()),
        ),
        lexical.clone(),
    );
    let images = VisionImageCaptioner::new(
        static_file::outbound::CdnStaticFileRepo::new(StaticFileServiceUrl::new()?.to_string()),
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
            entity_access::domain::service::EntityAccessServiceImpl::new(
                entity_access::outbound::PgAccessRepository::new(pool.clone()),
            ),
            PgPeopleDirectory::new(pool.clone(), PgBotsRepo::new(pool.clone())),
        ),
    )
    .with_conversations(std::sync::Arc::new(
        agent_trigger::domain::conversations::ConversationRouter::new(
            PgChannelsRepo::new(pool.clone()),
            bots::domain::service::BotServiceImpl::new(
                PgBotsRepo::new(pool.clone()),
                macro_event_broker::NoopMacroEventBroker,
                crate::computers::harness_service(&pool),
            ),
            PgAgentSessionRepo::new(
                pool.clone(),
                OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(pool.clone()))),
            ),
        ),
    ))
    .with_admission(admission);
    let trigger = match feature_flags {
        Some(flags) => trigger.with_text_mentions(Arc::new(FlaggedTextMentions(flags))),
        None => trigger,
    };
    let channel_types = ChannelRepoTypeLookup::new(PgChannelsRepo::new(pool.clone()));
    let publisher = MacroEventBrokerService::new(
        KafkaEventPublisher::new(&kafka_brokers)?,
        macro_event_broker::GlobalSpawner,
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
                std::sync::Arc::new(agent_correlation::outbound::PgCorrelationRepository(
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
        let span = consumer_span(message.inner(), AgentTriggerConsumerGroup::GROUP_NAME);
        let result = async {
            let kafka_message = message.inner();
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
                process_message_event(
                    trigger,
                    publisher,
                    &readers.channel_types,
                    &readers.discussions,
                    posted,
                )
                .await?;
            }
            if let Some(assignment) = &decoded.assignment {
                process_task_assignment(
                    trigger,
                    publisher,
                    messages,
                    task_context,
                    &readers.people,
                    &readers.fanout,
                    assignment,
                )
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
