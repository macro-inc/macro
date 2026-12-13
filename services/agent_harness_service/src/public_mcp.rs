//! Public workspace MCP and OAuth, hosted on the harness's public listener.
mod agent_keys;
mod analytics;
mod events;
mod macro_api_tokens;
mod markdown_images;
#[cfg(test)]
mod test;
mod tool_response;
mod tool_service;

use crate::config::Config;
use analytics::McpAnalytics;
use analytics_client::{AnalyticsClient, AnalyticsClientConfig, PostHogConfig};
use anyhow::Context;
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use mcp_auth_proxy::{
    domain::{
        models::MicrosoftSignIn,
        redirect_uri::RedirectUriPolicy,
        resource::McpResources,
        service::{McpAuthProxyService, McpAuthProxyServiceDeps, McpAuthProxyServiceImpl},
    },
    outbound::{
        email_sign_in::AuthServiceEmailCodes,
        fusionauth::FusionAuthOAuthProvider,
        postgres::PostgresAuthStore,
        redis::{RedisClientRegistry, RedisInflightAuth},
        redis_cutover::{RedisCutoverAuthStore, backfill_from_redis},
        sign_in_budgets::RateLimitedSignInBudgets,
    },
};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use secretsmanager_client::LocalOrRemoteSecret;
use std::sync::Arc;
use tool_service::{AuthenticatedToolService, CodeModeSurface};
use webhook_core::mcp::ports::McpEventsAccess;

/// User-scoped code execution.
pub struct PublicCodeMode {
    pub service: Arc<dyn agent_code_mode_core::UserCodeMode>,
}

/// Browser-based MCP clients Macro has vetted, whose users skip the consent
/// screen. Any other `https` client works too, after the user approves it.
const DEFAULT_MCP_ALLOWED_REDIRECT_HOSTS: [&str; 5] = [
    "claude.ai",
    "chatgpt.com",
    "chat.openai.com",
    "cursor.com",
    "www.cursor.com",
];

