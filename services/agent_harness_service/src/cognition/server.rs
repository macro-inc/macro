//! The service's composition root: reads config and wires every adapter and
//! domain service into the HTTP server.

use crate::cognition::{
    api::{self, context::ApiContext},
    config::{Config, Environment},
    service::{
        self,
        integration_analytics::{IntegrationAnalytics, IntegrationChange},
    },
};
use agent_tools::{NoOpCallRtcClient, NoOpConnectionService, NoOpNotificationIngress};
use anyhow::Context;
use bots_outbound::pg_bots_repo::PgBotsRepo;
use call_inbound::toolset::CallToolContext;
use call_outbound::pg_call_repo::PgCallRepo;
use call_outbound::s3_recording_storage::S3RecordingStorage;
use channels_core::list_service::ChannelListServiceImpl;
use channels_outbound::pg_channels_repo::PgChannelsRepo;
use connection_gateway_client::ConnectionGatewayClient;
use document_storage_rpc::DynSearch;
use document_storage_service_client::DocumentStorageServiceClient;
use email_core::ports::ReadonlyEmailPreviewAdapter;
use email_core::service::EmailServiceImpl;
use email_outbound::EmailPgRepo;
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use entity_registry_core::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use frecency_core::services::FrecencyQueryServiceImpl;
use frecency_outbound::postgres::FrecencyPgStorage;
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use notification_outbound::queue::SqsQueue;
use notification_outbound::repository::DbNotificationRepository;
use readonly_pool::ReadOnlyPool;
use rootcause::compat::anyhow1::IntoAnyhow as _;
use service_urls::{
    AppServiceUrl, CalendarServiceUrl, ConnectionGatewayUrl, DocumentStorageServiceUrl,
    LexicalServiceUrl, StaticFileServiceUrl, SyncServiceUrl,
};
use {call_core::service::CallRecordQueryServiceImpl, call_core::service::CallServiceImpl};
use {
    documents_core::models::CloudFrontConfig, documents_core::service::DocumentServiceImpl,
    documents_inbound::toolset::DocumentToolContext,
    documents_outbound::pg_document_repo::PgDocumentRepo,
    documents_outbound::s3_upload_url::S3UploadUrlAdapter,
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
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::MacroAuthJwtValidator,
    macro_authorization_outbound::PgUserApiKeyAuthorizationRepo,
    macro_authorization_outbound::PgUserApiKeyAuthorizer,
};
use {
    notification_core::service::NotificationReaderService,
    notification_core::service::PlatformArnConfig,
    notification_core::service::SqsNotificationIngress,
};

use std::sync::Arc;
use stream_outbound::redis_pg::RedisPostgresStreamRepo;
use sync_service_client::SyncServiceClient;
use tokio_util::task::TaskTracker;

#[cfg(test)]
mod test;

/// The cognition routes and workers owned by the harness process.
pub struct CognitionRuntime {
    /// Routes mounted on the harness's public listener.
    pub router: axum::Router,
    /// In-process cognition operations shared by harness tools, code-mode
    /// routing, and routine steps without loopback HTTP.
    pub cognition: Arc<dyn cognition_core::Cognition>,
    workers: Vec<tokio_util::task::AbortOnDropHandle<()>>,
    cancellation: tokio_util::sync::CancellationToken,
}

impl CognitionRuntime {
    /// Stop intake before the shared HTTP listener and sessions drain.
    pub fn stop(&self) {
        self.cancellation.cancel();
        for worker in &self.workers {
            worker.abort();
        }
    }
    /// Stop workers before the harness drains pending event publishes.
    pub async fn shutdown(self) {
        self.stop();
        for worker in self.workers {
            worker.abort();
            let _ = worker.await;
        }
    }
}

/// Shared harness dependencies injected into [`build`].
pub struct CognitionDeps<'a> {
    /// Shared MacroDB pool.
    pub db: sqlx::PgPool,
    /// Tracker drained on harness shutdown for pending event publishes.
    pub event_broker_tracker: TaskTracker,
    /// Harness import jobs shared with Notion imports and the stalled-import sweeper.
    pub import_jobs: agent_tools::ImportJobs,
    /// The process's connectors composition for chat, imports, sync, onboarding, and `/connectors`.
    pub composed: &'a integration_catalog::composition::Composed,
    /// In-process coding-agent and session-action adapter.
    pub coding_agent_tool_context: agent_tools::ToolCodingAgentToolContext,
    /// In-process routine CRUD adapter.
    pub schedule_tool_context: agent_tools::RoutineToolContext,
    /// Internal mTLS authentication RPC client.
    pub auth_rpc_client: authentication_service_rpc::client::AuthRpcClient,
    /// Internal mTLS document storage search RPC client.
    pub search_service_client: Arc<dyn DynSearch>,
    /// Tells the people who can see a CRM record that the cognition routes'
    /// tools and imports created or changed it.
    pub crm_record_changes: Arc<dyn crm_core::record_changes::RecordChanges>,
}

