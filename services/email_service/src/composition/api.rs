//! Production HTTP service wiring.

use crate::api::context::{ApiContext, AuthorizationService};
use crate::calendar_request_gate::RedisCalendarRequestGate;
use crate::calendar_tokens::CalendarTokenProviderAdapter;
use crate::outbound::email_api::{
    EmailServiceTokenSource, GmailApi, RateBudget, RedisGmailRequestGate,
};
use anyhow::Context;
use calendar_events::{
    domain::{
        invitations::CalendarInvitationResolver, mutations::CalendarMutationServiceImpl,
        service::CalendarService,
    },
    outbound::{google::GoogleCalendarClient, pg::PgCalendarRepository},
};
use document_storage_service_client::DocumentStorageServiceClient;
use email::{
    domain::service::EmailServiceImpl,
    inbound::axum::{
        axum_impls::GmailTokenState, get_thread_router::EmailThreadRouterState,
        previews_router::EmailRouterState,
    },
    outbound::{EmailPgRepo, GmailTokenProviderImpl},
};
use email_api_client::GmailApiClientRepository;
use entity_access::{domain::service::EntityAccessServiceImpl, outbound::PgAccessRepository};
use frecency::{domain::services::FrecencyQueryServiceImpl, outbound::postgres::FrecencyPgStorage};
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_authorization::{
    InternalAuthConfig, MacroAuthJwtValidator, MacroAuthorizationState,
    PgUserApiKeyAuthorizationRepo, PgUserApiKeyAuthorizer,
};
use macro_event_broker::{KafkaEventPublisher, MacroEventBrokerService};
use static_file_service_client::StaticFileServiceClient;
use std::sync::Arc;
use system_properties::{PgSystemPropertiesRepository, SystemPropertiesServiceImpl};
use tokio_util::task::TaskTracker;

/// Environment-derived dependencies of the production HTTP context.
pub(crate) struct ApiDependencies {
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
    pub auth_service_client: authentication_service_client::AuthServiceClient,
    pub sfs_client: StaticFileServiceClient,
    pub dss_client: DocumentStorageServiceClient,
    pub connection_gateway_client: connection_gateway_client::client::ConnectionGatewayClient,
    pub jwt_args: JwtValidationArgs,
    pub macro_event_broker: MacroEventBrokerService<KafkaEventPublisher, TaskTracker>,
    /// Drained at shutdown with the broker's publishes: calendar refreshes
    /// follow a committed write, so they go out on it too.
    pub event_broker_tracker: TaskTracker,
    /// Set from `enable-outlook-notified-message-reads` by the server.
    pub notified_message_reads: email::domain::mailbox::watches::NotifiedMessageReads,
    /// Default-off grouped-command rollout, shared with every API action writer.
    pub mailbox_action_chunks: email::domain::models::mailbox_action::MailboxActionChunking,
    /// This process's IMAP engine; the API does not run its account actors.
    pub imap_engine: Arc<imap_engine::domain::service::Engine>,
}