/// Build public MCP routes using the harness's shared tools and identities.
#[expect(
    clippy::too_many_arguments,
    reason = "each argument is a separate harness resource the router shares; bundling them only moves the list"
)]
pub async fn router(
    config: &Config,
    secrets: &secretsmanager_client::SecretsManager,
    tool_context: agent_tools::ToolServiceContext,
    db: sqlx::PgPool,
    kms: Arc<dyn macro_kms::Kms>,
    jwt_args: JwtValidationArgs,
    background_tasks: tokio_util::task::TaskTracker,
    cancellation: tokio_util::sync::CancellationToken,
    code_mode: Option<PublicCodeMode>,
    microsoft_sign_in: MicrosoftSignIn,
    rollout: crate::anthropic_gateway::brain::BrainRollout,
    models: EventFilterModels,
    redis: redis::Client,
    feature_flags: Option<feature_flags_outbound::FeatureFlagsClient>,
    flag_refresh: feature_flags_core::FlagRefresh,
) -> anyhow::Result<axum::Router> {
    let public_url = service_urls::McpPublicUrl::new()?;
    let events = Arc::new(build_events(
        config,
        kms.clone(),
        models,
        redis,
        feature_flags,
        flag_refresh,
    )?);
    let (auth_proxy, backfill) = build_auth_proxy(
        config,
        secrets,
        &public_url,
        db.clone(),
        kms,
        jwt_args.clone(),
        microsoft_sign_in,
    )
    .await?;
    // Agent teammates' brains authenticate with their own Macro API key; no
    // one else's user key is accepted here.
    let user_api_keys = Arc::new(agent_keys::AgentUserApiKeys::new(
        macro_authorization_outbound::PgUserApiKeyAuthorizer::new(
            macro_authorization_outbound::PgUserApiKeyAuthorizationRepo::new(db.clone()),
        ),
        rollout,
    ));
    let analytics = build_analytics(config, service_urls::PosthogUrl::new()?, db);
    let item_base_url = service_urls::AppServiceUrl::new()?.to_string();
    let static_file_base_url =
        url::Url::parse(service_urls::StaticFileServiceUrl::new()?.as_ref())?;
    let mcp_public_host = public_url
        .parse_url()?
        .host_str()
        .context("public MCP URL has no host")?
        .to_owned();
    let service_host = service_urls::McpServiceUrl::new()?
        .parse_url()?
        .host_str()
        .context("MCP service URL has no host")?
        .to_owned();
    // Built once: the factory runs per request in stateless mode.
    let tools = agent_tools::tools_for(agent_tools::AiHost::Mcp).toolset;
    let code_mode = code_mode.map(|code_mode| {
        Arc::new(CodeModeSurface {
            tools: Arc::new(agent_code_mode_inbound::toolset::user_toolset()),
            service: code_mode.service,
            cognition: tool_context.cognition_tool_context.service.clone(),
        })
    });
    // Create the MCP service with authenticated tool handler
    let mcp_service = StreamableHttpService::new(
        move || {
            let service = AuthenticatedToolService::new(
                tools.clone(),
                tool_context.clone(),
                item_base_url.clone(),
                static_file_base_url.clone(),
                analytics.clone(),
            );
            let service = service.with_events(Arc::clone(&events));
            Ok(match &code_mode {
                Some(code_mode) => service.with_code_mode(code_mode.clone()),
                None => service,
            })
        },
        Arc::new(LocalSessionManager::default()),
        server_config(mcp_public_host, service_host),
    );

    background_tasks.spawn(backfill);
    let cleanup_state = auth_proxy.clone();
    background_tasks.spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            tokio::select! {
                _ = cancellation.cancelled() => break,
                _ = interval.tick() => {
                    if let Err(error) = cleanup_state.cleanup_expired().await {
                        tracing::error!(error = ?error, "MCP OAuth cleanup failed");
                    }
                }
            }
        }
    });
    // OAuth router has its own CORS and bearer middleware; mount outside the
    // browser API layers, with the same tracing layer as the harness API.
    // Serves the ChatGPT Apps Directory domain verification token.
    let openai_domain_verification_token =
        config.openai_domain_verification_token.as_ref().to_string();
    Ok(mcp_auth_proxy::inbound::axum_router::mounted_mcp_router(
        Some(user_api_keys),
        auth_proxy,
        jwt_args,
        mcp_service,
    )
    .route(
        "/.well-known/openai-apps-challenge",
        axum::routing::get(move || async move { openai_domain_verification_token }),
    )
    .layer(
        macro_tower_layers::MacroRequestIdAndTracingLayer::new(std::time::Duration::from_millis(
            200,
        ))
        .into_inner(),
    ))
}

