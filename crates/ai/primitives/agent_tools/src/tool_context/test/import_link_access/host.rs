use crate::tool_context::*;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path, path_regex},
};

pub(super) struct Host {
    pub creator: crate::ToolEntityCreator,
    /// The sync service the documents above were initialized through.
    pub sync: sync_service_client::SyncServiceClient,
    pub http: MockServer,
}

pub(super) async fn host(pool: &PgPool) -> Host {
    let http = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/snapshot/notion"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"snapshot":"AQID", "markdown":"Body"})),
        )
        .mount(&http)
        .await;
    Mock::given(method("POST"))
        .and(path("/snapshot/markdown"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![1, 2, 3]))
        .mount(&http)
        .await;
    Mock::given(method("POST"))
        .and(path_regex(r"/document/.*/initialize"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&http)
        .await;
    let lexical = lexical_client::LexicalClient::new("test".into(), http.uri());
    let sync = sync_service_client::SyncServiceClient::new("test".into(), http.uri());
    let access = Arc::new(ToolEntityAccessService::new(
        entity_access_outbound::PgAccessRepository::new(pool.clone()),
    ));
    let registrar = entity_registry_db_utils::OwnedEntityRegistrar::new(
        entity_registry_core::OwnerGrantPolicy::new(bots_outbound::pg_bots_repo::PgBotsRepo::new(
            pool.clone(),
        )),
    );
    // All event delivery is confined to an unavailable loopback endpoint.
    let broker = macro_event_broker_core::MacroEventBrokerService::new(
        macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher::new("127.0.0.1:1")
            .unwrap(),
        macro_event_broker_outbound::spawner::TrackedSpawner::new(
            tokio_util::task::TaskTracker::new(),
        ),
    );
    let properties =
        build_properties_service_with_broker(pool.clone(), access.clone(), broker.clone());
    let s3_config = aws_sdk_s3::Config::builder()
        .behavior_version(aws_sdk_s3::config::BehaviorVersion::latest())
        .region(aws_sdk_s3::config::Region::new("us-east-1"))
        .credentials_provider(aws_sdk_s3::config::Credentials::new(
            "test", "test", None, None, "test",
        ))
        .build();
    let document_service = documents_core::service::DocumentServiceImpl::new(
        documents_outbound::pg_document_repo::PgDocumentRepo::new(pool.clone(), registrar.clone()),
        documents_core::models::CloudFrontConfig {
            signing_mode: std::sync::Arc::new(
                documents_outbound::signing_mode::CloudFrontSigningMode,
            ),
            distribution_url: http.uri(),
            signer_public_key_id: "test".into(),
            signer_private_key: "test".into(),
            presigned_url_expiry_seconds: 60,
            browser_cache_expiry_seconds: 60,
        },
        documents_outbound::clients::SyncServiceDocuments::new(sync.clone()),
        documents_outbound::s3_upload_url::S3UploadUrlAdapter::new(
            aws_sdk_s3::Client::from_conf(s3_config),
            "test",
            "test",
        ),
        build_task_properties_adapter(pool.clone(), properties.clone(), access.clone()),
        NoOpConnectionService,
        ToolEntityAccessManagementService::new(
            entity_access_management_outbound::PgRepository::new(pool.clone()),
        ),
        foreign_entity_core::service::ForeignEntityServiceImpl::new(
            foreign_entity_outbound::pg_foreign_entity_repo::PgForeignEntityRepo::new(pool.clone()),
        ),
        broker.clone(),
    );
    let mut documents = documents_inbound::toolset::DocumentToolContext::new(
        document_service,
        (*access).clone(),
        lexical.clone(),
        sync.clone(),
        documents_outbound::editing_worker_client::ReqwestEditingWorkerClient::from_url(http.uri()),
        "test".into(),
        build_message_service_without_side_effects(pool.clone(), Arc::new(lexical.clone())),
        documents_outbound::adapters::ClientDocumentAdapters::new(lexical.clone(), sync.clone()),
    );
    documents.creator = documents_core::create::DocumentCreator::new(
        documents.service.clone(),
        documents_outbound::markdown_init::LexicalSyncMarkdownInitializer::new(
            documents_outbound::clients::LexicalDocuments::new(lexical.clone()),
            documents_outbound::clients::SyncServiceDocuments::new(sync.clone()),
        ),
        documents_outbound::document_bytes_upload::ReqwestDocumentBytesUploader::default(),
        documents_core::ports::mentions::NoOpDocumentMentionTracker,
    );
    let initiatives = build_initiative_tool_context(
        pool.clone(),
        &documents,
        properties.clone(),
        access.clone(),
        broker.clone(),
    );
    let project_service = Arc::new(folder_core::service::ProjectServiceImpl::new(
        folder_outbound::PgProjectRepo::new(pool.clone(), registrar),
        folder_core::ports::UnavailableProjectUploadUrlPort,
        folder_core::ports::UnavailableBulkUploadRequestPort,
        folder_core::ports::UnavailableShaCounterPort,
        ToolEntityAccessManagementService::new(
            entity_access_management_outbound::PgRepository::new(pool.clone()),
        ),
        folder_core::ports::UnavailableProjectSearchIndexer,
        folder_core::ports::UnavailableFiledItemsUnfiler,
        None,
        broker,
    ));
    let databases = build_databases_tool_context(
        pool.clone(),
        access.clone(),
        ToolTableEventPublisher::NoOp(Default::default()),
        MaybeToolEventBroker::NoOp(Default::default()),
    );
    Host {
        creator: crate::ToolEntityCreator {
            notion_link_editor: None,
            document_creator: documents.creator,
            document_service: documents.service,
            entity_access_service: access.clone(),
            channel_service: build_channel_tool_context_without_side_effects(
                pool.clone(),
                Arc::new(lexical),
            )
            .service,
            task_properties: build_task_properties_adapter(
                pool.clone(),
                properties.clone(),
                access,
            ),
            document_properties:
                import_outbound::document_properties::DocumentPropertiesApplicator::new(properties),
            team_repository: build_team_repository(pool.clone()),
            initiative_service: initiatives.service,
            project_service,
            databases_service: databases.service,
        },
        sync,
        http,
    }
}

pub(super) struct Users {
    pub owner: MacroUserIdStr<'static>,
    pub teammate: MacroUserIdStr<'static>,
    pub team: Uuid,
}

pub(super) async fn users(pool: &PgPool) -> anyhow::Result<Users> {
    let run = Uuid::now_v7();
    let owner = MacroUserIdStr::parse_from_str(&format!("macro|import-owner-{run}@example.com"))?
        .into_owned();
    let teammate =
        MacroUserIdStr::parse_from_str(&format!("macro|import-teammate-{run}@example.com"))?
            .into_owned();
    for user in [&owner, &teammate] {
        let id = Uuid::now_v7();
        sqlx::query!("INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)", id, user.as_ref()).execute(pool).await?;
        sqlx::query!(
            r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
            user.as_ref(),
            id
        )
        .execute(pool)
        .await?;
    }
    let team = Uuid::now_v7();
    sqlx::query!("INSERT INTO team (id, name, owner_id, seat_count, default_link_share) VALUES ($1, 'Import Team', $2, 2, 'TEAM')", team, owner.as_ref()).execute(pool).await?;
    sqlx::query!("INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $3, 'owner'), ($2, $3, 'member')", owner.as_ref(), teammate.as_ref(), team).execute(pool).await?;
    Ok(Users {
        owner,
        teammate,
        team,
    })
}
