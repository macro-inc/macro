use super::*;
use connection_gateway::model::connection::StoredConnectionEntity;
use connection_gateway::model::tracking::{EntityConnection, UserEntityConnection};
use connection_gateway::service::connection::ConnectionRepo;
use std::sync::Arc;
use tokio::sync::broadcast::{self, Receiver};
use tokio_util::task::TaskTracker;
use {
    stream_core::ItemId, stream_core::ItemStream, stream_core::Result as StreamResult,
    stream_core::StreamEvent, stream_core::StreamId, stream_core::StreamRepo,
};

pub const ADMISSION_TEST_USER: &str = "macro|admission@example.com";

pub struct TestAdmission {
    pub result: Result<(), ai_billing_core::AiAdmissionError>,
    pub calls: std::sync::Mutex<Vec<(String, ai_usage_core::AiFeature)>>,
}

impl TestAdmission {
    pub fn rejecting(error: ai_billing_core::AiAdmissionError) -> Arc<Self> {
        Arc::new(Self {
            result: Err(error),
            calls: Default::default(),
        })
    }
}

impl ai_billing_core::AiAdmissionService for TestAdmission {
    fn admit<'a>(
        &'a self,
        user: &'a macro_user_id::user_id::MacroUserIdStr<'_>,
        feature: ai_usage_core::AiFeature,
    ) -> ai_billing_core::admission::AdmissionFuture<'a> {
        self.calls.lock().unwrap().push((user.to_string(), feature));
        Box::pin(async { self.result })
    }
}

pub fn admission_errors() -> [ai_billing_core::AiAdmissionError; 4] {
    use {ai_billing_core::AiAdmissionError, ai_billing_core::DenyReason};
    [
        AiAdmissionError::Denied(DenyReason::AllowanceExhausted),
        AiAdmissionError::Denied(DenyReason::OverageLimitReached),
        AiAdmissionError::Denied(DenyReason::OveragePaymentFailed),
        AiAdmissionError::Unavailable,
    ]
}

pub fn authorized_request(path: &str, body: serde_json::Value) -> axum::extract::Request {
    axum::http::Request::builder()
        .method("POST")
        .uri(path)
        .header("content-type", "application/json")
        .header("x-internal-auth-key", "testing")
        .header("x-internal-macro-user-id", ADMISSION_TEST_USER)
        .body(axum::body::Body::from(body.to_string()))
        .unwrap()
}

pub async fn test_model_access(ctx: &ApiContext) -> DcsChatModelAccess {
    use axum::extract::FromRequestParts;
    let (mut parts, _) = authorized_request("/", serde_json::json!({})).into_parts();
    DcsChatModelAccess::from_request_parts(&mut parts, ctx)
        .await
        .unwrap_or_else(|_| panic!("test model access should resolve"))
}

pub struct MockConnectionRepo;

impl MockConnectionRepo {
    #[expect(
        clippy::new_ret_no_self,
        reason = "tests take the mock as the trait object ApiContext stores"
    )]
    pub fn new() -> Arc<dyn ConnectionRepo> {
        Arc::new(Self)
    }
}

#[async_trait::async_trait]
impl ConnectionRepo for MockConnectionRepo {
    async fn insert_connection_entry(
        &self,
        _connection: UserEntityConnection<'_>,
    ) -> anyhow::Result<StoredConnectionEntity> {
        unimplemented!()
    }
    async fn get_entries_by_entity(
        &self,
        _entity: &entity_kind::Entity<'_>,
    ) -> anyhow::Result<Vec<StoredConnectionEntity>> {
        Ok(vec![])
    }
    async fn get_entries_by_connection_id(
        &self,
        _connection_id: &str,
    ) -> anyhow::Result<Vec<StoredConnectionEntity>> {
        Ok(vec![])
    }
    async fn get_connection(&self, _connection_id: &str) -> anyhow::Result<StoredConnectionEntity> {
        unimplemented!()
    }
    async fn get_entry_for_connection_entity(
        &self,
        _entity: EntityConnection<'_>,
    ) -> anyhow::Result<Option<StoredConnectionEntity>> {
        Ok(None)
    }
    async fn remove_all_entries_for_by_connection_id(
        &self,
        _connection_id: &str,
    ) -> anyhow::Result<()> {
        Ok(())
    }
    async fn remove_entity(&self, _entity: &EntityConnection<'_>) -> anyhow::Result<()> {
        Ok(())
    }
    async fn update_last_entity_ping(
        &self,
        _entity: &EntityConnection<'_>,
        _timestamp: u64,
    ) -> anyhow::Result<Option<StoredConnectionEntity>> {
        unimplemented!()
    }
    async fn update_user_connection_last_ping(
        &self,
        _connection_id: &str,
        _user: &str,
        _timestamp: u64,
    ) -> anyhow::Result<()> {
        Ok(())
    }
    async fn refresh_connection_expiry(&self, _connection_id: &str) -> anyhow::Result<()> {
        Ok(())
    }
}