/// The broker, and the one-off copy of its Redis state into Postgres to run
/// in the background.
async fn build_auth_proxy(
    config: &Config,
    secretsmanager_client: &secretsmanager_client::SecretsManager,
    public_url: &service_urls::McpPublicUrl,
    db: sqlx::PgPool,
    kms: Arc<dyn macro_kms::Kms>,
    jwt_args: JwtValidationArgs,
    microsoft_sign_in: MicrosoftSignIn,
) -> anyhow::Result<(
    McpAuthProxyServiceImpl<RedisCutoverAuthStore>,
    impl Future<Output = ()> + Send + 'static,
)> {
    let mcp_public_url = public_url.to_string();
    let mcp_oauth_redirect_uri = format!("{mcp_public_url}/oauth/callback");
    let email_codes = AuthServiceEmailCodes::new(
        &service_urls::AuthServiceUrl::new()?,
        mcp_oauth_redirect_uri.clone(),
    )
    .context("failed to initialize MCP email sign-in")?;

    let fusionauth_api_key = LocalOrRemoteSecret::new_from_secret_manager(
        config.fusionauth_api_key_secret_key.as_ref().to_owned(),
        secretsmanager_client,
    )
    .await
    .context("failed to load FusionAuth API key")?;

    let fusionauth_client_secret = LocalOrRemoteSecret::new_from_secret_manager(
        config.fusionauth_client_secret_key.as_ref().to_owned(),
        secretsmanager_client,
    )
    .await
    .context("failed to load FusionAuth client secret")?;

    let google_client_secret = LocalOrRemoteSecret::new_from_secret_manager(
        config.google_client_secret_key.as_ref().to_owned(),
        secretsmanager_client,
    )
    .await
    .context("failed to load Google client secret")?;

    let fusionauth_public_url = config
        .fusionauth_public_url
        .value()
        .unwrap_or(config.fusionauth_base_url.as_ref())
        .to_owned();
    let fusionauth_client = fusionauth::FusionAuthClient::new(
        fusionauth_api_key.as_ref().to_owned(),
        config.fusionauth_client_id.as_ref().to_owned(),
        fusionauth_client_secret.as_ref().to_owned(),
        config.fusionauth_base_url.as_ref().to_owned(),
        mcp_oauth_redirect_uri,
        config.google_client_id.as_ref().to_owned(),
        google_client_secret.as_ref().to_owned(),
    )
    .with_public_url(fusionauth_public_url);

    let auth_provider = FusionAuthOAuthProvider::new(fusionauth_client)
        .await
        .context("failed to initialize MCP auth provider")?;
    let redis_client = redis::Client::open(config.redis_uri.as_ref().to_owned())
        .context("failed to initialize redis client for MCP auth proxy")?;
    let legacy_clients = Arc::new(RedisClientRegistry::new(redis_client.clone()));
    let sign_in_budgets = RateLimitedSignInBudgets::new(rate_limit_core::RateLimitServiceImpl {
        repo: rate_limit_outbound::redis::RedisRateLimitAdapter {
            redis: redis_client.clone(),
        },
    });
    let macro_api_tokens = macro_api_tokens::SignedMacroApiTokens {
        signer: agent_egress_outbound::macro_mcp::MacroApiTokenSigner::new(
            db.clone(),
            config.macro_api_token_issuer.as_ref(),
            config.macro_api_token_private_secret_key.as_ref(),
        ),
        jwt_args,
    };
    let postgres = PostgresAuthStore::new(db, kms, config.mcp_oauth_kms_key_id.as_ref().parse()?);
    let store = Arc::new(RedisCutoverAuthStore::new(
        postgres.clone(),
        legacy_clients.clone(),
        Arc::new(RedisInflightAuth::new(redis_client)),
    ));
    let backfill = async move {
        // Failure leaves the lazy fallback to copy entries as they are used;
        // the next deploy retries the rest.
        if let Err(error) = backfill_from_redis(&legacy_clients, &postgres).await {
            tracing::error!(error = ?error, "MCP OAuth backfill from Redis failed");
        }
    };

    let redirect_uri_policy = build_redirect_uri_policy(config);
    tracing::info!(
        allowed_https_redirect_hosts = ?redirect_uri_policy.allowed_https_hosts().collect::<Vec<_>>(),
        "initialized MCP OAuth redirect URI policy"
    );

    // The ChatGPT MCP server is its own Worker that the broker signs in for.
    let resources = McpResources::new(
        format!("{mcp_public_url}/mcp"),
        format!("{}/mcp", service_urls::McpChatgptServiceUrl::new()?),
    );
    let auth_proxy = McpAuthProxyServiceImpl::new(McpAuthProxyServiceDeps {
        public_url: mcp_public_url,
        redirect_uri_policy,
        inflight_auth: store.clone(),
        client_registrations: store.clone(),
        refresh_token_bindings: store,
        oauth_provider: Arc::new(auth_provider),
        email_codes: Arc::new(email_codes),
        sign_in_budgets: Arc::new(sign_in_budgets),
        resources,
        macro_api_tokens: Arc::new(macro_api_tokens),
        microsoft_sign_in,
    })?;
    Ok((auth_proxy, backfill))
}