/// Compose chat, completions, integrations, and workers in the harness process.
pub async fn build(config: Config, deps: CognitionDeps<'_>) -> anyhow::Result<CognitionRuntime> {
    let CognitionDeps {
        db,
        event_broker_tracker,
        import_jobs,
        composed,
        coding_agent_tool_context,
        schedule_tool_context,
        auth_rpc_client,
        search_service_client,
        crm_record_changes,
    } = deps;
    let public_url = service_urls::CognitionPublicUrl::new()?;
    let aws_config = macro_aws_config::get_macro_aws_config().await;
    let secretsmanager_client = secretsmanager_client::SecretsManager::new(
        aws_sdk_secretsmanager::Client::new(&aws_config),
    );
    let config = config
        .resolve_remote_secrets(Environment::new_or_prod(), &secretsmanager_client)
        .await
        .context("failed to resolve cognition secrets")?;
    let flag_settings = feature_flags_outbound::FlagSettings::new(
        config.feature_flags_source,
        config.feature_flags_refresh_secs,
        config.environment,
    )
    .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))?;
    let non_user_owners = config.non_user_owners()?;
    let dynamodb_client = aws_sdk_dynamodb::Client::new(&aws_config);
    let queue_aws_client = aws_sdk_sqs::Client::new(&aws_config);

    let document_text_extractor_queue = macro_queues::DocumentTextExtractorQueue::new();
    let chat_delete_queue = macro_queues::ChatDeleteQueue::new();
    let email_scheduled_queue = macro_queues::EmailScheduledQueue::new();
    let gmail_ops_queue = macro_queues::GmailOpsQueue::new();
    let notification_queue = macro_queues::NotificationIngressQueue::new();
    let sqs_client = sqs_client::SQS::new(queue_aws_client)
        .document_text_extractor_queue(&document_text_extractor_queue)
        .chat_delete_queue(&chat_delete_queue)
        .email_scheduled_queue(&email_scheduled_queue)
        .gmail_ops_queue(&gmail_ops_queue);

    let internal_api_key = config.internal_api_key.to_string();

    let document_storage_client = DocumentStorageServiceClient::new(
        config
            .document_storage_service_auth_key
            .as_ref()
            .to_string(),
        DocumentStorageServiceUrl::new()?.to_string(),
    );

    tracing::info!("initialized dss client");

    let sync_service_client = SyncServiceClient::new(
        config.sync_service_auth_key.as_ref().to_string(),
        SyncServiceUrl::new()?.to_string(),
    );
    tracing::info!("initialized sync service client");

    let jwt_args =
        JwtValidationArgs::new_with_secret_manager(config.environment, &secretsmanager_client)
            .await
            .context("failed to create jwt validation args")?;

    let authorization_state =
        MacroAuthorizationState::new(Arc::new(MacroAuthorizationServiceImpl::new(
            MacroAuthJwtValidator::new(jwt_args),
            InternalAuthConfig {
                api_key: internal_api_key.clone(),
                default_user_id: None,
            },
            macro_authorization_core::ports::NoBotAuthorizer,
            PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(db.clone())),
        )));

    let lexical_client = Arc::new(lexical_client::LexicalClient::new(
        internal_api_key.clone(),
        LexicalServiceUrl::new()?.to_string(),
    ));

    tracing::info!("initialized static file service client");

    // Initialize Redis client for stream service
    let redis_client = Arc::new(
        redis::Client::open(config.redis_host.as_ref())
            .inspect(|client| {
                client
                    .get_connection()
                    .map(|_| tracing::trace!("initialized redis connection"))
                    .inspect_err(|e| {
                        tracing::error!(error=?e, "failed to connect to redis");
                    })
                    .expect("redis connetion required");
            })
            .context("failed to connect to redis")?,
    );
    let stream_repo = RedisPostgresStreamRepo::new((*redis_client).clone(), db.clone()).obj();

    tracing::info!("initialized stream repo");

    let connection_manager =
        connection_gateway::service::dynamodb::create_dynamo_db_connection_manager(dynamodb_client)
            .await
            .context("failed to create connection manager")?;

    tracing::info!("initialized connection repo");
    let connection_gateway_client = Arc::new(ConnectionGatewayClient::new(
        internal_api_key.clone(),
        ConnectionGatewayUrl::new()?.to_string(),
    ));

    let ingress_queue = SqsQueue::new(
        aws_sdk_sqs::Client::new(&aws_config),
        notification_queue.to_string(),
    );
    let notification_ingress_service = Arc::new(SqsNotificationIngress {
        queue: ingress_queue,
    });

    let notification_reader_queue = SqsQueue::new(
        aws_sdk_sqs::Client::new(&aws_config),
        notification_queue.to_string(),
    );
    let notification_reader_service = NotificationReaderService {
        repository: DbNotificationRepository::new(db.clone()),
        queue: agent_tools::ToolNotificationQueue::Sqs(notification_reader_queue),
        sns_endpoint: agent_tools::NoOpSnsEndpointManager,
        platform_config: PlatformArnConfig {
            apns_platform_arn: String::new(),
            fcm_platform_arn: String::new(),
            apns_voip_platform_arn: String::new(),
        },
        realtime: notification_core::ports::NoopNotificationRealtimePublisher,
    };
    let notification_tool_context =
        notification_inbound::ai_tool::NotificationToolContext::new(notification_reader_service);

    tracing::info!("initialized notification ingress service");
    let entity_access_service = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
        db.clone(),
    )));

    let frecency_storage = FrecencyPgStorage::new(db.clone());
    let frecency_service = FrecencyQueryServiceImpl::new(frecency_storage.clone());
    let crm_service = crm_core::service::CrmServiceImpl::new(
        crm_outbound::companies_repo::CompaniesRepositoryImpl::new(db.clone()),
        crm_outbound::no_op_resolver::NoOpCompanyMetadataResolver,
    );
    let email_service = EmailServiceImpl::new(
        EmailPgRepo::new(
            db.clone(),
            std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
        )
        .with_rule_discovery(Arc::new(
            crm_outbound::email_rule_discovery::PgEmailRuleDiscovery,
        )),
        frecency_service.clone(),
        email_core::ports::NoOpEnqueuer,
        crm_service.clone(),
        entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
            entity_access_management_outbound::PgRepository::new(db.clone()),
        ),
        0,
    );
    let channels_service = ChannelListServiceImpl::new(
        PgChannelsRepo::new(db.clone()),
        PgChannelsRepo::new(db.clone()),
        frecency_storage,
    );
    let email_service_for_tools: Arc<agent_tools::ToolEmailService> =
        Arc::new(email_service.clone());
    let github_pull_request_service = GithubPullRequestServiceImpl::new(
        ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(db.clone())),
        PgGithubPullRequestRepo::new(db.clone()),
    );
    let favorites_service = agent_tools::build_favorites_service(db.clone());
    let soup_service = Arc::new(
        soup_core::service::SoupImpl::new(
            soup_outbound::pg_soup_repo::PgSoupRepo::new(ReadOnlyPool(db.clone())),
            frecency_service,
            ReadonlyEmailPreviewAdapter(email_service),
            channels_service,
            CallRecordQueryServiceImpl::new(PgCallRepo::new(
                db.clone(),
                std::sync::Arc::new(channels_outbound::channel_name::PgChannelNames::new(
                    db.clone(),
                )),
            )),
            crm_core::service::NoOpCrmService,
            github_pull_request_service,
        )
        .with_favorites(favorites_service.clone()),
    );

    tracing::info!("initialized soup service");

    let s3_client = macro_aws_config::s3_client().await;
    let document_files = documents_outbound::s3_document_files::S3DocumentFiles::new(
        db.clone(),
        s3_client.clone(),
        config.document_storage_bucket.to_string(),
    );
    let s3_upload_adapter = S3UploadUrlAdapter::new(
        s3_client.clone(),
        config.document_storage_bucket.to_string(),
        config.docx_document_upload_bucket.to_string(),
    );
    let owned_entity_registrar =
        OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(db.clone())));
    let office_runtime = Arc::new(office_runtime_core::OfficeDocumentRuntime::with_executor(
        office_runtime_outbound::DocumentsCoreOfficeRepo::new(PgDocumentRepo::new(
            db.clone(),
            owned_entity_registrar.clone(),
        )),
        office_runtime_outbound::S3LegacyOfficeArchive::new(
            db.clone(),
            s3_client.clone(),
            config.document_storage_bucket.to_string(),
        ),
        office_runtime_outbound::SyncServiceOfficeRoom::with_migration_jwt_secret(
            sync_service_client.clone(),
            config.document_permission_jwt.as_ref().to_string(),
        ),
        office_assets_core::OfficeAssetOrchestrator::new(
            office_assets_outbound::DocumentS3AssetBlobStore::new(
                s3_client,
                config.document_storage_bucket.to_string(),
            ),
        ),
        office_runtime_outbound::TokioBlockingComputeExecutor::default(),
    ));
    let office_presentation_adapter = Arc::new(
        office_runtime_outbound::OfficeRuntimePresentationAdapter::new(
            Arc::clone(&office_runtime),
            config.document_permission_jwt.as_ref(),
        ),
    );
    let office_word_adapter = Arc::new(office_runtime_outbound::OfficeRuntimeWordAdapter::new(
        office_runtime,
    ));
    let document_repo = PgDocumentRepo::new(db.clone(), owned_entity_registrar.clone());

    let cloudfront_config = CloudFrontConfig {
        signing_mode: std::sync::Arc::new(documents_outbound::signing_mode::CloudFrontSigningMode),
        distribution_url: config
            .document_storage_service_cloudfront_distribution_url
            .to_string(),
        signer_public_key_id: config
            .document_storage_service_cloudfront_signer_public_key_id
            .to_string(),
        signer_private_key: config
            .document_storage_service_cloudfront_signer_private_key
            .as_ref()
            .to_string(),
        presigned_url_expiry_seconds: 3600,
        browser_cache_expiry_seconds: 86400,
    };
    let macro_event_broker = macro_event_broker_core::MacroEventBrokerService::new(
        macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher::new(
            config.kafka_brokers.as_ref(),
        )
        .context("failed to create kafka event publisher")?,
        macro_event_broker_outbound::spawner::TrackedSpawner::new(event_broker_tracker.clone()),
    );
    let properties_service = agent_tools::build_properties_service_with_broker(
        db.clone(),
        entity_access_service.clone(),
        macro_event_broker.clone(),
    );
    let task_properties_service = agent_tools::build_task_properties_adapter(
        db.clone(),
        properties_service.clone(),
        entity_access_service.clone(),
    );
    // The import pipeline sets the same task system properties on imported
    // Linear issues (status, priority, due date, assignee).
    let task_properties_for_import = task_properties_service.clone();
    let document_properties_for_import =
        import_outbound::document_properties::DocumentPropertiesApplicator::new(
            properties_service.clone(),
        );
    let document_service = DocumentServiceImpl::new(
        document_repo,
        cloudfront_config,
        documents_outbound::clients::SyncServiceDocuments::new(sync_service_client.clone()),
        s3_upload_adapter,
        task_properties_service,
        NoOpConnectionService,
        entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
            entity_access_management_outbound::PgRepository::new(db.clone()),
        ),
        ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(db.clone())),
        macro_event_broker.clone(),
    )
    // Sharing changes name the viewers they left out, for Soup to remove the
    // document from their lists.
    .with_audience(entity_access_service.clone())
    .with_live_word(office_word_adapter.clone());
    // Messages sent by AI tools (chat, agents) dispatch the same side effects
    // as the document-storage message API, so mentions, replies and document
    // comments notify recipients and stream to connected clients.
    let side_effect_clients = agent_tools::ChannelSideEffectClients {
        connection_gateway: connection_gateway_client.clone(),
        sqs: aws_sdk_sqs::Client::new(&aws_config),
        macro_event_broker: macro_event_broker.clone(),
        environment: config.environment,
        feature_flags: agent_tools::service_feature_flags(
            &flag_settings,
            config.posthog_api_key.value(),
        )?,
        flag_refresh: flag_settings.refresh(),
        static_files: static_file_service_client::StaticFileServiceClient::with_timeout(
            internal_api_key.clone(),
            service_urls::StaticFileServiceUrl::new()?.to_string(),
            std::time::Duration::from_secs(10),
        ),
    };
    let whole_days = properties_outbound::whole_day_dates::whole_day_dates(
        side_effect_clients.feature_flags.clone(),
        side_effect_clients.flag_refresh,
    );
    let lexical_client_for_tools = (*lexical_client).clone();
    let document_tool_context = DocumentToolContext::new(
        document_service,
        (*entity_access_service).clone(),
        lexical_client_for_tools,
        sync_service_client.clone(),
        documents_outbound::editing_worker_client::ReqwestEditingWorkerClient::new(
            config.ai_editing_worker_url.clone(),
            std::sync::Arc::new(reqwest::Client::new()),
        ),
        config.document_permission_jwt.as_ref().to_string(),
        agent_tools::build_message_service_with_side_effects(
            db.clone(),
            lexical_client.clone(),
            &side_effect_clients,
        ),
        documents_outbound::adapters::ClientDocumentAdapters::new(
            lexical_client.clone(),
            sync_service_client.clone(),
        ),
    )
    .with_presentation_files(
        Arc::new(document_files.clone()),
        office_presentation_adapter,
        Arc::new(
            documents_outbound::static_file_images::StaticFileRenderedImages::new(
                side_effect_clients.static_files.clone(),
            ),
        ),
    )
    .with_word_document_upgrader(office_word_adapter)
    .with_design_files(Arc::new(document_files.clone()))
    .with_photoshop_files(Arc::new(document_files.clone()))
    .with_illustrator_files(Arc::new(document_files));

    tracing::info!("initialized document tool context");

    let attachment_provider = attachment::provider::AttachmentProvider {
        document: documents_inbound::attachment::DocumentAttachmentService::new(
            document_tool_context.service.clone(),
            document_tool_context.entity_access_service.clone(),
            document_tool_context.lexical_client.clone(),
        ),
        email_thread: email_inbound::attachment::EmailAttachmentService::new(
            email_service_for_tools.clone(),
            entity_access_service.clone(),
        ),
        chat: ai_chat_inbound::attachment::ChatAttachmentService::new(
            Arc::new(ai_chat_outbound::postgres::PgChatRepo::new(
                db.clone(),
                owned_entity_registrar.clone(),
            )),
            entity_access_service.clone(),
        ),
        channel: channels_inbound::attachment::ChannelAttachmentService::new(
            Arc::new(PgChannelsRepo::new(db.clone())),
            entity_access_service.clone(),
        ),
        static_file: static_file_inbound::attachment::StaticFileAttachmentService::new(Arc::new(
            static_file_outbound::CdnStaticFileRepo::new(StaticFileServiceUrl::new()?.to_string()),
        )),
    };
    let message_service = Arc::new(
        ai_chat_core::service::MessageServiceImpl::new(
            ai_chat_outbound::postgres::PgChatRepo::new(db.clone(), owned_entity_registrar.clone()),
            attachment_provider,
        )
        .with_event_broker(macro_event_broker.clone()),
    );

    tracing::info!("initialized attachment provider");

    let properties_tool_context = agent_tools::build_properties_tool_context(
        properties_service.clone(),
        entity_access_service.clone(),
    )
    .with_whole_day_dates(whole_days.clone());

    tracing::info!("initialized properties tool context");

    // The AI billing gate below and the email tools' send-as lookup both
    // reach the authentication service.
    let auth_service_client = Arc::new(auth_rpc_client);
    let user_email_service = Arc::new(
        EmailServiceImpl::new(
            EmailPgRepo::new(
                db.clone(),
                std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
            )
            .with_rule_discovery(Arc::new(
                crm_outbound::email_rule_discovery::PgEmailRuleDiscovery,
            )),
            FrecencyQueryServiceImpl::new(FrecencyPgStorage::new(db.clone())),
            email_outbound::sqs_enqueuer::SqsEmailEnqueuer(sqs_client.clone()),
            crm_service.clone(),
            entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
                entity_access_management_outbound::PgRepository::new(db.clone()),
            ),
            0,
        )
        // Lets `SendEmail`'s `from` name a verified send-as alias of an inbox.
        .with_sender_provider(email_outbound::GmailSenderProvider::new(
            gmail_client::GmailClient::without_watch(),
            email_outbound::GmailTokenProviderImpl::lazy(
                (*redis_client).clone(),
                auth_service_client.clone(),
            ),
        ))
        .with_macro_event_broker(macro_event_broker.clone()),
    );
    let email_tool_context = email_inbound::toolset::EmailToolContext::new(
        user_email_service.clone(),
        Arc::new(email_core::ports::NoOpGmailTokenProvider),
        Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
            db.clone(),
        ))),
        lexical_client.clone(),
    )
    .with_attachment_sender(
        agent_tools::email_attachments::build_email_attachment_sender(
            user_email_service.clone(),
            EmailPgRepo::new(
                db.clone(),
                std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
            ),
            document_tool_context.service.clone(),
        )
        .await,
    );

    tracing::info!("initialized email tool context");

    let call_service = CallServiceImpl::new(
        PgCallRepo::new(
            db.clone(),
            std::sync::Arc::new(channels_outbound::channel_name::PgChannelNames::new(
                db.clone(),
            )),
        ),
        NoOpCallRtcClient,
        NoOpConnectionService,
        (*entity_access_service).clone(),
        NoOpNotificationIngress,
        None::<S3RecordingStorage>,
        String::new(),
    );
    let call_tool_context = CallToolContext::new(call_service, (*entity_access_service).clone());

    tracing::info!("initialized call tool context");

    let chat_tool_context = ai_chat_inbound::toolset::ChatToolContext::new(
        ai_chat_core::service::ChatServiceImpl::new(
            ai_chat_outbound::postgres::PgChatRepo::new(db.clone(), owned_entity_registrar.clone()),
            Arc::new(ai_toolset::AsyncToolCollection::new()),
            (),
            entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
                entity_access_management_outbound::PgRepository::new(db.clone()),
            ),
        ),
        (*entity_access_service).clone(),
    );

    tracing::info!("initialized chat tool context");

    let channel_tool_context = agent_tools::build_channel_tool_context_with_side_effects(
        db.clone(),
        lexical_client.clone(),
        &side_effect_clients,
    );
    let user_permissions_service = Arc::new(
        roles_and_permissions_core::service::UserRolesAndPermissionsServiceImpl::new(
            roles_and_permissions_outbound::pgpool::MacroDB::new(db.clone()),
        ),
    );

    // The AI billing gate reads allowances, credits, and overage state here;
    // collection (Stripe) lives in the authentication service, which the
    // recorder below asks to settle once a payer runs past their allowance
    // and ENABLE_AI_USAGE_BILLING is enabled. This instance never settles.
    let ai_pricing = config.ai_pricing();
    let ai_billing = Arc::new(
        ai_billing_core::BillingServiceImpl::new(
            ai_billing_outbound::RolesTeamsEntitlementSource::new(
                (*user_permissions_service).clone(),
                teams_outbound::team_repo::TeamRepositoryImpl::new(db.clone()),
            ),
            ai_billing_outbound::PgUsageReader::new(db.clone()),
            ai_billing_outbound::PgBillingRepo::new(db.clone(), ai_pricing),
            ai_billing_outbound::RpcPaymentGateway::new(&auth_service_client),
            ai_pricing,
        )
        .with_enforcement(config.enable_ai_usage_enforcement),
    );
    let admission: Arc<dyn ai_billing_core::AiAdmissionService> =
        Arc::new(ai_billing_core::BillingAdmissionService::new(
            ai_billing.clone(),
            config.enable_ai_usage_enforcement,
        ));
    let recorder: Arc<dyn ai_usage_core::UsageRecorder> =
        Arc::new(ai_billing_outbound::SettlingUsageRecorder::new(
            Arc::new(
                ai_usage_core::service::UsageServiceImpl::new(ai_usage_outbound::PgUsageRepo::new(
                    db.clone(),
                ))
                .with_enforcement(config.enable_ai_usage_enforcement),
            ),
            ai_billing.clone(),
            ai_billing_outbound::RpcSettlementTrigger::new(auth_service_client.as_ref().clone()),
            config.enable_ai_usage_billing,
        ));

    // Per-attempt observations use a separate journal and never feed the
    // legacy settlement trigger, which remains counted-usage-only and gated by
    // ENABLE_AI_USAGE_BILLING.
    let recorder = ai_usage_core::with_tracking(
        recorder,
        ai_usage_outbound::composition::pg_tracking(db.clone()),
    );
    // What an agent session's or a routine step's code spends through these
    // endpoints counts toward the session or run its credential proves.
    let recorder = ai_usage_core::for_requests(recorder, || ai_usage_core::RequestAttribution {
        agent_session_id: agent_attribution::context::current_session(),
        routine: crate::routine_code::current_run(),
    });

    let decision_classifier = config
        .typesafe_api_key
        .value()
        .map(crate::typesafe_jev)
        .transpose()
        .context("failed to configure the decision classifier")?
        .map(|provider| jev_classifier_core::JevClassifier::new(provider, recorder.clone()));
    let decisions = Arc::new(jev_classifier_core::decisions::DecisionServiceImpl::new(
        decision_classifier,
        admission.clone(),
    ));
    let tool_free_completions = Arc::new(
        crate::cognition::service::structured_completion::ToolFreeCompletionService::new(
            recorder.clone(),
        ),
    );

    // The import pipeline: staged/imported external items, Slack discovery,
    // and the Notion page import job. Built before the tool service context
    // so the chat toolset gets a wired import context. Granola's webhook
    // secrets are sealed with a key derived from the MCP credentials key.
    let mcp_encryption_key = integration_catalog::config::CredentialsKey::from_base64(
        config.mcp_credentials_key_secret_name.as_ref(),
    )
    .map_err(|report| anyhow::anyhow!("invalid MCP credentials encryption key: {report:?}"))?;
    let granola_signing_key = *mcp_encryption_key.as_bytes();
    let connections = Arc::new(composed.connectors.clone());

    // One flag client for this server's per-user rollouts. Without a PostHog
    // key there is none: Granola backfill stays off and memory refresh runs.
    let feature_flags =
        agent_tools::service_feature_flags(&flag_settings, config.posthog_api_key.value())?;
    let granola_sync: Option<Arc<dyn granola_sync_core::service::SyncService>> =
        Some(Arc::new(granola_sync_core::service::Service {
            repo: granola_sync_outbound::pg_repo::PgSyncRepository::new(
                db.clone(),
                &granola_signing_key,
            ),
            granola: granola_sync_outbound::api::GranolaApi(Arc::clone(&connections)),
            accounts: granola_sync_outbound::accounts::ConnectedAccounts(Arc::clone(&connections)),
            verifier: granola_sync_outbound::signature::StandardWebhooks,
            calls: Arc::new(call_core::imports::CallImportServiceImpl(
                call_outbound::pg_imported_call_repo::PgImportedCallRepository::new(db.clone()),
                macro_event_broker.clone(),
            )),
            backfill_rollout: Arc::new(granola_sync_outbound::rollout::FlaggedBackfill(
                feature_flags.clone(),
            )),
            public_url: public_url.to_string(),
        })
            as Arc<dyn granola_sync_core::service::SyncService>);
    let granola_worker = granola_sync
        .as_ref()
        .map(|service| tokio::spawn(granola_sync_inbound::run_worker(service.clone())));

    // Nudges the user's connected clients when import rows flip, so setup
    // sections and chat surfaces update immediately instead of on the next
    // poll (see import_outbound::gateway_notifier).
    let import_notify =
        import_outbound::gateway_notifier::gateway_import_notify(connection_gateway_client.clone());

    let initiative_tool_context = agent_tools::build_initiative_tool_context(
        db.clone(),
        &document_tool_context,
        properties_service.clone(),
        entity_access_service.clone(),
        macro_event_broker.clone(),
    );

    let time_tracking_tool_context = agent_tools::build_time_tracking_tool_context(
        db.clone(),
        entity_access_service.clone(),
        macro_event_broker.clone(),
        connection_gateway_client.as_ref().clone(),
        event_broker_tracker.clone(),
        side_effect_clients.feature_flags.clone(),
    );

    let databases_tool_context = agent_tools::build_databases_tool_context(
        db.clone(),
        entity_access_service.clone(),
        agent_tools::ToolTableEventPublisher::Gateway(
            databases_outbound::gateway_event_publisher::GatewayTableEventPublisher::new(
                connection_gateway_client.as_ref().clone(),
            ),
        ),
        agent_tools::MaybeToolEventBroker::Real(macro_event_broker.clone()),
    );
    let project_tool_context = agent_tools::build_project_tool_context(
        db.clone(),
        macro_event_broker.clone(),
        entity_access_service.clone(),
        document_tool_context.service.clone(),
        user_email_service.clone(),
        databases_tool_context.service.clone(),
    );

    let crm_tool_context = agent_tools::build_crm_tool_context(
        db.clone(),
        side_effect_clients.feature_flags.clone(),
        Arc::new(
            crm_outbound::company_logo_images::StaticCompanyLogoImages::new(
                side_effect_clients.static_files.clone(),
                service_urls::ImageProxyServiceUrl::new()?.as_ref(),
                &internal_api_key,
            )?,
        ),
        Some(crm_record_changes),
    );
    let pipeline_tool_context = agent_tools::build_pipeline_tool_context(
        db.clone(),
        &databases_tool_context,
        &crm_tool_context,
    );
    let merge_tool_context = agent_tools::build_merge_tool_context(
        db.clone(),
        &databases_tool_context,
        side_effect_clients.feature_flags.clone(),
        agent_tools::MaybeToolEventBroker::Real(macro_event_broker.clone()),
        Some(agent_tools::merge_sharing_notices(
            notification_ingress_service.clone(),
        )),
    );
    let entity_creator = Arc::new(agent_tools::ToolEntityCreator {
        notion_link_editor: Some(agent_tools::NotionLinkEditor::new(
            document_tool_context.lexical_client.clone(),
            sync_service_client.clone(),
            document_tool_context.document_permission_jwt_secret.clone(),
        )),
        document_creator: document_tool_context.creator.clone(),
        entity_access_service: entity_access_service.clone(),
        channel_service: channel_tool_context.service.clone(),
        task_properties: task_properties_for_import,
        document_properties: document_properties_for_import.with_whole_day_dates(whole_days),
        team_repository: agent_tools::build_team_repository(db.clone()),
        initiative_service: initiative_tool_context.service.clone(),
        project_service: project_tool_context.service.clone(),
        databases_service: databases_tool_context.service.clone(),
        document_service: document_tool_context.service.clone(),
    });
    let import_service = Arc::new(
        import_core::service::ImportServiceImpl::new(
            agent_tools::build_import_repo(db.clone()),
            Arc::clone(&connections),
            entity_creator.clone(),
            recorder.clone(),
        )
        .with_slack_source(Arc::new(
            import_outbound::mcp_slack_source::McpSlackSource::new(Arc::clone(&connections)),
        ))
        .with_tracker_connections(
            Arc::new(import_linear::client::LinearConnections::new(Arc::clone(
                &connections,
            ))),
            Arc::new(import_jira::client::JiraConnections::new(Arc::clone(
                &connections,
            ))),
            Arc::new(import_asana::client::AsanaConnections::new(Arc::clone(
                &connections,
            ))),
        )
        .with_clickup(Arc::new(import_clickup::client::ClickupConnections::new(
            Arc::clone(&connections),
        )))
        .with_import_rollout(agent_tools::import_rollout(
            side_effect_clients.feature_flags.clone(),
        ))
        .with_notion_connections(Arc::new(
            import_notion_outbound::connected::ConnectedNotion::new(Arc::clone(&connections)),
        ))
        .with_hubspot(Arc::new(import_hubspot_outbound::client::HubspotApi::new(
            Arc::clone(&connections),
        )))
        .with_attio(Arc::new(import_attio_outbound::client::AttioApi::new(
            Arc::clone(&connections),
        )))
        .with_crm_writer(Arc::new(agent_tools::CrmRecordWriter::new(
            &crm_tool_context,
            &pipeline_tool_context,
            entity_creator.clone(),
        )))
        .with_drive(
            Arc::new(import_drive_outbound::client::DriveApi::new(Arc::clone(
                &connections,
            ))),
            Arc::new(agent_tools::DriveDocumentWriter::new(
                entity_creator,
                document_tool_context.awaited_creator(),
                document_tool_context.sync_service_client.as_ref().clone(),
            )),
        )
        .with_admission(admission.clone())
        .with_notifier(import_notify)
        .with_job_shutdown(import_jobs.shutdown.clone(), import_jobs.tracker.clone()),
    );

    // Notion workspace imports outlive the process running them: on shutdown
    // a running job hands its run over, and the sweeper adopts runs whose
    // process stopped holding them (other replicas' live runs are leased, so
    // it leaves them alone). Slack and single-page jobs heal on read. This is
    // the process's only sweeper.
    import_jobs.tracker.spawn({
        let import_service = import_service.clone();
        let shutdown = import_jobs.shutdown.clone();
        async move { import_service.sweep_stalled_notion_imports(shutdown).await }
    });
    tracing::info!("initialized import service");

    let databases_sql_tool_context = agent_tools::build_databases_sql_tool_context(
        &databases_tool_context,
        soup_service.clone(),
        db.clone(),
        side_effect_clients.feature_flags.clone(),
    );
    let crm_transfer_tool_context = agent_tools::build_crm_transfer_tool_context(
        &pipeline_tool_context,
        &crm_tool_context,
        &document_tool_context,
    );

    let calendar_tool_context = agent_tools::build_calendar_tool_context(
        db.clone(),
        CalendarServiceUrl::new()?,
        internal_api_key.clone(),
        call_tool_context.service.clone(),
        AppServiceUrl::new()?,
        macro_env_var::maybe_read_env("ENABLE_CALENDAR_ADD_SHARED_EVENT")
            .and_then(|value| value.parse::<bool>().ok())
            .unwrap_or(false),
    );
    let forms_tool_context = agent_tools::build_forms_tool_context(
        db.clone(),
        &document_tool_context,
        &databases_tool_context,
        &calendar_tool_context,
        Some(connection_gateway_client.as_ref().clone()),
        agent_tools::MaybeToolEventBroker::Real(macro_event_broker.clone()),
        agent_tools::FormsToolConfig {
            app_origin: service_urls::AppServiceUrl::new()?.to_string(),
            editing_worker_url: config.ai_editing_worker_url.clone(),
            static_files: static_file_service_client::StaticFileServiceClient::new(
                internal_api_key.clone(),
                service_urls::StaticFileServiceUrl::new()?.to_string(),
            ),
        },
    );

    let cognition_service: Arc<dyn cognition_core::Cognition> = Arc::new(
        super::in_process::InProcessCognition::new(
            (*user_permissions_service).clone(),
            admission.clone(),
            tool_free_completions.clone(),
            decisions.clone(),
        )
        .map_err(rootcause::Report::into_anyhow)?,
    );

    let tool_service_context = agent_tools::ToolServiceContext {
        memory_tool_context: agent_tools::memory::build_memory_tool_context(
            db.clone(),
            recorder.clone(),
        ),
        cognition_tool_context: agent_tools::ToolCognitionToolContext {
            service: Some(Arc::clone(&cognition_service)),
        },
        connector_tool_context: agent_tools::build_connector_tool_context(Some(
            &composed.connectors,
        )),
        search_service_client: search_service_client.clone(),
        soup_service: soup_service.clone(),
        email_service: email_service_for_tools.clone(),
        activity_service: agent_tools::build_activity_read_service(
            db.clone(),
            properties_service,
            entity_access_service.clone(),
        ),
        image_generation_tool_context: agent_tools::build_image_generation_tool_context(
            &document_tool_context,
            agent_tools::build_image_generator_from_env(),
            recorder.clone(),
        )?,
        message_tool_context: agent_tools::build_message_tool_context(&document_tool_context),
        document_tool_context: document_tool_context.clone(),
        properties_tool_context: properties_tool_context.clone(),
        email_tool_context: email_tool_context.clone(),
        call_tool_context: call_tool_context.clone(),
        booking_management_tool_context: agent_tools::build_booking_management_tool_context(
            CalendarServiceUrl::new()?,
            internal_api_key.clone(),
            config.environment,
        ),
        booking_link_tool_context: agent_tools::build_booking_link_tool_context(
            db.clone(),
            config.environment,
        ),
        calendar_tool_context,
        team_calendar_tool_context: agent_tools::build_team_calendar_tool_context(
            db.clone(),
            macro_env_var::maybe_read_env("CALENDAR_TEAM_SHARING_ENABLED")
                .and_then(|value| value.parse::<bool>().ok())
                .unwrap_or(false),
        ),
        notification_tool_context: notification_tool_context.clone(),
        item_notification_preference_tool_context:
            agent_tools::build_item_notification_preference_tool_context(db.clone()),
        databases_tool_context,
        forms_tool_context,
        databases_sql_tool_context,
        import_tool_context: import_core::toolset::ImportToolContext::wired(import_service.clone()),
        chat_tool_context,
        channel_tool_context,
        channel_media_upload_tool_context: agent_tools::build_channel_media_upload_tool_context()?,
        bot_tool_context: agent_tools::build_bot_tool_context(
            db.clone(),
            agent_tools::MaybeToolEventBroker::Real(macro_event_broker.clone()),
            entity_access_service.clone(),
            DocumentStorageServiceUrl::new()?.to_string(),
            Some(composed.connectors.clone()),
        ),
        read_agent_session_context: agent_tools::build_read_agent_session_context(
            db.clone(),
            entity_access_service.clone(),
        ),
        coding_agent_tool_context,
        project_tool_context,
        favorites_tool_context: agent_tools::build_favorites_tool_context(
            favorites_service,
            entity_access_service.clone(),
        ),
        initiative_tool_context,
        time_tracking_tool_context,
        team_tool_context: agent_tools::build_team_tool_context(db.clone()),
        crm_tool_context,
        pipeline_tool_context,
        merge_tool_context,
        crm_transfer_tool_context,
        skill_tool_context: agent_tools::build_skill_tool_context(
            search_service_client.clone(),
            soup_service.clone(),
            &document_tool_context,
        ),
        schedule_tool_context,
        web_search_provider: agent_tools::build_web_search_provider_from_env(),
        admission,
        recorder,
        usage_context: ai_usage_core::UsageContext::system(ai_usage_core::AiFeature::Chat),
    };
    let all_tools = agent_tools::tools_for(agent_tools::AiHost::Chat);
    let all_tools_toolset = all_tools.toolset.clone();
    let all_tools_prompt: Arc<dyn std::fmt::Display + Send + Sync> =
        Arc::new(all_tools.prompt.to_string());

    // Build memory service
    let memory_service = Arc::new(agent_tools::memory::build_memory_service(
        db.clone(),
        tool_service_context.clone(),
    ));

    tracing::info!("initialized memory service");

    // Build the AI cost service. It backs both the admin query/pricing router
    // and the usage recorder threaded through the tool service context.
    let usage_service = Arc::new(
        ai_usage_core::service::UsageServiceImpl::new(ai_usage_outbound::PgUsageRepo::new(
            db.clone(),
        ))
        .with_enforcement(config.enable_ai_usage_enforcement),
    );

    tracing::info!("initialized ai cost service");

    let onboarding_service = Arc::new(onboarding_core::service::OnboardingServiceImpl::new(
        onboarding_outbound::pg_onboarding_repo::PgOnboardingRepo::new(db.clone()),
        Arc::clone(&connections),
    ));

    tracing::info!("initialized onboarding service");

    // The `/connectors` routes and the public callbacks over the process's
    // connectors, recording connects and disconnects for product analytics.
    let integration_analytics =
        IntegrationAnalytics::from_config(&config, service_urls::PosthogUrl::new()?, &db);
    let catalog_admin_state = integrations_inbound::catalog_admin::CatalogAdminRouterState::new(
        composed.catalog_admin.clone(),
        authorization_state.clone(),
    );
    let connectors_state = integrations_inbound::axum_router::ConnectorsRouterState::new(
        composed.connectors.clone(),
        composed.catalog.clone(),
        authorization_state.clone(),
    )
    .with_importable(importable_apps()?);
    // Imports still being rolled out show as importable only where their
    // flag is on (`Importable::with_flagged`).
    let connectors_state = match side_effect_clients.feature_flags.clone() {
        Some(flags) => connectors_state.with_import_flags(Arc::new(flags)),
        None => connectors_state,
    }
    .with_connected_hook(integrations_inbound::each_of(
        std::iter::once(integration_analytics.hook(IntegrationChange::Connected))
            .chain(
                granola_sync
                    .clone()
                    .map(granola_sync_inbound::connected_hook),
            )
            .collect(),
    ))
    .with_removed_hook(integration_analytics.hook(IntegrationChange::Disconnected))
    // A teammate's connections are its owner's to change.
    .with_managed_accounts(Arc::new(super::teammate_owners::TeammateOwners(
        team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(db.clone()),
    )));
    let callbacks_state = integrations_inbound::callbacks::CallbacksState::new(
        Arc::new(composed.connectors.clone()),
        composed.client_metadata.clone(),
    )
    .with_connected_hook(integration_analytics.hook(IntegrationChange::Connected));

    let cancellation = tokio_util::sync::CancellationToken::new();
    if !matches!(config.environment, Environment::Local) {
        // Without a PostHog key there is no kill switch, and refresh runs.
        super::memory_schedule::start(
            memory_service.clone(),
            feature_flags.clone(),
            &event_broker_tracker,
            cancellation.clone(),
        )?;
    }
    let translation_service = Arc::new(message_translation_core::TranslationService::new(
        message_translation_outbound::RedisTranslationCache((*redis_client).clone()),
        message_translation_outbound::GeminiTranslator(tool_service_context.recorder.clone()),
        Arc::new(
            super::service::translation_source::AuthorizedTranslationSource {
                messages: document_tool_context.messages.clone(),
                emails: email_core::message_body::MessageBodyService::new(
                    email_outbound::EmailPgRepo::new(
                        db.clone(),
                        Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
                    ),
                    (*entity_access_service).clone(),
                ),
                access: entity_access_service.clone(),
            },
        ),
        Arc::new(message_translation_outbound::LexicalTextMasking(
            lexical_client.clone(),
        )),
        // Without a PostHog key translation stays off.
        Arc::new(message_translation_outbound::FlagTranslationRollout(
            agent_tools::service_feature_flags(&flag_settings, config.posthog_api_key.value())?,
        )),
    ));
    let router = api::build_router(ApiContext {
        db: db.clone(),
        sqs_client: Arc::new(sqs_client),
        document_storage_client: Arc::new(document_storage_client),
        search_service_client,
        authorization_state,
        user_permissions_service,
        non_user_owners,
        ai_admission: tool_service_context.admission.clone(),
        decisions,
        tool_free_completions,
        ai_billing,
        internal_api_key: config.internal_api_key.clone(),
        config: Arc::new(config),
        notification_ingress_service,
        connection_repo: connection_manager.persistence,
        connection_gateway_client,
        soup_service,
        email_service: email_service_for_tools,
        stream_repo,
        document_tool_context,
        memory_service,
        usage_service,
        properties_tool_context,
        email_tool_context: email_tool_context.clone(),
        call_tool_context,
        tool_service_context,
        all_tools: all_tools_toolset,
        all_tools_prompt,
        entity_access_service,
        message_service,
        ai_stream_registry: service::ai_stream_registry::AiStreamRegistry::new(
            redis_client.clone(),
        ),
        translation_service,
        web_rate_limiter: rate_limit_core::RateLimitServiceImpl {
            repo: rate_limit_outbound::redis::RedisRateLimitAdapter {
                redis: (*redis_client).clone(),
            },
        },
        connectors_state,
        catalog_admin_state,
        callbacks_state,
        vendor_routes: composed.vendor_routes(),
        connectors: composed.connectors.clone(),
        granola_sync,
        import_service,
        onboarding_service,
        macro_event_broker: macro_event_broker.clone(),
    });
    let workers = granola_worker
        .into_iter()
        .map(tokio_util::task::AbortOnDropHandle::new)
        .collect();
    Ok(CognitionRuntime {
        router,
        cognition: cognition_service,
        workers,
        cancellation,
    })
}