/// Mock StreamRepo for testing - does nothing but satisfies the interface
pub struct MockStreamRepo {
    tx: broadcast::Sender<StreamEvent>,
}

impl MockStreamRepo {
    #[expect(
        clippy::new_ret_no_self,
        reason = "tests take the mock as the trait object ApiContext stores"
    )]
    pub fn new() -> Arc<dyn StreamRepo> {
        let (tx, _) = broadcast::channel(16);
        Arc::new(Self { tx })
    }
}

#[async_trait::async_trait]
impl StreamRepo for MockStreamRepo {
    async fn append(&self, _id: &StreamId, _payload: serde_json::Value) -> StreamResult<ItemId> {
        Ok("mock-item-id".to_string())
    }

    async fn stream_from_beginning(&self, _id: &StreamId) -> StreamResult<ItemStream> {
        Ok(Box::pin(futures::stream::empty()))
    }

    async fn close(&self, _id: &StreamId) -> StreamResult<()> {
        Ok(())
    }

    async fn active_streams(&self, _entity_id: &str) -> StreamResult<Vec<StreamId>> {
        Ok(vec![])
    }

    async fn notify(&self) -> Receiver<StreamEvent> {
        self.tx.subscribe()
    }
}

pub async fn test_api_context(pool: sqlx::Pool<sqlx::Postgres>) -> std::sync::Arc<ApiContext> {
    let config = Config::new_empty_for_test();
    let enforcement = config.enable_ai_usage_enforcement;
    let pricing = config.ai_pricing();
    let admission = ai_billing_outbound::composition::pg_admission_service(
        pool.clone(),
        teams_outbound::team_repo::TeamRepositoryImpl::new(pool.clone()),
        enforcement,
        pricing,
    );
    let recorder =
        ai_usage_outbound::composition::pg_recorder_with_enforcement(pool.clone(), enforcement);
    use aws_sdk_sqs;
    use channels_core::list_service::ChannelListServiceImpl;
    use channels_outbound::pg_channels_repo::PgChannelsRepo;
    use document_storage_rpc::{
        ChannelNameSearchQuery, DynSearch, ErrorCode, ErrorResponse, Search, UnifiedSearchQuery,
    };
    use document_storage_service_client::DocumentStorageServiceClient;
    use email_core::ports::ReadonlyEmailPreviewAdapter;
    use email_core::service::EmailServiceImpl;
    use email_outbound::EmailPgRepo;
    use email_service_client::{EmailServiceClient, EmailServiceClientExternal};
    use frecency_core::services::FrecencyQueryServiceImpl;
    use frecency_outbound::postgres::FrecencyPgStorage;
    use lexical_client::LexicalClient;
    use notification_outbound::queue::SqsQueue;
    use notification_outbound::repository::DbNotificationRepository;
    use search_types::channel::ChannelNameSearchResponse;
    use search_types::unified::UnifiedSearchResponse;
    use soup_core::service::SoupImpl;
    use soup_outbound::pg_soup_repo::PgSoupRepo;
    use sqs_client::SQS;
    use sync_service_client::SyncServiceClient;
    use {
        foreign_entity_core::service::ForeignEntityServiceImpl,
        foreign_entity_outbound::pg_foreign_entity_repo::PgForeignEntityRepo,
    };
    use {
        github_pull_requests_core::service::GithubPullRequestServiceImpl,
        github_pull_requests_outbound::pg_github_pull_request_repo::PgGithubPullRequestRepo,
    };
    use {
        notification_core::service::NotificationReaderService,
        notification_core::service::PlatformArnConfig,
        notification_core::service::SqsNotificationIngress,
    };

    let sqs_config = aws_sdk_sqs::Config::builder()
        .behavior_version(aws_sdk_sqs::config::BehaviorVersion::latest())
        .build();
    let aws_sqs_client = aws_sdk_sqs::Client::from_conf(sqs_config.clone());
    let sqs_client = SQS::new(aws_sqs_client).email_scheduled_queue("test-email-scheduled-queue");

    struct DummySearch;

    impl Search for DummySearch {
        type Error = ErrorResponse;

        async fn search_unified(
            &self,
            _query: UnifiedSearchQuery,
        ) -> Result<UnifiedSearchResponse, Self::Error> {
            Err(ErrorResponse::new(
                ErrorCode::Internal,
                "search not wired in test_api_context",
            ))
        }

        async fn search_channel_names(
            &self,
            _query: ChannelNameSearchQuery,
        ) -> Result<ChannelNameSearchResponse, Self::Error> {
            Err(ErrorResponse::new(
                ErrorCode::Internal,
                "search not wired in test_api_context",
            ))
        }
    }

    let document_storage_client = Arc::new(DocumentStorageServiceClient::new(
        "dummy_auth_key".into(),
        "http://localhost".into(),
    ));
    let search_service_client: Arc<dyn DynSearch> = Arc::new(DummySearch);
    let sync_service_client = Arc::new(SyncServiceClient::new(
        "dummy_auth_key".into(),
        "http://localhost".into(),
    ));
    let email_service_client = Arc::new(EmailServiceClient::new(
        "dummy_auth_key".into(),
        "http://localhost".into(),
    ));
    let email_service_client_external = Arc::new(EmailServiceClientExternal::new(
        email_service_client.url().to_owned(),
    ));

    // Build soup service dependencies
    let frecency_storage = FrecencyPgStorage::new(pool.clone());
    let frecency_service = FrecencyQueryServiceImpl::new(frecency_storage.clone());
    let crm_service = crm_core::service::CrmServiceImpl::new(
        crm_outbound::companies_repo::CompaniesRepositoryImpl::new(pool.clone()),
        crm_outbound::no_op_resolver::NoOpCompanyMetadataResolver,
    );
    let email_service = EmailServiceImpl::new(
        EmailPgRepo::new(
            pool.clone(),
            std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
                pool.clone(),
            )),
        ),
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
    let email_service_for_tools: Arc<agent_tools::ToolEmailService> =
        Arc::new(email_service.clone());
    let github_pull_request_service = GithubPullRequestServiceImpl::new(
        ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(pool.clone())),
        PgGithubPullRequestRepo::new(pool.clone()),
    );
    let favorites_service = agent_tools::build_favorites_service(pool.clone());
    let soup_service = Arc::new(
        SoupImpl::new(
            PgSoupRepo::new(readonly_pool::ReadOnlyPool(pool.clone())),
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

    let ingress_queue = SqsQueue::new(
        aws_sdk_sqs::Client::from_conf(sqs_config.clone()),
        "test-notification-ingress-queue".to_string(),
    );
    let notification_ingress_service = Arc::new(SqsNotificationIngress {
        queue: ingress_queue,
    });

    let notification_reader_queue = SqsQueue::new(
        aws_sdk_sqs::Client::from_conf(sqs_config.clone()),
        "test-notification-queue".to_string(),
    );
    let notification_reader_service = NotificationReaderService {
        repository: DbNotificationRepository::new(pool.clone()),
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

    // Build document tool context for AI tools
    let s3_config = aws_sdk_s3::Config::builder()
        .behavior_version(aws_sdk_s3::config::BehaviorVersion::latest())
        .build();
    let s3_client = aws_sdk_s3::Client::from_conf(s3_config);
    let s3_upload_adapter = documents_outbound::s3_upload_url::S3UploadUrlAdapter::new(
        s3_client,
        "test-bucket",
        "test-docx-bucket",
    );
    let owned_entity_registrar = entity_registry_db_utils::OwnedEntityRegistrar::new(
        entity_registry_core::OwnerGrantPolicy::new(bots_outbound::pg_bots_repo::PgBotsRepo::new(
            pool.clone(),
        )),
    );
    let document_repo = documents_outbound::pg_document_repo::PgDocumentRepo::new(
        pool.clone(),
        owned_entity_registrar.clone(),
    );
    let cloudfront_config = documents_core::models::CloudFrontConfig {
        signing_mode: std::sync::Arc::new(documents_outbound::signing_mode::CloudFrontSigningMode),
        distribution_url: "https://test.cloudfront.net".to_string(),
        signer_public_key_id: "test-key-id".to_string(),
        signer_private_key: "test-private-key".to_string(),
        presigned_url_expiry_seconds: 3600,
        browser_cache_expiry_seconds: 86400,
    };
    let entity_access_service =
        Arc::new(entity_access_core::service::EntityAccessServiceImpl::new(
            entity_access_outbound::PgAccessRepository::new(pool.clone()),
        ));
    // Producer creation is lazy: nothing connects to Kafka unless an event
    // is published, so a dummy broker address is safe for tests.
    let macro_event_broker = macro_event_broker_core::MacroEventBrokerService::new(
        macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher::new(
            "localhost:9092",
        )
        .expect("kafka producer config is valid"),
        macro_event_broker_outbound::spawner::TrackedSpawner::new(TaskTracker::new()),
    );
    let properties_service = agent_tools::build_properties_service_with_broker(
        pool.clone(),
        entity_access_service.clone(),
        macro_event_broker.clone(),
    );
    let task_properties_service = agent_tools::build_task_properties_adapter(
        pool.clone(),
        properties_service.clone(),
        entity_access_service.clone(),
    );

    let document_service = documents_core::service::DocumentServiceImpl::new(
        document_repo,
        cloudfront_config,
        documents_outbound::clients::SyncServiceDocuments::new(
            sync_service_client.as_ref().clone(),
        ),
        s3_upload_adapter,
        task_properties_service,
        agent_tools::NoOpConnectionService,
        entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
            entity_access_management_outbound::PgRepository::new(pool.clone()),
        ),
        ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(pool.clone())),
        macro_event_broker.clone(),
    );
    let test_lexical_client = LexicalClient::new("test".into(), "http://nofileshere".into());
    let test_editing_client =
        documents_outbound::editing_worker_client::ReqwestEditingWorkerClient::from_url(
            "http://nofileshere".into(),
        );
    let document_tool_context = documents_inbound::toolset::DocumentToolContext::new(
        document_service,
        (*entity_access_service).clone(),
        test_lexical_client.clone(),
        sync_service_client.as_ref().clone(),
        test_editing_client,
        "test-jwt-secret".to_string(),
        agent_tools::build_message_service_without_side_effects(
            pool.clone(),
            std::sync::Arc::new(test_lexical_client.clone()),
        ),
        documents_outbound::adapters::ClientDocumentAdapters::new(
            test_lexical_client.clone(),
            sync_service_client.clone(),
        ),
    );

    // Build properties tool context
    let properties_tool_context = agent_tools::build_properties_tool_context(
        properties_service.clone(),
        entity_access_service.clone(),
    );

    let user_email_service = Arc::new(
        email_core::service::EmailServiceImpl::new(
            email_outbound::EmailPgRepo::new(
                pool.clone(),
                std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
                    pool.clone(),
                )),
            ),
            frecency_core::services::FrecencyQueryServiceImpl::new(
                frecency_outbound::postgres::FrecencyPgStorage::new(pool.clone()),
            ),
            email_outbound::sqs_enqueuer::SqsEmailEnqueuer(sqs_client.clone()),
            crm_service.clone(),
            entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
                entity_access_management_outbound::PgRepository::new(pool.clone()),
            ),
            0,
        )
        .with_macro_event_broker(macro_event_broker.clone()),
    );
    let email_tool_context = email_inbound::toolset::EmailToolContext::new(
        user_email_service.clone(),
        Arc::new(email_core::ports::NoOpGmailTokenProvider),
        entity_access_service.clone(),
        Arc::new(test_lexical_client.clone()),
    );

    let call_service = call_core::service::CallServiceImpl::new(
        call_outbound::pg_call_repo::PgCallRepo::new(
            pool.clone(),
            std::sync::Arc::new(channels_outbound::channel_name::PgChannelNames::new(
                pool.clone(),
            )),
        ),
        agent_tools::NoOpCallRtcClient,
        agent_tools::NoOpConnectionService,
        (*entity_access_service).clone(),
        agent_tools::NoOpNotificationIngress,
        None::<call_outbound::s3_recording_storage::S3RecordingStorage>,
        String::new(),
    );
    let call_tool_context =
        call_inbound::toolset::CallToolContext::new(call_service, (*entity_access_service).clone());

    let chat_tool_context = ai_chat_inbound::toolset::ChatToolContext::new(
        ai_chat_core::service::ChatServiceImpl::new(
            ai_chat_outbound::postgres::PgChatRepo::new(
                pool.clone(),
                owned_entity_registrar.clone(),
            ),
            Arc::new(ai_toolset::AsyncToolCollection::new()),
            (),
            entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
                entity_access_management_outbound::PgRepository::new(pool.clone()),
            ),
        ),
        (*entity_access_service).clone(),
    );

    let initiative_tool_context = agent_tools::build_initiative_tool_context(
        pool.clone(),
        &document_tool_context,
        properties_service.clone(),
        entity_access_service.clone(),
        macro_event_broker.clone(),
    );

    let time_tracking_tool_context = agent_tools::build_time_tracking_tool_context(
        pool.clone(),
        entity_access_service.clone(),
        macro_event_broker.clone(),
        connection_gateway_client::ConnectionGatewayClient::new(
            "testing".to_string(),
            "http://localhost".to_string(),
        ),
        TaskTracker::new(),
        macro_env::Environment::Local,
        None,
    );

    let databases_tool_context = agent_tools::build_databases_tool_context(
        pool.clone(),
        entity_access_service.clone(),
        agent_tools::ToolTableEventPublisher::NoOp(Default::default()),
        agent_tools::MaybeToolEventBroker::Real(macro_event_broker.clone()),
    );
    let project_tool_context = agent_tools::build_project_tool_context(
        pool.clone(),
        macro_event_broker.clone(),
        entity_access_service.clone(),
        document_tool_context.service.clone(),
        user_email_service.clone(),
        databases_tool_context.service.clone(),
    );
    let databases_sql_tool_context = agent_tools::build_databases_sql_tool_context(
        &databases_tool_context,
        soup_service.clone(),
        pool.clone(),
        None,
    );
    let crm_tool_context = agent_tools::build_crm_tool_context(
        pool.clone(),
        None,
        Arc::new(
            crm_outbound::company_logo_images::StaticCompanyLogoImages::new(
                static_file_service_client::StaticFileServiceClient::new(
                    "test-internal-api-key".into(),
                    "http://localhost:0".into(),
                ),
                "http://localhost:0",
            )
            .unwrap(),
        ),
    );
    let pipeline_tool_context = agent_tools::build_pipeline_tool_context(
        pool.clone(),
        &databases_tool_context,
        &crm_tool_context,
    );
    let merge_tool_context = agent_tools::build_merge_tool_context(
        pool.clone(),
        &databases_tool_context,
        None,
        agent_tools::MaybeToolEventBroker::Real(macro_event_broker.clone()),
        None,
    );
    let crm_transfer_tool_context = agent_tools::build_crm_transfer_tool_context(
        &pipeline_tool_context,
        &crm_tool_context,
        &document_tool_context,
    );

    let calendar_tool_context = agent_tools::build_calendar_tool_context(
        pool.clone(),
        service_urls::ServiceUrl::owned("http://localhost:0").into(),
        "test-internal-api-key".to_string(),
        call_tool_context.service.clone(),
        service_urls::AppServiceUrl::local(),
        true,
    );
    let forms_tool_context = agent_tools::build_forms_tool_context(
        pool.clone(),
        &document_tool_context,
        &databases_tool_context,
        &calendar_tool_context,
        None,
        agent_tools::MaybeToolEventBroker::Real(macro_event_broker.clone()),
        agent_tools::FormsToolConfig {
            app_origin: "https://macro.test".into(),
            editing_worker_url: "http://localhost:8933".into(),
            static_files: static_file_service_client::StaticFileServiceClient::new(
                "test-internal-api-key".to_string(),
                "http://localhost:0".to_string(),
            ),
        },
    );

    let composed = test_connectors(pool.clone());
    let tool_service_context = agent_tools::ToolServiceContext {
        memory_tool_context: agent_tools::memory::build_memory_tool_context(
            pool.clone(),
            recorder.clone(),
        ),
        cognition_tool_context: Default::default(),
        connector_tool_context: agent_tools::build_connector_tool_context(Some(&composed)),
        search_service_client: search_service_client.clone(),
        email_service_client: email_service_client_external.clone(),
        soup_service: soup_service.clone(),
        email_service: email_service_for_tools.clone(),
        activity_service: agent_tools::build_activity_read_service(
            pool.clone(),
            properties_service.clone(),
            entity_access_service.clone(),
        ),
        image_generation_tool_context: agent_tools::build_image_generation_tool_context_test(
            &document_tool_context,
        ),
        message_tool_context: agent_tools::build_message_tool_context(&document_tool_context),
        document_tool_context: document_tool_context.clone(),
        properties_tool_context: properties_tool_context.clone(),
        email_tool_context: email_tool_context.clone(),
        call_tool_context: call_tool_context.clone(),
        booking_management_tool_context: agent_tools::build_booking_management_tool_context(
            service_urls::ServiceUrl::owned("http://localhost:0").into(),
            "test-internal-api-key".to_string(),
            macro_env::Environment::Local,
        ),
        booking_link_tool_context: agent_tools::build_booking_link_tool_context(
            pool.clone(),
            macro_env::Environment::Local,
        ),
        calendar_tool_context: agent_tools::build_calendar_tool_context(
            pool.clone(),
            service_urls::ServiceUrl::owned("http://localhost:0").into(),
            "test-internal-api-key".to_string(),
            call_tool_context.service.clone(),
            service_urls::AppServiceUrl::local(),
            true,
        ),
        team_calendar_tool_context: agent_tools::build_team_calendar_tool_context(
            pool.clone(),
            true,
        ),
        notification_tool_context: notification_tool_context.clone(),
        item_notification_preference_tool_context:
            agent_tools::build_item_notification_preference_tool_context(pool.clone()),
        databases_tool_context,
        forms_tool_context,
        databases_sql_tool_context,
        import_tool_context: agent_tools::ToolImportToolContext::unwired(),
        chat_tool_context,
        channel_tool_context: agent_tools::build_channel_tool_context_without_side_effects(
            pool.clone(),
            std::sync::Arc::new(test_lexical_client.clone()),
        ),
        channel_media_upload_tool_context:
            agent_tools::build_channel_media_upload_tool_context_test(),
        bot_tool_context: agent_tools::build_bot_tool_context(
            pool.clone(),
            agent_tools::MaybeToolEventBroker::Real(macro_event_broker.clone()),
            entity_access_service.clone(),
            "http://localhost:8086".to_string(),
            Some(composed.connectors.clone()),
        ),
        read_agent_session_context: agent_tools::build_read_agent_session_context(
            pool.clone(),
            entity_access_service.clone(),
        ),
        coding_agent_tool_context: agent_tools::build_coding_agent_tool_context(
            service_urls::ServiceUrl::owned("http://localhost:0").into(),
            "test-internal-api-key".to_string(),
        )
        .expect("valid test coding agent context"),
        project_tool_context,
        favorites_tool_context: agent_tools::build_favorites_tool_context(
            favorites_service,
            entity_access_service.clone(),
        ),
        initiative_tool_context,
        time_tracking_tool_context,
        team_tool_context: agent_tools::build_team_tool_context(pool.clone()),
        crm_tool_context,
        pipeline_tool_context,
        merge_tool_context,
        crm_transfer_tool_context,
        skill_tool_context: agent_tools::build_skill_tool_context(
            search_service_client.clone(),
            soup_service.clone(),
            &document_tool_context,
        ),
        schedule_tool_context: agent_tools::no_op_schedule_context(),
        web_search_provider: std::sync::Arc::new(web_search_outbound::tavily::TavilyClient::new(
            &web_search_outbound::tavily::TavilyApiKey::new_unset(),
        )),
        admission: admission.clone(),
        recorder: recorder.clone(),
        usage_context: ai_usage_core::UsageContext::system(ai_usage_core::AiFeature::Chat),
    };
    let all_tools = agent_tools::tools_for(agent_tools::AiHost::Chat);
    let all_tools_toolset = all_tools.toolset.clone();
    let all_tools_prompt: Arc<dyn std::fmt::Display + Send + Sync> =
        Arc::new(all_tools.prompt.to_string());

    let (import_service, onboarding_service) = {
        let connections = Arc::new(composed.connectors.clone());
        let creator = agent_tools::ToolEntityCreator {
            notion_link_editor: None,
            document_creator: document_tool_context.creator.clone(),
            entity_access_service: entity_access_service.clone(),
            channel_service: tool_service_context.channel_tool_context.service.clone(),
            task_properties: agent_tools::build_task_properties_adapter(
                pool.clone(),
                properties_service.clone(),
                entity_access_service.clone(),
            ),
            document_properties:
                import_outbound::document_properties::DocumentPropertiesApplicator::new(
                    properties_service.clone(),
                ),
            team_repository: agent_tools::build_team_repository(pool.clone()),
            initiative_service: tool_service_context.initiative_tool_context.service.clone(),
            project_service: tool_service_context.project_tool_context.service.clone(),
            databases_service: tool_service_context.databases_tool_context.service.clone(),
            document_service: document_tool_context.service.clone(),
        };
        let import_service = Arc::new(
            import_core::service::ImportServiceImpl::new(
                import_outbound::pg_import_repo::PgImportRepo::new(pool.clone()),
                Arc::clone(&connections),
                Arc::new(creator),
                recorder.clone(),
            )
            .with_slack_source(Arc::new(
                import_outbound::mcp_slack_source::McpSlackSource::new(Arc::clone(&connections)),
            ))
            .with_notion_connections(Arc::new(
                import_notion_outbound::connected::ConnectedNotion::new(Arc::clone(&connections)),
            ))
            .with_admission(admission.clone()),
        );
        let onboarding_service = Arc::new(onboarding_core::service::OnboardingServiceImpl::new(
            onboarding_outbound::pg_onboarding_repo::PgOnboardingRepo::new(pool.clone()),
            connections,
        ));
        (import_service, onboarding_service)
    };

    let memory_service = Arc::new(agent_tools::memory::build_memory_service(
        pool.clone(),
        tool_service_context.clone(),
    ));

    let usage_service = Arc::new(
        ai_usage_core::service::UsageServiceImpl::new(ai_usage_outbound::PgUsageRepo::new(
            pool.clone(),
        ))
        .with_enforcement(enforcement),
    );

    let authorization_state =
        MacroAuthorizationState::new(Arc::new(MacroAuthorizationServiceImpl::new(
            MacroAuthJwtValidator::new(
                macro_auth::middleware::decode_jwt::JwtValidationArgs::new_testing(),
            ),
            macro_authorization_core::models::InternalAuthConfig {
                api_key: "testing".to_string(),
                default_user_id: None,
            },
            macro_authorization_core::ports::NoBotAuthorizer,
            macro_authorization_core::ports::NoUserApiKeyAuthorizer,
        )));

    let user_permissions_service = Arc::new(
        roles_and_permissions_core::service::UserRolesAndPermissionsServiceImpl::new(
            roles_and_permissions_outbound::pgpool::MacroDB::new(pool.clone()),
        ),
    );

    let api_context = ApiContext {
        db: pool.clone(),
        sqs_client: Arc::new(sqs_client),
        document_storage_client,
        search_service_client,
        email_service_client_external,
        authorization_state: authorization_state.clone(),

        decisions: Arc::new(jev_classifier_core::decisions::DecisionServiceImpl::<
            jev_classifier_core::JevClassifier<jev_classifier_outbound::SystemOneJev>,
        >::new(None, admission.clone())),
        tool_free_completions: Arc::new(
            crate::cognition::service::structured_completion::ToolFreeCompletionService::new(
                recorder.clone(),
            ),
        ),
        ai_admission: admission.clone(),
        ai_billing:
            Arc::new(
                ai_billing_core::BillingServiceImpl::new(
                    ai_billing_outbound::RolesTeamsEntitlementSource::new(
                        (*user_permissions_service).clone(),
                        teams_outbound::team_repo::TeamRepositoryImpl::new(pool.clone()),
                    ),
                    ai_billing_outbound::PgUsageReader::new(pool.clone()),
                    ai_billing_outbound::PgBillingRepo::new(pool.clone(), pricing),
                    ai_billing_outbound::RpcPaymentGateway::new(
                        &crate::config::test::auth_rpc_client(),
                    ),
                    pricing,
                )
                .with_enforcement(enforcement),
            ),
        user_permissions_service,
        non_user_owners: NonUserOwners::Disabled,
        config: Arc::new(config),
        internal_api_key: InternalApiKey::Comptime("testing"),
        notification_ingress_service,
        connection_repo: MockConnectionRepo::new(),
        connection_gateway_client: Arc::new(
            connection_gateway_client::ConnectionGatewayClient::new(
                "testing".to_string(),
                "http://localhost".to_string(),
            ),
        ),
        soup_service,
        email_service: email_service_for_tools.clone(),
        stream_repo: MockStreamRepo::new(),
        document_tool_context: document_tool_context.clone(),
        memory_service,
        usage_service,
        properties_tool_context,
        email_tool_context,
        call_tool_context,
        tool_service_context,
        all_tools: all_tools_toolset,
        all_tools_prompt,
        entity_access_service: entity_access_service.clone(),
        message_service: Arc::new(
            ai_chat_core::service::MessageServiceImpl::new(
                ai_chat_outbound::postgres::PgChatRepo::new(
                    pool.clone(),
                    owned_entity_registrar.clone(),
                ),
                attachment::provider::AttachmentProvider {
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
                            pool.clone(),
                            owned_entity_registrar.clone(),
                        )),
                        entity_access_service.clone(),
                    ),
                    channel: channels_inbound::attachment::ChannelAttachmentService::new(
                        Arc::new(PgChannelsRepo::new(pool.clone())),
                        entity_access_service.clone(),
                    ),
                    static_file: static_file_inbound::attachment::StaticFileAttachmentService::new(
                        Arc::new(static_file_outbound::CdnStaticFileRepo::new(
                            "http://localhost".into(),
                        )),
                    ),
                },
            )
            .with_event_broker(macro_event_broker.clone()),
        ),
        ai_stream_registry: crate::cognition::service::ai_stream_registry::AiStreamRegistry::new(
            Arc::new(redis::Client::open("redis://127.0.0.1:6379/").expect("valid redis url")),
        ),
        translation_service: Arc::new(message_translation_core::TranslationService::new(
            message_translation_outbound::RedisTranslationCache(
                redis::Client::open("redis://127.0.0.1:6379/").expect("valid redis url"),
            ),
            message_translation_outbound::GeminiTranslator(recorder.clone()),
            Arc::new(
                crate::cognition::service::translation_source::AuthorizedTranslationSource {
                    messages: document_tool_context.messages.clone(),
                    emails: email_core::message_body::MessageBodyService::new(
                        email_outbound::EmailPgRepo::new(
                            pool.clone(),
                            Arc::new(entity_access_outbound::PgAccessRepository::new(
                                pool.clone(),
                            )),
                        ),
                        (*entity_access_service).clone(),
                    ),
                    access: entity_access_service.clone(),
                },
            ),
            Arc::new(message_translation_outbound::LexicalTextMasking(Arc::new(
                test_lexical_client.clone(),
            ))),
            Arc::new(message_translation_outbound::FlagTranslationRollout::<
                feature_flags_core::fake::FakeFeatureFlags,
            >(None)),
        )),
        web_rate_limiter: rate_limit_core::RateLimitServiceImpl {
            repo: rate_limit_outbound::redis::RedisRateLimitAdapter {
                redis: redis::Client::open("redis://127.0.0.1:6379/").expect("valid redis url"),
            },
        },
        granola_sync: None,
        connectors_state: connectors_inbound::axum_router::ConnectorsRouterState::new(
            composed.connectors.clone(),
            composed.catalog.clone(),
            authorization_state,
        ),
        callbacks_state: connectors_inbound::callbacks::CallbacksState::new(
            composed.sign_ins.clone(),
        ),
        connector_events: None,
        client_jwks: None,
        connectors: composed.connectors.clone(),
        import_service: import_service.clone(),
        onboarding_service,
        macro_event_broker,
    };
    Arc::new(api_context)
}