/// What compiling a subscription's words into a filter is admitted and
/// metered by: the subscriber's automation usage.
pub struct EventFilterModels {
    pub admission: Arc<dyn ai_billing_core::AiAdmissionService>,
    pub recorder: Arc<dyn ai_usage_core::UsageRecorder>,
}

/// MCP Events: filters compiled on the router's fast model, subscriptions
/// through the document storage service, event streams through the event
/// stream service, and signing secrets encrypted with the MCP OAuth KMS key,
/// which the document storage service may decrypt, after per-user subscribe
/// and compile allowances kept in Redis.
/// Offered to the users `enable-mcp-events` is on for (flagPig on a local
/// stack, as for the document storage service); off without a flag source.
fn build_events(
    config: &Config,
    kms: Arc<dyn macro_kms::Kms>,
    models: EventFilterModels,
    redis: redis::Client,
    feature_flags: Option<feature_flags_outbound::FeatureFlagsClient>,
    flag_refresh: feature_flags_core::FlagRefresh,
) -> anyhow::Result<events::McpEvents> {
    let rollout: Arc<dyn events::EventsRollout> = match feature_flags {
        Some(flags) => Arc::new(events::Rollout(
            webhook_outbound::FlaggedMcpEvents::new(flags).with_refresh(flag_refresh),
        )),
        None => Arc::new(events::FixedRollout(McpEventsAccess::OFF)),
    };
    let limiter = rate_limit_core::RateLimitServiceImpl {
        repo: rate_limit_outbound::redis::RedisRateLimitAdapter { redis },
    };
    let dss = Arc::new(events::DssEvents::new(
        url::Url::parse(service_urls::DocumentStorageServiceUrl::new()?.as_ref())?,
        url::Url::parse(service_urls::EventStreamServiceUrl::new()?.as_ref())?,
        config.document_storage_service_auth_key.clone(),
    )?);
    Ok(events::McpEvents::new(
        Arc::new(events::ModelFilterCompiler {
            admission: models.admission,
            recorder: models.recorder,
        }),
        dss.clone(),
        dss,
        Arc::new(webhook_outbound::KmsMcpSecretCipher::writer(
            kms,
            config.mcp_oauth_kms_key_id.as_ref().parse()?,
        )),
        Arc::new(events::RateLimited::subscribes(limiter.clone())),
        Arc::new(events::RateLimited::compiles(limiter)),
        rollout,
    ))
}

/// PostHog MCP analytics.
fn build_analytics(
    config: &Config,
    url: service_urls::PosthogUrl,
    db: sqlx::PgPool,
) -> McpAnalytics {
    let client = AnalyticsClient::new(AnalyticsClientConfig {
        posthog: Some(PostHogConfig {
            api_key: config.posthog_api_key.as_ref().to_owned(),
            host: url,
        }),
        ..AnalyticsClientConfig::default()
    });
    McpAnalytics::posthog(
        client,
        entity_access_outbound::PgAccessRepository::new(db),
        config.environment,
    )
}

/// Builds the redirect URI policy the broker enforces at registration and at
/// authorize. The configured host list, or the built-in default, names the
/// `https` hosts trusted without the consent screen.
fn build_redirect_uri_policy(config: &Config) -> RedirectUriPolicy {
    match config.mcp_allowed_redirect_hosts.value() {
        Some(hosts) => RedirectUriPolicy::new(hosts.split(',')),
        None => RedirectUriPolicy::new(DEFAULT_MCP_ALLOWED_REDIRECT_HOSTS),
    }
}

/// Public and typed service origins share this authenticated MCP transport.
fn server_config(public_host: String, service_host: String) -> StreamableHttpServerConfig {
    let mut config = StreamableHttpServerConfig::default().with_allowed_hosts([
        public_host,
        service_host,
        "localhost".into(),
        "127.0.0.1".into(),
        "gateway.macro.com".into(),
        "dev-gateway.macro.com".into(),
    ]);
    config.legacy_session_mode = false;
    config.json_response = true;
    config
}
