//! Production HTTP service wiring.

use crate::api::context::{ApiContext, AuthorizationService};
use crate::calendar_request_gate::RedisCalendarRequestGate;
use crate::calendar_tokens::CalendarTokenProviderAdapter;
use crate::outbound::email_api::{
    EmailServiceTokenSource, GmailApi, RateBudget, RedisGmailRequestGate,
};
use anyhow::Context;
use document_storage_service_client::DocumentStorageServiceClient;
use email_api_client_outbound::GmailApiClientRepository;
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use static_file_service_client::StaticFileServiceClient;
use std::sync::Arc;
use tokio_util::task::TaskTracker;
use {
    calendar_events_core::invitations::CalendarInvitationResolver,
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
use {
    frecency_core::services::FrecencyQueryServiceImpl,
    frecency_outbound::postgres::FrecencyPgStorage,
};
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::MacroAuthJwtValidator,
    macro_authorization_outbound::PgUserApiKeyAuthorizationRepo,
    macro_authorization_outbound::PgUserApiKeyAuthorizer,
};
use {
    macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
};
use {
    system_properties_core::service::SystemPropertiesServiceImpl,
    system_properties_outbound::pgpool::PgSystemPropertiesRepository,
};

/// Environment-derived dependencies of the production HTTP context.
pub(crate) struct ApiDependencies {
    /// The service's one flag reader.
    pub flags: feature_flags_outbound::FeatureFlagsClient,
    pub read_receipts: crate::composition::ReadReceipts,
    pub agent_mailboxes: Arc<crate::composition::agent_mailboxes::AgentMailboxSvc>,
    pub agent_mail_arrivals: Arc<crate::composition::agent_mailboxes::MailArrivalsSvc>,
    pub config: crate::config::Config,
    pub db: sqlx::PgPool,
    pub sqs_client: sqs_client::SQS,
    pub contacts_ingress: Arc<crate::composition::ContactsProducer>,
    pub s3_client: s3_client::S3,
    pub gmail_client: gmail_client::GmailClient,
    pub redis_client: crate::util::redis::RedisClient,
    pub auth_service_client: authentication_service_rpc::client::AuthRpcClient,
    pub sfs_client: StaticFileServiceClient,
    pub dss_client: DocumentStorageServiceClient,
    pub connection_gateway_client: connection_gateway_client::client::ConnectionGatewayClient,
    pub jwt_args: JwtValidationArgs,
    pub macro_event_broker: MacroEventBrokerService<
        KafkaEventPublisher,
        macro_event_broker_outbound::spawner::TrackedSpawner,
    >,
    /// Drained at shutdown with the broker's publishes: calendar refreshes
    /// follow a committed write, so they go out on it too.
    pub event_broker_tracker: TaskTracker,
    /// Set from `enable-outlook-notified-message-reads` by the server.
    pub notified_message_reads: email_core::mailbox::watches::NotifiedMessageReads,
    /// Default-off grouped-command rollout, shared with every API action writer.
    pub mailbox_action_chunks: email_core::models::mailbox_action::MailboxActionChunking,
    /// This process's IMAP engine; the API does not run its account actors.
    pub imap_engine: Arc<imap_engine_core::service::Engine>,
}

