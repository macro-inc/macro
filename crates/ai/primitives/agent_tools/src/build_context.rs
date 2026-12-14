//! Builds a [`ToolServiceContext`] from environment variables.
//!
//! Services that host the AI tools (e.g. `memory`, `scheduled_action`) call
//! [`build_tool_service_context_from_env`] to wire up the shared context
//! instead of duplicating the wiring logic.

use crate::tool_context::{
    ChannelSideEffectClients, NoOpCallRtcClient, NoOpConnectionService, NoOpNotificationIngress,
    NoOpSnsEndpointManager, ToolImportToolContext, ToolNotificationQueue, ToolServiceContext,
};
use anyhow::Context;
use bots_outbound::pg_bots_repo::PgBotsRepo;
use channels_core::list_service::ChannelListServiceImpl;
use channels_outbound::pg_channels_repo::PgChannelsRepo;
use connection_gateway_client::ConnectionGatewayClient;
use documents_core::models::CloudFrontConfig;
use documents_inbound::toolset::DocumentToolContext;
use documents_outbound::editing_worker_client::ReqwestEditingWorkerClient;
use documents_outbound::pg_document_repo::PgDocumentRepo;
use documents_outbound::s3_upload_url::S3UploadUrlAdapter;
use email_core::ports::ReadonlyEmailPreviewAdapter;
use email_core::service::EmailServiceImpl;
use email_outbound::EmailPgRepo;
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use entity_registry_core::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use frecency_core::services::FrecencyQueryServiceImpl;
use frecency_outbound::postgres::FrecencyPgStorage;
use image_generation_outbound::gemini::GeminiImageGenerator;
use lexical_client::LexicalClient;
use macro_env::Environment;
use macro_env_var::{env_var, maybe_env_var};
use notification_outbound::queue::SqsQueue;
use notification_outbound::repository::DbNotificationRepository;
use readonly_pool::ReadOnlyPool;
use rootcause::compat::anyhow1::IntoAnyhow;
use secretsmanager_client::{SecretManager, SecretsManager};
use service_urls::{
    AiEditingWorkerUrl, AppServiceUrl, CalendarServiceUrl, ConnectionGatewayUrl,
    DocumentStorageServiceUrl, LexicalServiceUrl, SyncServiceUrl,
};
use soup_core::service::SoupImpl;
use soup_outbound::pg_soup_repo::PgSoupRepo;
use std::sync::Arc;
use sync_service_client::SyncServiceClient;
use tokio_util::task::TaskTracker;
use {
    foreign_entity_core::service::ForeignEntityServiceImpl,
    foreign_entity_outbound::pg_foreign_entity_repo::PgForeignEntityRepo,
};
use {
    github_pull_requests_core::service::GithubPullRequestServiceImpl,
    github_pull_requests_outbound::pg_github_pull_request_repo::PgGithubPullRequestRepo,
};
use {
    image_generation_core::ports::ImageGenerator,
    image_generation_core::ports::UnconfiguredImageGenerator,
};
use {
    notification_core::service::NotificationReaderService,
    notification_core::service::PlatformArnConfig,
};

env_var! {
    struct ToolContextEnvVars {
        SyncServiceAuthKey,
        DocumentStorageBucket,
        DocxDocumentUploadBucket,
        DocumentStorageServiceCloudfrontDistributionUrl,
        DocumentStorageServiceCloudfrontSignerPublicKeyId,
        DocumentStorageServiceCloudfrontSignerPrivateKeySecretName,
        DocumentPermissionJwt,
        InternalApiKey,
        KafkaBrokers,
    }
}

maybe_env_var! {
    struct ToolContextMaybeEnvVars {
        EnableEmailScheduledQueue,
        EnableGmailOpsQueue,
        EnableNotificationQueue,
        PosthogApiKey,
    }
}

maybe_env_var! {
    struct GoogleGenerativeAiApiKey;
}

/// The flag reader for service-wide flags, from the host's flag settings,
/// or `None` when flags come from PostHog and there is no project key. The
/// key is optional because these tools are built into hosts whose Doppler
/// configs have none (the MCP server).
pub fn service_feature_flags(
    flags: &feature_flags_outbound::FlagSettings,
    posthog_api_key: Option<&str>,
) -> anyhow::Result<Option<feature_flags_outbound::FeatureFlagsClient>> {
    feature_flags_outbound::FeatureFlagsClient::optional(
        flags,
        posthog_api_key,
        std::time::Duration::from_secs(3),
    )
    .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))
}