/// The real connectors composition over the test database, with no hosted
/// source and no flag provider: every user holds only native servers.
fn test_connectors(pool: sqlx::PgPool) -> connectors_outbound::composition::Composed {
    connectors_outbound::composition::compose(
        connectors_outbound::composition::ConnectorsConfig {
            environment: macro_env::Environment::Local,
            app_origin: url::Url::parse("http://localhost:3000").expect("valid test origin"),
            mcp_credentials_key: connectors_outbound::composition::AesKey::try_from(vec![0u8; 32])
                .expect("valid test key"),
            mcp_oauth_client: connectors_outbound::composition::OAuthClientMetadata::new(
                "http://localhost/mcp/servers/auth/client-metadata".to_string(),
                "http://localhost/mcp/servers/auth/callback".to_string(),
            ),
            mcp_pre_registered: connectors_outbound::composition::PreRegisteredProviders::empty(),
            pipedream: None,
            nango: None,
            composio: None,
            connector: None,
            feature_flags: None,
            connect_v2_local_rollout: false,
            nango_local_rollout: false,
            composio_local_rollout: false,
            client_jwks: None,
        },
        pool,
        Arc::new(redis::Client::open("redis://127.0.0.1:6379/").expect("valid redis url")),
        crate::config::test::auth_rpc_client(),
    )
    .expect("the test connectors compose")
}