/// Wires the services for the production listener.
pub(crate) async fn api_context(deps: ApiDependencies) -> anyhow::Result<ApiContext> {
    let ApiDependencies {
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
        macro_authorization::NoBotAuthorizer,
        PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(db.clone())),
    )));

    let sqs_client = Arc::new(sqs_client);
    let gmail_client = Arc::new(gmail_client);
    // HTTP API only reads CRM rows — populate runs in the pubsub
    // worker. The no-op resolver makes the unused branch explicit and
    // keeps reqwest/scraper out of this binary.
    let crm_service = crm::domain::service::CrmServiceImpl::new(
        crm::outbound::companies_repo::CompaniesRepositoryImpl::new(db.clone()),
        crm::outbound::no_op_resolver::NoOpCompanyMetadataResolver,
    );
    let email_service = EmailRouterState::new(
        EmailServiceImpl::new(
            EmailPgRepo::new(db.clone())
                .with_rule_discovery(Arc::new(
                    crm::outbound::email_rule_discovery::PgEmailRuleDiscovery,
                ))
                .with_action_chunking(mailbox_action_chunks.clone()),
            FrecencyQueryServiceImpl::new(FrecencyPgStorage::new(db.clone())),
            (*sqs_client).clone(),
            crm_service,
            entity_access_management::domain::service::EntityAccessManagementServiceImpl::new(
                entity_access_management::outbound::PgRepository::new(db.clone()),
            ),
            config.sent_undo_delay_secs,
        )
        // Lets `from` name a verified send-as alias of the selected inbox.
        .with_sender_provider(email::outbound::GmailSenderProvider::new(
            gmail_client.as_ref().clone(),
            email::outbound::GmailTokenProviderImpl::lazy(
                redis_client.inner.clone(),
                Arc::new(auth_service_client.clone()),
            ),
        ))
        // Renders drafts saved with a Markdown body, as confirmed sends do.
        .with_markdown_renderer(lexical_client::LexicalClient::new(
            config.internal_api_key.to_string(),
            macro_service_urls::LexicalServiceUrl::new()?.to_string(),
        ))
        .with_macro_event_broker(macro_event_broker.clone()),
    );
    let draft_replies = Arc::new(email::domain::draft_reply::DraftReplyService::new(
        email::outbound::draft_reply_pg::DraftReplyPg::new(db.clone()),
        crate::outbound::draft_reply::HarnessReplyWriter::new(
            macro_service_urls::AgentHarnessServiceUrl::new()?.as_ref(),
            config.internal_api_key.as_ref(),
        )?,
        email_service.service(),
        crate::outbound::draft_reply::FlagDraftReplyRollout::new(
            crate::outlook_flags::posthog(&config)?,
            config.environment,
        ),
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
    let calendar_service = Arc::new(CalendarService::new(PgCalendarRepository::new(db.clone())));
    let calendar_mutation_service = Arc::new(
        CalendarMutationServiceImpl::new(
            PgCalendarRepository::new(db.clone()),
            calendar_events::domain::providers::CalendarProviders {
                outlook: email_api_client::OutlookApiClientRepository::with_gate(Arc::new(
                    email_api_client::outbound::microsoft_gate::RedisMicrosoftRequestGate::new(
                        redis_conn.clone(),
                        email_api_client::outbound::microsoft_gate::RequestBudget::Live,
                    ),
                ))?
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
            calendar_events::outbound::gateway_refresh::GatewayCalendarRefresh::new(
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
            email_api_client::domain::service::mailbox::MailboxApiService::new(
                email_api_client::OutlookApiClientRepository::with_gate(Arc::new(
                    crate::outbound::email_api::RedisMicrosoftRequestGate::new(
                        redis_conn.clone(),
                        budget,
                    ),
                ))?,
                crate::api::context::MicrosoftTokens::new(
                    email::outbound::mailbox_pg::PgMailboxSync::new(
                        db.clone(),
                        email::domain::models::UserProvider::Outlook,
                    ),
                    crate::outbound::email_api::MicrosoftCredentialsClient(
                        auth_service_client.as_ref().clone(),
                    ),
                ),
                email_api_client::domain::ports::AlwaysAllowRateLimiter,
            ),
        )
    };
    let outlook_api =
        outlook_mailbox_api(email_api_client::outbound::microsoft_gate::RequestBudget::Live)?;
    let transfer_bytes = Arc::new(
        email::domain::mailbox::drafts::content::DraftContentService {
            repository: EmailPgRepo::new(db.clone()),
            bytes: crate::outbound::mailbox_drafts::MailboxDraftContent {
                provider: crate::outbound::attachment_access::ProviderAttachmentBytes {
                    imap: imap_gateway.clone(),
                    s3: s3_client.clone(),
                    bucket: config.attachment_bucket.to_string(),
                    gmail: crate::outbound::email_api::GmailAttachmentGateway(email_api.clone()),
                    outlook: crate::outbound::email_api::ProviderMailboxGateway(
                        outlook_api.clone(),
                    ),
                },
                s3: s3_client.clone(),
                bucket: config.attachment_bucket.to_string(),
            },
            access: entity_access_service.as_ref().clone(),
        },
    );
    let inbox_catalog = Arc::new(email::domain::mailbox::catalog::InboxCatalogService(
        crate::outbound::inbox_catalog::PgInboxCatalog(db.clone()),
    ));
    let signature_sfs_client = Arc::new(sfs_client.clone());
    let backfill_jobs = Arc::new(email::domain::backfill_jobs::BackfillJobService {
        repository: crate::outbound::backfill_jobs::PgBackfillJobs(db.clone()),
        queue: crate::outbound::backfill_jobs::BackfillInitializationQueue(
            sqs_client.as_ref().clone(),
        ),
    });
    let mailbox_initializer = Arc::new(
        email::domain::mailbox::initialization::MailboxInitializationService::new(
            crate::outbound::mailbox_init::PgMailboxInitialization(db.clone()),
            crate::outbound::mailbox_init::MicrosoftGrantSource(
                auth_service_client.as_ref().clone(),
            ),
        )
        .with_connections_enabled(config.outlook_connections_enabled),
    );
    let inbox_connection = Arc::new(email::domain::mailbox::connection::InboxConnectionService {
        links: crate::outbound::inbox_connection::PgConnectionLinks {
            db: db.clone(),
            lookup: email::outbound::EmailPgRepo::new(db.clone()),
        },
        transactions: crate::outbound::inbox_connection::PgConnectionTransactions(db.clone()),
        provider: crate::outbound::inbox_connection::GoogleConnectionProvider {
            gmail: email_api.clone(),
            auth: auth_service_client.clone(),
            token_info_url: macro_service_urls::GoogleOauthTokenInfoUrl::new()?,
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
        email::domain::mailbox::imap_connection::ImapConnectionService {
            repository: crate::outbound::imap_connection::PgImapConnections(db.clone()),
            gateway: crate::outbound::imap_connection::ImapConnectionClient::new(
                engine.clone(),
                crate::composition::imap_provider_hints(),
            ),
            enrollment: crate::composition::imap_enrollment(&config)?,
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
        deadsimple_webhook_secret: agent_mailbox::inbound::webhook::WebhookSecret::new(
            config.deadsimple_webhook_secret.as_ref().to_owned(),
        ),
        imap_connections,
        gmail_push: Arc::new(email::domain::mailbox::gmail_push::GmailPushService {
            authentication: email::domain::mailbox::gmail_push::GooglePushAuthentication {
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
        user_inbox_deletion: Arc::new(
            email::domain::mailbox::lifecycle::InboxLifecycleService::new(
                crate::outbound::user_deletion::PgDeletedUserInboxes(db.clone()),
                crate::outbound::user_deletion::DeletedUserNotifications(
                    sqs_client.as_ref().clone(),
                ),
            ),
        ),
        inbox_connection,
        backfill_jobs,
        calendar_disconnect: Arc::new(
            email::domain::mailbox::calendar_disconnect::CalendarDisconnectService {
                catalog: inbox_catalog.clone(),
                calendar: crate::outbound::calendar_disconnect::CalendarDisconnect(
                    calendar_mutation_service.clone(),
                ),
            },
        ),
        contacts: Arc::new(email::domain::mailbox::contacts::list::ContactListService {
            catalog: inbox_catalog.clone(),
            repository: crate::outbound::inbox_contacts::PgInboxContacts(db.clone()),
        }),
        scheduled_drafts: Arc::new(email::domain::scheduled::drafts::ScheduledDraftService {
            repository: crate::outbound::scheduled_drafts::PgScheduledDrafts(db.clone()),
        }),
        signature_settings: Arc::new(
            email::domain::signature_settings::SignatureSettingsService {
                writer: crate::outbound::signature_settings::PgSignatureSettings(db.clone()),
                images: crate::outbound::signature_settings::SignatureImageRehoster {
                    db: db.clone(),
                    sfs: signature_sfs_client,
                },
                provider: crate::outbound::signature_settings::GmailSignatures {
                    email_api: email_api.clone(),
                    gmail: gmail_client.clone(),
                },
            },
        ),
        message_labels: Arc::new(email::domain::message_labels::MessageLabelService {
            repository: crate::outbound::message_labels::PgMessageLabels(
                db.clone(),
                EmailPgRepo::new(db.clone()).with_action_chunking(mailbox_action_chunks),
            ),
            enqueuer: sqs_client.as_ref().clone(),
            broker: macro_event_broker.clone(),
        }),
        message_reads: Arc::new(email::domain::message_reads::MessageReadService {
            repository: crate::outbound::message_reads::PgMessageReads(db.clone()),
        }),
        draft_transfers: Arc::new(email::domain::draft_transfer::DraftTransferService {
            repository: EmailPgRepo::new(db.clone()),
            bytes: transfer_bytes,
            storage: crate::outbound::draft_attachment_storage::DraftAttachmentS3 {
                s3: s3_client.clone(),
                bucket: config.attachment_bucket.to_string(),
            },
        }),
        inbox_lifecycle: Arc::new(crate::composition::inbox_lifecycle(
            engine.clone(),
            email_api_client::OutlookApiClientRepository::with_gate(Arc::new(
                crate::outbound::email_api::RedisMicrosoftRequestGate::new(
                    redis_conn.clone(),
                    email_api_client::outbound::microsoft_gate::RequestBudget::Live,
                ),
            ))?,
            db.clone(),
            auth_service_client.as_ref().clone(),
            sqs_client.as_ref().clone(),
            connection_gateway_client.clone(),
        )),
        mailbox_settings: Arc::new(
            email::domain::mailbox::settings::MailboxSettingsService::new(
                email::outbound::mailbox_pg::PgMailboxSync::new(
                    db.clone(),
                    email::domain::models::UserProvider::Outlook,
                ),
                crate::outbound::mailbox_settings::ProviderMailboxSettings {
                    db: db.clone(),
                    imap: imap_gateway.clone(),
                    gmail: email_api.clone(),
                    outlook: outlook_api.clone(),
                },
            ),
        ),
        mailbox_notifications: Arc::new(
            email::domain::mailbox::watches::MailboxWatchNotifications::new(
                email::outbound::mailbox_pg::PgMailboxSync::new(
                    db.clone(),
                    email::domain::models::UserProvider::Outlook,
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
        recent_inbox: Arc::new(email::domain::recent_inbox::RecentInboxService::new(
            crate::outbound::recent_inbox::PgRecentInboxes(db.clone()),
            crate::outbound::recent_inbox::ProviderRecentInbox {
                imap: imap_gateway.clone(),
                gmail: email_api.clone(),
                gmail_window,
                outlook: outlook_api.clone(),
            },
        )),
        message_sources: Arc::new(email::domain::message_source::MessageSourceService {
            repository: EmailPgRepo::new(db.clone()),
            provider: crate::outbound::message_source::ProviderMessageSource {
                imap: imap_gateway.clone(),
                gmail: email_api.clone(),
                outlook: outlook_api.clone(),
            },
            access: entity_access_service.as_ref().clone(),
        }),
        attachment_reads: Arc::new(email::domain::attachment_access::AttachmentReadService {
            repository: EmailPgRepo::new(db.clone()),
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
                    email_api_client::outbound::microsoft_gate::RequestBudget::LiveQueued,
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
            email::domain::service::attachments::StagedAttachmentSender::new(
                email_service.service(),
                EmailPgRepo::new(db.clone()),
                crate::outbound::draft_attachment_storage::DraftAttachmentS3 {
                    s3: s3_client.clone(),
                    bucket: config.attachment_bucket.to_string(),
                },
            ),
        ),
        draft_attachments: Arc::new(email::domain::draft_attachments::DraftAttachmentService {
            repository: email::outbound::EmailPgRepo::new(db.clone()),
            storage: crate::outbound::draft_attachment_storage::DraftAttachmentS3 {
                s3: s3_client.clone(),
                bucket: config.attachment_bucket.to_string(),
            },
            access: entity_access_service.as_ref().clone(),
        }),
        mailbox_initializer,
        read_receipts,
        draft_replies,
        invitations: Arc::new(email::domain::invitations::InvitationService::new(
            email::outbound::invitation_pg::InvitationPgRepository(db.clone()),
            // calendar_service's sync kill switch rejects RSVP writes itself.
            CalendarInvitationResolver::new(PgCalendarRepository::new(db.clone())),
            calendar_mutation_service,
        )),
        correlation: agent_correlation::inbound::CorrelationState::new(db, jwt_args),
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