/// The text-to-image provider for the GenerateImage tool: Gemini's Nano
/// Banana model when `GOOGLE_GENERATIVE_AI_API_KEY` is set, otherwise the
/// unconfigured generator, whose calls fail with a clear message rather than
/// keeping the host from booting.
pub fn build_image_generator_from_env() -> Arc<dyn ImageGenerator> {
    match GoogleGenerativeAiApiKey::new()
        .as_ref()
        .and_then(|key| key.value())
        .filter(|key| !key.trim().is_empty())
    {
        Some(key) => Arc::new(GeminiImageGenerator::new(key.to_string())),
        None => {
            tracing::warn!("GOOGLE_GENERATIVE_AI_API_KEY is not set; GenerateImage is disabled");
            Arc::new(UnconfiguredImageGenerator)
        }
    }
}

/// Compose shared AI generation and decisions using existing service credentials.
/// The cognition service owns admission, model access, and usage recording.
pub fn build_cognition_tool_context() -> anyhow::Result<crate::ToolCognitionToolContext> {
    let client = cognition_outbound::CognitionClient::new(
        service_urls::DocumentCognitionServiceUrl::new()?.as_ref(),
        &macro_auth::InternalApiKey::new()?,
        ai_chat_core::models::FREE_MODEL,
    )
    .map_err(rootcause::Report::into_anyhow)?;
    Ok(crate::ToolCognitionToolContext {
        service: Some(Arc::new(client)),
    })
}