/// Wires the services for the production listener.
pub(crate) async fn api_context(deps: ApiDependencies) -> anyhow::Result<ApiContext> {
    let ApiDependencies {
        flags,
        imap_engine: engine,
        read_receipts,
        agent_mailboxes,
        agent_mail_arrivals,
        config,
        db,
        sqs_client,
        contacts_ingress,
        s3_client,
        gmail_client,
        redis_client,
        auth_service_client,
        sfs_client,
        dss_client,
        connection_gateway_client,
        jwt_args,
        macro_event_broker,
        event_broker_tracker,
        notified_message_reads,
        mailbox_action_chunks,
    } = deps;
    let gmail_api_repository = GmailApiClientRepository::new(gmail_client.clone());

    let system_properties_service = Arc::new(SystemPropertiesServiceImpl::new(
        PgSystemPropertiesRepository::new(db.clone()),
    ));

    let authorization_state = MacroAuthorizationState::new(Arc::new(AuthorizationService::new(
        MacroAuthJwtValidator::new(jwt_args.clone()),
        InternalAuthConfig {
            api_key: config.internal_api_key.to_string(),
            default_user_id: Some("macro|INTERNAL@macro.com".to_string()),
        },
        macro_authorization_core::ports::NoBotAuthorizer,
        PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(db.clone())),
    )));

    let sqs_client = Arc::new(sqs_client);
    let gmail_client = Arc::new(gmail_client);
    // HTTP API only reads CRM rows — populate runs in the pubsub
    // worker. The no-op resolver makes the unused branch explicit and
    // keeps reqwest/scraper out of this binary.
    let crm_service = crm_core::service::CrmServiceImpl::new(
        crm_outbound::companies_repo::CompaniesRepositoryImpl::new(db.clone()),
        crm_outbound::no_op_resolver::NoOpCompanyMetadataResolver,
    );
    let email_service = EmailRouterState::new(
        EmailServiceImpl::new(
            EmailPgRepo::new(
                db.clone(),
                std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
            )
            .with_rule_discovery(Arc::new(
                crm_outbound::email_rule_discovery::PgEmailRuleDiscovery,
            ))
            .with_action_chunking(mailbox_action_chunks.clone()),
            FrecencyQueryServiceImpl::new(FrecencyPgStorage::new(db.clone())),
            email_outbound::sqs_enqueuer::SqsEmailEnqueuer((*sqs_client).clone()),
            crm_service,
            entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
                entity_access_management_outbound::PgRepository::new(db.clone()),
            ),
            config.sent_undo_delay_secs,
        )
        // Lets `from` name a verified send-as alias of the selected inbox.
        .with_sender_provider(email_outbound::GmailSenderProvider::new(
            gmail_client.as_ref().clone(),
            email_outbound::GmailTokenProviderImpl::lazy(
                redis_client.inner.clone(),
                Arc::new(auth_service_client.clone()),
            ),
        ))
        // Renders drafts saved with a Markdown body, as confirmed sends do.
        .with_markdown_renderer(email_outbound::LexicalMarkdownRenderer::new(
            lexical_client::LexicalClient::new(
                config.internal_api_key.to_string(),
                service_urls::LexicalServiceUrl::new()?.to_string(),
            ),
        ))
        .with_macro_event_broker(macro_event_broker.clone()),
    );
    let draft_replies = Arc::new(email_core::draft_reply::DraftReplyService::new(
        email_outbound::draft_reply_pg::DraftReplyPg::new(db.clone()),
        crate::outbound::draft_reply::HarnessReplyWriter::new(
            service_urls::AgentHarnessServiceUrl::new()?.as_ref(),
            config.internal_api_key.as_ref(),
        )?,
        email_service.service(),
        crate::outbound::draft_reply::FlagDraftReplyRollout::new(flags.clone()),
    ));
    let entity_access_service = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
        db.clone(),
    )));
    let email_thread_state = EmailThreadRouterState {
        service: email_service.service(),
        access_service: entity_access_service.clone(),
        authorization_state: authorization_state.clone(),
    };
    let auth_service_client = Arc::new(auth_service_client);
    let redis_conn = redis_client
        .inner
        .get_multiplexed_async_connection()
        .await
        .context("failed to get multiplexed redis connection for gmail token provider")?;
    let gate_connection = redis_client
        .inner
        .get_connection_manager()
        .await
        .context("failed to get reconnecting redis connection for the gmail request gate")?;
    let gmail_api = |budget: RateBudget| {
        GmailApi::new(
            gmail_api_repository.clone(),
            EmailServiceTokenSource::new(
                db.clone(),
                redis_conn.clone(),
                auth_service_client.as_ref().clone(),
                sqs_client.as_ref().clone(),
            ),
            RedisGmailRequestGate::new(gate_connection.clone(), budget),
        )
    };
    let email_api = gmail_api(RateBudget::Live);
    // A window of a user's mail is bulk work: it reads in the backfill share.
    let gmail_window = gmail_api(RateBudget::Backfill);
    let redis_client = Arc::new(redis_client);
    let gmail_token_state = GmailTokenState::new(GmailTokenProviderImpl::new(
        redis_conn.clone(),
        auth_service_client.clone(),
    ));
    let calendar_service = Arc::new(
        CalendarService::new(PgCalendarRepository::new(db.clone()))
            .with_event_broker(macro_event_broker.clone()),
    );
    let calendar_mutation_service = Arc::new(
        CalendarMutationServiceImpl::new(
            PgCalendarRepository::new(db.clone()),
            calendar_events_core::providers::CalendarProviders {
                outlook: email_api_client_outbound::OutlookApiClientRepository::with_gate(
                    Arc::new(
                        email_api_client_outbound::microsoft_gate::RedisMicrosoftRequestGate::new(
                            redis_conn.clone(),
                            email_api_client_outbound::microsoft_gate::RequestBudget::Live,
                        ),
                    ),
                )?
                .with_rejected_token_refresh(Arc::new(
                    CalendarTokenProviderAdapter::new(
                        redis_conn.clone(),
                        auth_service_client.clone(),
                    ),
                )),
                google: GoogleCalendarClient::with_gate(
                    reqwest::Client::builder()
                        .timeout(std::time::Duration::from_secs(30))
                        .build()
                        .context("failed to build the google calendar mutation http client")?,
                    RedisCalendarRequestGate::new((*redis_client).clone()),
                ),
            },
            CalendarTokenProviderAdapter::new(redis_conn.clone(), auth_service_client.clone()),
            macro_event_broker.clone(),
            calendar_events_outbound::gateway_refresh::GatewayCalendarRefresh::new(
                connection_gateway_client.clone(),
                db.clone(),
                event_broker_tracker,
            )
            .with_sends(cfg!(feature = "connection_gateway")),
        )
        .with_outlook_writes_enabled(config.outlook_writes_enabled),
    );
    let imap_gateway = crate::composition::imap_gateway(engine.clone(), db.clone());
    let outlook_mailbox_api = |budget| -> anyhow::Result<crate::api::context::OutlookApi> {
        Ok(
            email_api_client_core::service::mailbox::MailboxApiService::new(
                email_api_client_outbound::OutlookApiClientRepository::with_gate(Arc::new(
                    crate::outbound::email_api::RedisMicrosoftRequestGate::new(
                        redis_conn.clone(),
                        budget,
                    ),
                ))?,
                crate::api::context::MicrosoftTokens::new(
                    email_outbound::mailbox_pg::PgMailboxSync::new(
                        db.clone(),
                        email_core::models::UserProvider::Outlook,
                    ),
                    crate::outbound::email_api::MicrosoftCredentialsClient(
                        auth_service_client.as_ref().clone(),
                    ),
                ),
                email_api_client_core::ports::AlwaysAllowRateLimiter,
            ),
        )
    };
    let outlook_api =
        outlook_mailbox_api(email_api_client_outbound::microsoft_gate::RequestBudget::Live)?;
    let transfer_bytes = Arc::new(email_core::mailbox::drafts::content::DraftContentService {
        repository: EmailPgRepo::new(
            db.clone(),
            std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
        ),
        bytes: crate::outbound::mailbox_drafts::MailboxDraftContent {
            provider: crate::outbound::attachment_access::ProviderAttachmentBytes {
                imap: imap_gateway.clone(),
                s3: s3_client.clone(),
                bucket: config.attachment_bucket.to_string(),
                gmail: crate::outbound::email_api::GmailAttachmentGateway(email_api.clone()),
                outlook: crate::outbound::email_api::ProviderMailboxGateway(outlook_api.clone()),
            },
            s3: s3_client.clone(),
            bucket: config.attachment_bucket.to_string(),
        },
        access: entity_access_service.as_ref().clone(),
    });
    let inbox_catalog = Arc::new(email_core::mailbox::catalog::InboxCatalogService(
        crate::outbound::inbox_catalog::PgInboxCatalog(db.clone()),
    ));
    let signature_sfs_client = Arc::new(sfs_client.clone());
    let backfill_jobs = Arc::new(email_core::backfill_jobs::BackfillJobService {
        repository: crate::outbound::backfill_jobs::PgBackfillJobs(db.clone()),
        queue: crate::outbound::backfill_jobs::BackfillInitializationQueue(
            sqs_client.as_ref().clone(),
        ),
    });
    let mailbox_initializer = Arc::new(
        email_core::mailbox::initialization::MailboxInitializationService::new(
            crate::outbound::mailbox_init::PgMailboxInitialization(db.clone()),
            crate::outbound::mailbox_init::MicrosoftGrantSource(
                auth_service_client.as_ref().clone(),
            ),
        )
        .with_connections_enabled(config.outlook_connections_enabled),
    );
    let inbox_connection = Arc::new(email_core::mailbox::connection::InboxConnectionService {
        links: crate::outbound::inbox_connection::PgConnectionLinks {
            db: db.clone(),
            lookup: email_outbound::EmailPgRepo::new(
                db.clone(),
                std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
            ),
        },
        transactions: crate::outbound::inbox_connection::PgConnectionTransactions(db.clone()),
        provider: crate::outbound::inbox_connection::GoogleConnectionProvider {
            gmail: email_api.clone(),
            auth: auth_service_client.clone(),
            token_info_url: service_urls::GoogleOauthTokenInfoUrl::new()?,
        },
        grants: crate::outbound::inbox_connection::GoogleConnectionGrants {
            db: db.clone(),
            calendar: calendar_service.clone(),
        },
        initializer: mailbox_initializer.clone(),
        backfill: crate::outbound::inbox_connection::InitialConnectionBackfill {
            jobs: backfill_jobs.clone(),
            history: crate::outbound::inbox_connection::ConnectionHistory(db.clone()),
            events: crate::outbound::inbox_connection::ConnectionEvents(macro_event_broker.clone()),
        },
        identity: crate::outbound::inbox_connection::LoginEmailIdentity,
        failure_observer: crate::api::context::InitFailureObserver,
    });
    let imap_connections = Arc::new(
        email_core::mailbox::imap_connection::ImapConnectionService {
            repository: crate::outbound::imap_connection::PgImapConnections(db.clone()),
            gateway: crate::outbound::imap_connection::ImapConnectionClient::new(
                engine.clone(),
                crate::composition::imap_provider_hints(),
            ),
            enrollment: crate::composition::imap_enrollment(flags.clone()),
        },
    );
    Ok(ApiContext {
        agent_mail_snapshots: Arc::new(crate::composition::agent_mailboxes::mail_snapshots(
            agent_mailboxes.clone(),
            db.clone(),
        )),
        agent_mail_admin: Arc::new(crate::composition::agent_mailboxes::mail_admin(
            &config,
            agent_mailboxes.clone(),
        )?),
        agent_mailboxes,
        agent_mail_arrivals,
        deadsimple_webhook_secret: agent_mailbox_inbound::webhook::WebhookSecret::new(
            config.deadsimple_webhook_secret.as_ref().to_owned(),
        ),
        imap_connections,
        gmail_push: Arc::new(email_core::mailbox::gmail_push::GmailPushService {
            authentication: email_core::mailbox::gmail_push::GooglePushAuthentication {
                cache: crate::outbound::gmail_push::GooglePushKeyCache(redis_client.clone()),
                source: crate::outbound::gmail_push::GooglePushKeySource(gmail_client.clone()),
                verifier: crate::outbound::gmail_push::GooglePushTokenVerifier(
                    gmail_client.clone(),
                ),
            },
            require_authentication: cfg!(feature = "gmail_webhook_auth"),
            inboxes: crate::outbound::gmail_push::PgPushInboxes(db.clone()),
            queue: crate::outbound::gmail_push::GmailPushNotifications(sqs_client.as_ref().clone()),
        }),
        inbox_connection,
        backfill_jobs,
        calendar_disconnect: Arc::new(
            email_core::mailbox::calendar_disconnect::CalendarDisconnectService {
                catalog: inbox_catalog.clone(),
                calendar: crate::outbound::calendar_disconnect::CalendarDisconnect(
                    calendar_mutation_service.clone(),
                ),
            },
        ),
        contacts: Arc::new(email_core::mailbox::contacts::list::ContactListService {
            catalog: inbox_catalog.clone(),
            repository: crate::outbound::inbox_contacts::PgInboxContacts(db.clone()),
        }),
        scheduled_drafts: Arc::new(email_core::scheduled::drafts::ScheduledDraftService {
            repository: crate::outbound::scheduled_drafts::PgScheduledDrafts(db.clone()),
        }),
        signature_settings: Arc::new(email_core::signature_settings::SignatureSettingsService {
            writer: crate::outbound::signature_settings::PgSignatureSettings(db.clone()),
            images: crate::outbound::signature_settings::SignatureImageRehoster {
                db: db.clone(),
                sfs: signature_sfs_client,
            },
            provider: crate::outbound::signature_settings::GmailSignatures {
                email_api: email_api.clone(),
                gmail: gmail_client.clone(),
            },
        }),
        message_labels: Arc::new(email_core::message_labels::MessageLabelService {
            repository: crate::outbound::message_labels::PgMessageLabels(
                db.clone(),
                EmailPgRepo::new(
                    db.clone(),
                    std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
                        db.clone(),
                    )),
                )
                .with_action_chunking(mailbox_action_chunks),
            ),
            enqueuer: email_outbound::sqs_enqueuer::SqsEmailEnqueuer(sqs_client.as_ref().clone()),
            broker: macro_event_broker.clone(),
        }),
        message_reads: Arc::new(email_core::message_reads::MessageReadService {
            repository: crate::outbound::message_reads::PgMessageReads(db.clone()),
        }),
        draft_transfers: Arc::new(email_core::draft_transfer::DraftTransferService {
            repository: EmailPgRepo::new(
                db.clone(),
                std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
            ),
            bytes: transfer_bytes,
            storage: crate::outbound::draft_attachment_storage::DraftAttachmentS3 {
                s3: s3_client.clone(),
                bucket: config.attachment_bucket.to_string(),
            },
        }),
        inbox_lifecycle: Arc::new(crate::composition::inbox_lifecycle(
            engine.clone(),
            email_api_client_outbound::OutlookApiClientRepository::with_gate(Arc::new(
                crate::outbound::email_api::RedisMicrosoftRequestGate::new(
                    redis_conn.clone(),
                    email_api_client_outbound::microsoft_gate::RequestBudget::Live,
                ),
            ))?,
            db.clone(),
            auth_service_client.as_ref().clone(),
            sqs_client.as_ref().clone(),
            connection_gateway_client.clone(),
        )),
        label_rename: Arc::new(crate::composition::label_rename(
            db.clone(),
            email_api.clone(),
            sqs_client.as_ref().clone(),
        )),
        label_management: Arc::new(crate::outbound::label_rename::LabelManagementRollout::new(
            flags,
        )),
        mailbox_settings: Arc::new(email_core::mailbox::settings::MailboxSettingsService::new(
            email_outbound::mailbox_pg::PgMailboxSync::new(
                db.clone(),
                email_core::models::UserProvider::Outlook,
            ),
            crate::outbound::mailbox_settings::ProviderMailboxSettings {
                db: db.clone(),
                imap: imap_gateway.clone(),
                gmail: email_api.clone(),
                outlook: outlook_api.clone(),
            },
        )),
        mailbox_notifications: Arc::new(
            email_core::mailbox::watches::MailboxWatchNotifications::new(
                email_outbound::mailbox_pg::PgMailboxSync::new(
                    db.clone(),
                    email_core::models::UserProvider::Outlook,
                ),
            )
            .with_message_reads(notified_message_reads),
        ),
        inbox_catalog,
        inbox_health: Arc::new(crate::composition::inbox_health(
            crate::outbound::inbox_health::PgInboxHealth {
                db: db.clone(),
                redis: redis_client.as_ref().clone(),
                queue: sqs_client.as_ref().clone(),
            },
            imap_gateway.clone(),
            email_api.clone(),
            auth_service_client.as_ref().clone(),
            macro_event_broker.clone(),
            contacts_ingress,
        )),
        label_catalog_look: Arc::new(
            email_core::mailbox::label_catalog_look::LabelCatalogLookService {
                inboxes: crate::outbound::label_catalog_look::LookedAtGmailInboxes(
                    EmailPgRepo::new(
                        db.clone(),
                        Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
                    ),
                ),
                window: crate::outbound::label_catalog_look::LabelCatalogLookWindow(
                    redis_client.clone(),
                ),
                requests: crate::outbound::label_catalog_look::LabelCatalogLookQueue(
                    sqs_client.as_ref().clone(),
                ),
            },
        ),
        recent_inbox: Arc::new(email_core::recent_inbox::RecentInboxService::new(
            crate::outbound::recent_inbox::PgRecentInboxes(db.clone()),
            crate::outbound::recent_inbox::ProviderRecentInbox {
                imap: imap_gateway.clone(),
                gmail: email_api.clone(),
                gmail_window,
                outlook: outlook_api.clone(),
            },
        )),
        message_sources: Arc::new(email_core::message_source::MessageSourceService {
            repository: EmailPgRepo::new(
                db.clone(),
                std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
            ),
            provider: crate::outbound::message_source::ProviderMessageSource {
                imap: imap_gateway.clone(),
                gmail: email_api.clone(),
                outlook: outlook_api.clone(),
            },
            access: entity_access_service.as_ref().clone(),
        }),
        attachment_reads: Arc::new(email_core::attachment_access::AttachmentReadService {
            repository: EmailPgRepo::new(
                db.clone(),
                std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
            ),
            // Someone is waiting on these reads (an attachment being opened or
            // downloaded, often many at once by an agent), so a busy mailbox
            // makes them wait briefly for room instead of refusing them.
            provider: crate::outbound::attachment_access::ProviderAttachmentBytes {
                imap: imap_gateway.clone(),
                s3: s3_client.clone(),
                bucket: config.attachment_bucket.to_string(),
                gmail: crate::outbound::email_api::GmailAttachmentGateway(gmail_api(
                    RateBudget::LiveQueued,
                )),
                outlook: crate::outbound::email_api::ProviderMailboxGateway(outlook_mailbox_api(
                    email_api_client_outbound::microsoft_gate::RequestBudget::LiveQueued,
                )?),
            },
            files: crate::outbound::attachment_access::MailAttachmentFiles {
                db: db.clone(),
                s3: s3_client.clone(),
                bucket: config.attachment_bucket.to_string(),
                distribution_url: config.email_service_cloudfront_distribution_url.to_string(),
                public_key_id: config
                    .email_service_cloudfront_signer_public_key_id
                    .to_string(),
                private_key: config
                    .email_service_cloudfront_signer_private_key
                    .as_ref()
                    .to_owned(),
                url_ttl_seconds: config.email_service_presigned_url_ttl_secs,
                dss: dss_client.clone(),
                sfs: sfs_client.clone(),
                properties: system_properties_service.clone(),
            },
            access: entity_access_service.as_ref().clone(),
        }),
        event_forward_sender: Arc::new(
            email_core::service::attachments::StagedAttachmentSender::new(
                email_service.service(),
                EmailPgRepo::new(
                    db.clone(),
                    std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
                        db.clone(),
                    )),
                ),
                crate::outbound::draft_attachment_storage::DraftAttachmentS3 {
                    s3: s3_client.clone(),
                    bucket: config.attachment_bucket.to_string(),
                },
            ),
        ),
        draft_attachments: Arc::new(email_core::draft_attachments::DraftAttachmentService {
            repository: email_outbound::EmailPgRepo::new(
                db.clone(),
                std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
            ),
            storage: crate::outbound::draft_attachment_storage::DraftAttachmentS3 {
                s3: s3_client.clone(),
                bucket: config.attachment_bucket.to_string(),
            },
            access: entity_access_service.as_ref().clone(),
        }),
        mailbox_initializer,
        read_receipts,
        draft_replies,
        invitations: Arc::new(email_core::invitations::InvitationService::new(
            email_outbound::invitation_pg::InvitationPgRepository(db.clone()),
            // calendar_service's sync kill switch rejects RSVP writes itself.
            CalendarInvitationResolver::new(PgCalendarRepository::new(db.clone())),
            calendar_mutation_service,
        )),
        correlation: agent_correlation_inbound::CorrelationState::new(
            agent_correlation_outbound::PgCorrelationRepository(db),
            jwt_args,
        ),
        internal_api_key: config.internal_api_key.clone(),
        config: Arc::new(config),
        authorization_state: authorization_state.clone(),
        email_service,
        entity_access_service,
        email_thread_state,
        gmail_token_state,
        calendar_service,
    })
}