/// The apps Macro imports from, and what each import reads: Linear, Jira,
/// ClickUp, Asana and Notion through the app's REST API, Slack's channels and
/// the agent-led imports (the web's connector-import catalog) through the
/// app's MCP tools. Asana is a Pipedream connection, which offers both, so it
/// stays importable as an agent-led import while its rollout flag is off.
/// Google Drive's reviewed import reads its REST API, through a connection
/// that downloads file contents, where its rollout flag is on; elsewhere it
/// stays an agent-led import.
fn importable_apps() -> anyhow::Result<integrations_inbound::dto::Importable> {
    use integrations_core::models::ConnectorId;
    use {integrations_inbound::dto::ImportSurface, integrations_inbound::dto::Importable};

    let mut importable = Importable::new();
    for (slug, surface) in [
        ("linear", ImportSurface::Api),
        ("jira", ImportSurface::Api),
        ("clickup", ImportSurface::Api),
        ("attio", ImportSurface::AccountApi),
        ("asana", ImportSurface::Api),
        ("notion", ImportSurface::Api),
        ("slack", ImportSurface::Mcp),
        ("airtable_oauth", ImportSurface::Mcp),
        ("box", ImportSurface::Mcp),
        ("close", ImportSurface::Mcp),
        ("confluence", ImportSurface::Mcp),
        ("dropbox", ImportSurface::Mcp),
        ("github", ImportSurface::Mcp),
        ("google", ImportSurface::Mcp),
        ("hubspot", ImportSurface::Mcp),
        ("microsoft", ImportSurface::Mcp),
        ("monday", ImportSurface::Mcp),
        ("salesforce_rest_api", ImportSurface::Mcp),
        ("trello", ImportSurface::Mcp),
    ] {
        importable = importable.with(
            ConnectorId::parse(slug).context("an import's app slug is not an app slug")?,
            surface,
        );
    }
    let drive = import_core::models::ImportSource::GoogleDrive;
    let app = drive.connector()?;
    Ok(match drive.rollout_flag() {
        Some(flag) => importable.with_flagged(app, ImportSurface::DownloadApi, flag),
        None => importable.with(app, ImportSurface::DownloadApi),
    })
}