/// Builds a [`ToolServiceContext`] by reading the required environment
/// variables and wiring up all the shared services.
///
/// In `Develop` and `Production`, secret env vars (`SYNC_SERVICE_AUTH_KEY`
/// and `DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_SIGNER_PRIVATE_KEY_SECRET_NAME`)
/// are treated as AWS Secrets Manager secret names and resolved through the
/// secrets manager. In `Local`, their values are used directly.
///
/// Required env vars: `SYNC_SERVICE_AUTH_KEY`, `DOCUMENT_STORAGE_BUCKET`,
/// `DOCX_DOCUMENT_UPLOAD_BUCKET`,
/// `DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_DISTRIBUTION_URL`,
/// `DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_SIGNER_PUBLIC_KEY_ID`,
/// `DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_SIGNER_PRIVATE_KEY_SECRET_NAME`,
/// `INTERNAL_API_KEY` (presented to the lexical service, to the image proxy
/// for company logo imports and to the connection gateway for realtime
/// channel side effects), `KAFKA_BROKERS`.
///
/// Import and connector tools run on `connectors`; a host without them
/// leaves those tools unwired.
///
/// `TYPESAFE_API_KEY` enables the memory privacy judge; without it every memory
/// save is refused.
///
/// Service URLs come from `service_urls` and queue names from `macro_queues`.
/// Both check optional `OVERRIDE_*` env vars before environment defaults.
///
/// Queue wiring is opt-in via boolean flags (default `false`); the queue name
/// itself comes from `macro_queues` when enabled:
/// - `ENABLE_EMAIL_SCHEDULED_QUEUE`
/// - `ENABLE_GMAIL_OPS_QUEUE` (if disabled, thread-label updates can't enqueue Gmail sync ops)
/// - `ENABLE_NOTIFICATION_QUEUE` (if disabled, notification status updates skip push clearing)
///
/// `ATTACHMENT_BUCKET` (the email service's draft attachment bucket) is
/// optional; without it `SendEmail` refuses attachments but still sends.
///
/// `enforcement` is validated by the host at startup and shared with all other
/// AI entry points. It configures quota admission here and must be the policy
/// `recorder` was composed with. `pricing` is the host's mandatory AI pricing
/// configuration, shared with every other billing component it composes.
///
/// `recorder` is the host's configured usage recorder, shared by every tool in
/// the context that calls a model. The host composes it so that one process
/// records, counts, and requests settlement for usage one way: through
/// [`ai_billing_outbound::composition::pg_settling_recorder`] where its usage is
/// chargeable, or [`ai_usage_outbound::composition::pg_recorder_with_enforcement`] where it is not.
///
/// `event_task_tracker` tracks event publishes started by the context. Callers
/// must retain the original tracker, pass a clone here, and close and drain the
/// original after the host stops broker-backed work.
///
/// `import_jobs` runs the context's Notion workspace imports; the host calls
/// [`crate::ImportJobs::hand_over`] on shutdown so they move to another
/// process instead of waiting for their leases to lapse.
///
/// `connectors` is the host's one connectors composition: the connector
/// tools, imports and agent app pins run on it. `None` on a host without
/// connectors.
///
/// `sender_provider` lists an inbox's verified send-as aliases, so the email
/// tools' `from` can name one; hosts without Gmail access pass
/// [`email_core::senders::UnavailableEmailSenderProvider`].
///
/// `search_client` serves unified and channel-name searches for the search and
/// skill tools: an mTLS gRPC client in `agent_harness_service`, an in-process
/// DSS adapter in `document_storage_service`, or an unavailable stub in hosts
/// without search access.
#[tracing::instrument(
    skip(
        pool,
        event_task_tracker,
        import_jobs,
        recorder,
        connectors,
        sender_provider,
        search_client
    ),
    err
)]
#[expect(
    clippy::too_many_arguments,
    reason = "each argument is a host-owned dependency"
)]
pub async fn build_tool_service_context_from_env(
    pool: sqlx::PgPool,
    event_task_tracker: TaskTracker,
    import_jobs: crate::ImportJobs,
    enforcement: ai_usage_core::AiUsageEnforcement,
    pricing: ai_billing_core::AiPricing,
    recorder: Arc<dyn ai_usage_core::UsageRecorder>,
    connectors: Option<&integrations_core::mcp_runtime::Connectors>,
    sender_provider: impl email_core::senders::EmailSenderProvider,
    flags: &feature_flags_outbound::FlagSettings,
    search_client: Arc<dyn document_storage_rpc::DynSearch>,
    crm_record_changes: Option<Arc<dyn crm_core::record_changes::RecordChanges>>,
) -> anyhow::Result<ToolServiceContext> {
    let env = ToolContextEnvVars::new()?;
    let maybe_env = ToolContextMaybeEnvVars::new();
    let environment = Environment::new_or_prod();
    let document_storage_service_url = DocumentStorageServiceUrl::new()?.to_string();
    let sync_service_url = SyncServiceUrl::new()?.to_string();
    let calendar_service_url = CalendarServiceUrl::new()?;
    let lexical_service_url = LexicalServiceUrl::new()?.to_string();
    let ai_editing_worker_url = AiEditingWorkerUrl::new()?.to_string();
    let connection_gateway_url = ConnectionGatewayUrl::new()?.to_string();

    let aws_config = macro_aws_config::get_macro_aws_config().await;
    let aws_sqs_client = aws_sdk_sqs::Client::new(&aws_config);
    let enable_email_scheduled_queue = maybe_env
        .enable_email_scheduled_queue
        .as_ref()
        .and_then(|v| v.value())
        .and_then(|v| v.parse::<bool>().ok())
        .unwrap_or(false);
    let enable_gmail_ops_queue = maybe_env
        .enable_gmail_ops_queue
        .as_ref()
        .and_then(|v| v.value())
        .and_then(|v| v.parse::<bool>().ok())
        .unwrap_or(false);
    let enable_notification_queue = maybe_env
        .enable_notification_queue
        .as_ref()
        .and_then(|v| v.value())
        .and_then(|v| v.parse::<bool>().ok())
        .unwrap_or(false);

    let mut sqs_client = sqs_client::SQS::new(aws_sqs_client.clone());
    if enable_email_scheduled_queue {
        let email_scheduled_queue = macro_queues::EmailScheduledQueue::new();
        sqs_client = sqs_client.email_scheduled_queue(email_scheduled_queue.as_ref());
    }
    if enable_gmail_ops_queue {
        let gmail_ops_queue = macro_queues::GmailOpsQueue::new();
        sqs_client = sqs_client.gmail_ops_queue(gmail_ops_queue.as_ref());
    }
    let notification_queue = if enable_notification_queue {
        let notification_queue = macro_queues::NotificationIngressQueue::new();
        ToolNotificationQueue::Sqs(SqsQueue::new(
            aws_sqs_client.clone(),
            notification_queue.to_string(),
        ))
    } else {
        ToolNotificationQueue::NoOp
    };

    let secretsmanager_client =
        SecretsManager::new(aws_sdk_secretsmanager::Client::new(&aws_config));

    let sync_service_auth_key = secretsmanager_client
        .get_maybe_secret_value(environment, env.sync_service_auth_key.as_ref())
        .await
        .context("failed to get sync service auth key from secrets manager")?
        .as_ref()
        .to_string();

    let cloudfront_signer_private_key = secretsmanager_client
        .get_maybe_secret_value(
            environment,
            env.document_storage_service_cloudfront_signer_private_key_secret_name
                .as_ref(),
        )
        .await
        .context("failed to get CloudFront signer private key from secrets manager")?
        .as_ref()
        .to_string();

    let sync_client = Arc::new(SyncServiceClient::new(
        sync_service_auth_key.clone(),
        sync_service_url,
    ));
    let lexical_client = LexicalClient::new(env.internal_api_key.to_string(), lexical_service_url);

    let frecency_storage = FrecencyPgStorage::new(pool.clone());
    let frecency_service = FrecencyQueryServiceImpl::new(frecency_storage.clone());
    let company_logo_images = Arc::new(
        crm_outbound::company_logo_images::StaticCompanyLogoImages::new(
            static_file_service_client::StaticFileServiceClient::with_timeout(
                env.internal_api_key.to_string(),
                service_urls::StaticFileServiceUrl::new()?.to_string(),
                std::time::Duration::from_secs(15),
            ),
            service_urls::ImageProxyServiceUrl::new()?.as_ref(),
            env.internal_api_key.as_ref(),
        )?,
    );
    let crm_service = crm_core::service::CrmServiceImpl::new(
        crm_outbound::companies_repo::CompaniesRepositoryImpl::new(pool.clone()),
        crm_outbound::no_op_resolver::NoOpCompanyMetadataResolver,
    )
    .with_company_logo_images(company_logo_images.clone());
    let email_service = EmailServiceImpl::new(
        EmailPgRepo::new(
            pool.clone(),
            std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
                pool.clone(),
            )),
        )
        .with_rule_discovery(Arc::new(
            crm_outbound::email_rule_discovery::PgEmailRuleDiscovery,
        )),
        frecency_service.clone(),
        email_core::ports::NoOpEnqueuer,
        crm_service.clone(),
        entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
            entity_access_management_outbound::PgRepository::new(pool.clone()),
        ),
        0,
    );
    let channels_service = ChannelListServiceImpl::new(
        PgChannelsRepo::new(pool.clone()),
        PgChannelsRepo::new(pool.clone()),
        frecency_storage,
    );
    let email_service_for_tools: Arc<crate::tool_context::ToolEmailService> =
        Arc::new(email_service.clone());
    let github_pull_request_service = GithubPullRequestServiceImpl::new(
        ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(pool.clone())),
        PgGithubPullRequestRepo::new(pool.clone()),
    );
    let favorites_service = crate::tool_context::build_favorites_service(pool.clone());
    let soup_service = Arc::new(
        SoupImpl::new(
            PgSoupRepo::new(ReadOnlyPool(pool.clone())),
            frecency_service,
            ReadonlyEmailPreviewAdapter(email_service),
            channels_service,
            call_core::service::CallRecordQueryServiceImpl::new(
                call_outbound::pg_call_repo::PgCallRepo::new(
                    pool.clone(),
                    std::sync::Arc::new(channels_outbound::channel_name::PgChannelNames::new(
                        pool.clone(),
                    )),
                ),
            ),
            crm_core::service::NoOpCrmService,
            github_pull_request_service,
        )
        .with_favorites(favorites_service.clone()),
    );

    let s3_client = macro_aws_config::s3_client().await;
    let document_files = documents_outbound::s3_document_files::S3DocumentFiles::new(
        pool.clone(),
        s3_client.clone(),
        env.document_storage_bucket.to_string(),
    );
    let word_pdf = documents_outbound::convert_word_pdf::ConvertServiceWordPdf::new(
        s3_client.clone(),
        env.document_storage_bucket.to_string(),
        service_urls::ConvertServiceUrl::new()?.to_string(),
        env.internal_api_key.to_string(),
    )?;
    let s3_upload_adapter = S3UploadUrlAdapter::new(
        s3_client.clone(),
        env.document_storage_bucket.to_string(),
        env.docx_document_upload_bucket.to_string(),
    );
    let owned_entity_registrar =
        OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(pool.clone())));
    let office_runtime = Arc::new(office_runtime_core::OfficeDocumentRuntime::with_executor(
        office_runtime_outbound::DocumentsCoreOfficeRepo::new(PgDocumentRepo::new(
            pool.clone(),
            owned_entity_registrar.clone(),
        )),
        office_runtime_outbound::S3LegacyOfficeArchive::new(
            pool.clone(),
            s3_client.clone(),
            env.document_storage_bucket.to_string(),
        ),
        office_runtime_outbound::SyncServiceOfficeRoom::with_migration_jwt_secret(
            sync_client.as_ref().clone(),
            env.document_permission_jwt.to_string(),
        ),
        office_assets_core::OfficeAssetOrchestrator::new(
            office_assets_outbound::DocumentS3AssetBlobStore::new(
                s3_client,
                env.document_storage_bucket.to_string(),
            ),
        ),
        office_runtime_outbound::TokioBlockingComputeExecutor::default(),
    ));
    let office_presentation_adapter = Arc::new(
        office_runtime_outbound::OfficeRuntimePresentationAdapter::new(
            Arc::clone(&office_runtime),
            &env.document_permission_jwt,
        ),
    );
    let office_word_adapter = Arc::new(office_runtime_outbound::OfficeRuntimeWordAdapter::new(
        office_runtime,
    ));
    let document_repo = PgDocumentRepo::new(pool.clone(), owned_entity_registrar.clone());
    let cloudfront_config = CloudFrontConfig {
        signing_mode: std::sync::Arc::new(documents_outbound::signing_mode::CloudFrontSigningMode),
        distribution_url: env
            .document_storage_service_cloudfront_distribution_url
            .to_string(),
        signer_public_key_id: env
            .document_storage_service_cloudfront_signer_public_key_id
            .to_string(),
        signer_private_key: cloudfront_signer_private_key,
        presigned_url_expiry_seconds: 3600,
        browser_cache_expiry_seconds: 86400,
    };
    let entity_access_service = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
        pool.clone(),
    )));
    let session_update_tracker = event_task_tracker.clone();
    let macro_event_broker = macro_event_broker_core::MacroEventBrokerService::new(
        macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher::new(
            env.kafka_brokers.as_ref(),
        )
        .context("failed to create kafka event publisher")?,
        macro_event_broker_outbound::spawner::TrackedSpawner::new(event_task_tracker),
    );
    let properties_service = crate::tool_context::build_properties_service_with_broker(
        pool.clone(),
        entity_access_service.clone(),
        macro_event_broker.clone(),
    );
    let task_properties_service = crate::tool_context::build_task_properties_adapter(
        pool.clone(),
        properties_service.clone(),
        entity_access_service.clone(),
    );
    // Channel messages sent by AI tools dispatch the same side effects as the
    // document-storage channel API (realtime, notifications, contact sync, and
    // broker events that drive live search indexing), so agent-sent messages
    // notify mentioned users and stream to connected clients instead of landing
    // silently.
    let side_effect_clients = ChannelSideEffectClients {
        connection_gateway: Arc::new(ConnectionGatewayClient::new(
            env.internal_api_key.to_string(),
            connection_gateway_url,
        )),
        sqs: aws_sqs_client,
        macro_event_broker: macro_event_broker.clone(),
        environment,
        feature_flags: service_feature_flags(
            flags,
            maybe_env
                .posthog_api_key
                .as_ref()
                .and_then(|key| key.value()),
        )?,
        flag_refresh: flags.refresh(),
        static_files: static_file_service_client::StaticFileServiceClient::with_timeout(
            env.internal_api_key.to_string(),
            service_urls::StaticFileServiceUrl::new()?.to_string(),
            std::time::Duration::from_secs(10),
        ),
    };
    let databases_gateway = side_effect_clients.connection_gateway.as_ref().clone();
    let channel_tool_context = crate::tool_context::build_channel_tool_context_with_side_effects(
        pool.clone(),
        Arc::new(lexical_client.clone()),
        &side_effect_clients,
    );
    let document_service = documents_core::service::DocumentServiceImpl {
        repo: document_repo,
        cloudfront_config,
        sync_service_client: documents_outbound::clients::SyncServiceDocuments::new(
            sync_client.as_ref().clone(),
        ),
        upload_url_service: s3_upload_adapter,
        task_properties_service,
        connection_service: NoOpConnectionService,
        entity_access_management_service:
            entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
                entity_access_management_outbound::PgRepository::new(pool.clone()),
            ),
        foreign_entity_service: ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(
            pool.clone(),
        )),
        macro_event_broker: macro_event_broker.clone(),
        // The sharing tool's changes name the viewers they left out.
        audience: Some(entity_access_service.clone()),
        // Word documents' text (ReadContent, attachments) and PDF rendering read
        // from their unified live rooms via `office_runtime`.
        live_word: Some(office_word_adapter.clone()),
        // Email attachments of live Word documents are rendered to PDF.
        word_pdf: Some(Arc::new(word_pdf)),
    };

    let document_tool_context = DocumentToolContext::new(
        document_service,
        (*entity_access_service).clone(),
        lexical_client.clone(),
        sync_client.as_ref().clone(),
        ReqwestEditingWorkerClient::new(
            ai_editing_worker_url.clone(),
            Arc::new(reqwest::Client::new()),
        ),
        env.document_permission_jwt.to_string(),
        crate::tool_context::build_message_service_with_side_effects(
            pool.clone(),
            Arc::new(lexical_client.clone()),
            &side_effect_clients,
        ),
        documents_outbound::adapters::ClientDocumentAdapters::new(
            lexical_client.clone(),
            sync_client.clone(),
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

    let whole_days = properties_outbound::whole_day_dates::whole_day_dates(
        side_effect_clients.feature_flags.clone(),
        side_effect_clients.flag_refresh,
    );
    let properties_tool_context = crate::tool_context::build_properties_tool_context(
        properties_service.clone(),
        entity_access_service.clone(),
    )
    .with_whole_day_dates(whole_days.clone());

    let user_email_service = Arc::new(
        EmailServiceImpl::new(
            EmailPgRepo::new(
                pool.clone(),
                std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
                    pool.clone(),
                )),
            )
            .with_rule_discovery(Arc::new(
                crm_outbound::email_rule_discovery::PgEmailRuleDiscovery,
            )),
            FrecencyQueryServiceImpl::new(FrecencyPgStorage::new(pool.clone())),
            email_outbound::sqs_enqueuer::SqsEmailEnqueuer(sqs_client),
            crm_service.clone(),
            entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
                entity_access_management_outbound::PgRepository::new(pool.clone()),
            ),
            0,
        )
        .with_sender_provider(sender_provider)
        .with_macro_event_broker(macro_event_broker.clone()),
    );
    let email_tool_context = email_inbound::toolset::EmailToolContext::new(
        user_email_service.clone(),
        Arc::new(email_core::ports::NoOpGmailTokenProvider),
        Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
            pool.clone(),
        ))),
        Arc::new(lexical_client),
    )
    .with_attachment_sender(
        crate::email_attachments::build_email_attachment_sender(
            user_email_service.clone(),
            EmailPgRepo::new(
                pool.clone(),
                std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
                    pool.clone(),
                )),
            ),
            document_tool_context.service.clone(),
        )
        .await,
    );

    let call_service = call_core::service::CallServiceImpl::new(
        call_outbound::pg_call_repo::PgCallRepo::new(
            pool.clone(),
            std::sync::Arc::new(channels_outbound::channel_name::PgChannelNames::new(
                pool.clone(),
            )),
        ),
        NoOpCallRtcClient,
        NoOpConnectionService,
        (*entity_access_service).clone(),
        NoOpNotificationIngress,
        None::<call_outbound::s3_recording_storage::S3RecordingStorage>,
        String::new(),
    );
    let call_tool_context =
        call_inbound::toolset::CallToolContext::new(call_service, (*entity_access_service).clone());

    let calendar_tool_context = crate::tool_context::build_calendar_tool_context(
        pool.clone(),
        calendar_service_url,
        env.internal_api_key.to_string(),
        call_tool_context.service.clone(),
        AppServiceUrl::new()?,
        macro_env_var::maybe_read_env("ENABLE_CALENDAR_ADD_SHARED_EVENT")
            .and_then(|value| value.parse::<bool>().ok())
            .unwrap_or(false),
    );

    let merge_notice_queue = match &notification_queue {
        ToolNotificationQueue::Sqs(queue) => Some(queue.clone()),
        ToolNotificationQueue::NoOp => None,
    };
    let notification_reader_service = NotificationReaderService {
        repository: DbNotificationRepository::new(pool.clone()),
        queue: notification_queue,
        sns_endpoint: NoOpSnsEndpointManager,
        platform_config: PlatformArnConfig {
            apns_platform_arn: String::new(),
            fcm_platform_arn: String::new(),
            apns_voip_platform_arn: String::new(),
        },
        realtime: notification_core::ports::NoopNotificationRealtimePublisher,
    };
    let notification_tool_context =
        notification_inbound::ai_tool::NotificationToolContext::new(notification_reader_service);

    let chat_repo =
        ai_chat_outbound::postgres::PgChatRepo::new(pool.clone(), owned_entity_registrar);
    let chat_service = ai_chat_core::service::ChatServiceImpl::new(
        chat_repo,
        Arc::new(ai_toolset::AsyncToolCollection::new()),
        (),
        entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
            entity_access_management_outbound::PgRepository::new(pool.clone()),
        ),
    );
    let chat_tool_context = ai_chat_inbound::toolset::ChatToolContext::new(
        chat_service,
        (*entity_access_service).clone(),
    );

    let skill_tool_context = crate::tool_context::build_skill_tool_context(
        search_client.clone(),
        soup_service.clone(),
        &document_tool_context,
    );

    let time_tracking_tool_context = crate::tool_context::build_time_tracking_tool_context(
        pool.clone(),
        entity_access_service.clone(),
        side_effect_clients.macro_event_broker.clone(),
        side_effect_clients.connection_gateway.as_ref().clone(),
        session_update_tracker,
        side_effect_clients.feature_flags.clone(),
    );

    let initiative_tool_context = crate::tool_context::build_initiative_tool_context(
        pool.clone(),
        &document_tool_context,
        properties_service.clone(),
        entity_access_service.clone(),
        side_effect_clients.macro_event_broker,
    );

    let databases_tool_context = crate::tool_context::build_databases_tool_context(
        pool.clone(),
        entity_access_service.clone(),
        crate::tool_context::ToolTableEventPublisher::Gateway(
            databases_outbound::gateway_event_publisher::GatewayTableEventPublisher::new(
                databases_gateway,
            ),
        ),
        crate::tool_context::MaybeToolEventBroker::Real(macro_event_broker.clone()),
    );
    let project_tool_context = crate::tool_context::build_project_tool_context(
        pool.clone(),
        macro_event_broker.clone(),
        entity_access_service.clone(),
        document_tool_context.service.clone(),
        user_email_service.clone(),
        databases_tool_context.service.clone(),
    );
    let databases_sql_tool_context = crate::tool_context::build_databases_sql_tool_context(
        &databases_tool_context,
        soup_service.clone(),
        pool.clone(),
        side_effect_clients.feature_flags.clone(),
    );
    let crm_tool_context = crate::tool_context::build_crm_tool_context(
        pool.clone(),
        side_effect_clients.feature_flags.clone(),
        company_logo_images,
        crm_record_changes,
    );
    let pipeline_tool_context = crate::tool_context::build_pipeline_tool_context(
        pool.clone(),
        &databases_tool_context,
        &crm_tool_context,
    );
    let merge_tool_context = crate::tool_context::build_merge_tool_context(
        pool.clone(),
        &databases_tool_context,
        side_effect_clients.feature_flags.clone(),
        crate::tool_context::MaybeToolEventBroker::Real(macro_event_broker.clone()),
        merge_notice_queue.map(|queue| {
            crate::tool_context::merge_sharing_notices(Arc::new(
                notification_core::service::SqsNotificationIngress { queue },
            ))
        }),
    );
    let crm_transfer_tool_context = crate::tool_context::build_crm_transfer_tool_context(
        &pipeline_tool_context,
        &crm_tool_context,
        &document_tool_context,
    );

    let forms_tool_context = crate::tool_context::build_forms_tool_context(
        pool.clone(),
        &document_tool_context,
        &databases_tool_context,
        &calendar_tool_context,
        Some(side_effect_clients.connection_gateway.as_ref().clone()),
        crate::tool_context::MaybeToolEventBroker::Real(macro_event_broker.clone()),
        crate::tool_context::FormsToolConfig {
            app_origin: service_urls::AppServiceUrl::new()?.to_string(),
            editing_worker_url: ai_editing_worker_url,
            static_files: static_file_service_client::StaticFileServiceClient::new(
                macro_auth::InternalApiKey::new()?.to_string(),
                service_urls::StaticFileServiceUrl::new()?.to_string(),
            ),
        },
    );

    let admission = ai_billing_outbound::composition::pg_admission_service(
        pool.clone(),
        teams_outbound::team_repo::TeamRepositoryImpl::new(pool.clone()),
        enforcement,
        pricing,
    );
    let import_tool_context = if let Some(connectors) = connectors {
        let connections = Arc::new(connectors.clone());
        let entity_creator = Arc::new(crate::ToolEntityCreator {
            notion_link_editor: Some(crate::NotionLinkEditor::new(
                document_tool_context.lexical_client.clone(),
                sync_client.as_ref().clone(),
                document_tool_context.document_permission_jwt_secret.clone(),
            )),
            document_creator: document_tool_context.creator.clone(),
            entity_access_service: entity_access_service.clone(),
            channel_service: channel_tool_context.service.clone(),
            task_properties: document_tool_context
                .service
                .task_properties_service
                .clone(),
            document_properties:
                import_outbound::document_properties::DocumentPropertiesApplicator::new(
                    properties_service.clone(),
                )
                .with_whole_day_dates(whole_days),
            team_repository: crate::tool_context::build_team_repository(pool.clone()),
            initiative_service: initiative_tool_context.service.clone(),
            project_service: project_tool_context.service.clone(),
            databases_service: databases_tool_context.service.clone(),
            document_service: document_tool_context.service.clone(),
        });
        let import_service = Arc::new(
            import_core::service::ImportServiceImpl::new(
                crate::tool_context::build_import_repo(pool.clone()),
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
            .with_import_rollout(import_rollout(side_effect_clients.feature_flags.clone()))
            .with_notion_connections(Arc::new(
                import_notion_outbound::connected::ConnectedNotion::new(Arc::clone(&connections)),
            ))
            .with_hubspot(Arc::new(import_hubspot_outbound::client::HubspotApi::new(
                Arc::clone(&connections),
            )))
            .with_attio(Arc::new(import_attio_outbound::client::AttioApi::new(
                Arc::clone(&connections),
            )))
            .with_crm_writer(Arc::new(crate::CrmRecordWriter::new(
                &crm_tool_context,
                &pipeline_tool_context,
                entity_creator.clone(),
            )))
            .with_drive(
                Arc::new(import_drive_outbound::client::DriveApi::new(connections)),
                Arc::new(crate::DriveDocumentWriter::new(
                    entity_creator,
                    document_tool_context.awaited_creator(),
                    sync_client.as_ref().clone(),
                )),
            )
            .with_admission(admission.clone())
            .with_notifier(import_outbound::gateway_notifier::gateway_import_notify(
                side_effect_clients.connection_gateway.clone(),
            ))
            .with_job_shutdown(import_jobs.shutdown, import_jobs.tracker),
        );
        ToolImportToolContext::wired(import_service)
    } else {
        ToolImportToolContext::unwired()
    };
    Ok(ToolServiceContext {
        memory_tool_context: crate::memory::build_memory_tool_context(
            pool.clone(),
            recorder.clone(),
        ),
        connector_tool_context: crate::tool_context::build_connector_tool_context(connectors),
        search_service_client: search_client.clone(),
        soup_service,
        email_service: email_service_for_tools,
        activity_service: crate::tool_context::build_activity_read_service(
            pool.clone(),
            properties_service,
            entity_access_service.clone(),
        ),
        image_generation_tool_context: crate::build_image_generation_tool_context(
            &document_tool_context,
            build_image_generator_from_env(),
            recorder.clone(),
        )?,
        cognition_tool_context: build_cognition_tool_context()?,
        message_tool_context: crate::tool_context::build_message_tool_context(
            &document_tool_context,
        ),
        document_tool_context,
        properties_tool_context,
        email_tool_context,
        call_tool_context,
        calendar_tool_context,
        team_calendar_tool_context: crate::tool_context::build_team_calendar_tool_context(
            pool.clone(),
            macro_env_var::maybe_read_env("CALENDAR_TEAM_SHARING_ENABLED")
                .and_then(|value| value.parse::<bool>().ok())
                .unwrap_or(false),
        ),
        booking_management_tool_context: crate::tool_context::build_booking_management_tool_context(
            CalendarServiceUrl::new()?,
            env.internal_api_key.to_string(),
            environment,
        ),
        booking_link_tool_context: crate::tool_context::build_booking_link_tool_context(
            pool.clone(),
            environment,
        ),
        notification_tool_context,
        item_notification_preference_tool_context:
            crate::tool_context::build_item_notification_preference_tool_context(pool.clone()),
        databases_tool_context,
        forms_tool_context,
        databases_sql_tool_context,
        import_tool_context,
        chat_tool_context,
        channel_tool_context,
        channel_media_upload_tool_context: crate::build_channel_media_upload_tool_context()?,
        bot_tool_context: crate::tool_context::build_bot_tool_context(
            pool.clone(),
            crate::tool_context::MaybeToolEventBroker::Real(macro_event_broker.clone()),
            entity_access_service.clone(),
            document_storage_service_url,
            connectors.cloned(),
        ),
        read_agent_session_context: crate::build_read_agent_session_context(
            pool.clone(),
            entity_access_service.clone(),
        ),
        coding_agent_tool_context: crate::build_coding_agent_tool_context(
            service_urls::AgentHarnessServiceUrl::new()?,
            env.internal_api_key.to_string(),
        )?,
        project_tool_context,
        favorites_tool_context: crate::tool_context::build_favorites_tool_context(
            favorites_service,
            entity_access_service.clone(),
        ),
        initiative_tool_context,
        time_tracking_tool_context,
        team_tool_context: crate::tool_context::build_team_tool_context(pool.clone()),
        crm_tool_context,
        pipeline_tool_context,
        merge_tool_context,
        crm_transfer_tool_context,
        skill_tool_context,
        schedule_tool_context: crate::build_routine_tool_context()?,
        web_search_provider: build_web_search_provider_from_env(),
        admission,
        recorder,
        usage_context: ai_usage_core::UsageContext::system(ai_usage_core::AiFeature::Chat),
    })
}

/// Which users may plan an import still being rolled out: its flag where the
/// host has a flag client, off where it has none.
pub fn import_rollout(
    flags: Option<feature_flags_outbound::FeatureFlagsClient>,
) -> Arc<dyn import_core::ports::ImportRollout> {
    match flags {
        Some(flags) => Arc::new(import_outbound::import_rollout::FlaggedImports(flags)),
        None => Arc::new(import_core::ports::ImportsOff),
    }
}

/// The vendor behind `WebSearch` and `WebFetch`: Tavily, keyed by
/// `TAVILY_API_KEY`. Without the key the host still boots, logs an error, and
/// every web call fails with a "not configured" error.
pub fn build_web_search_provider_from_env() -> Arc<dyn web_search_core::ports::SearchProvider> {
    Arc::new(web_search_outbound::tavily::TavilyClient::from_env())
}
