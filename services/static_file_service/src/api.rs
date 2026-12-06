pub mod context;
mod event;
pub mod file;
mod health;
pub(crate) mod swagger;

use super::config::Config;
use super::service::dynamodb::client::DynamodbClient;
use super::service::s3::client::S3Client;
use crate::api::context::{AppState, AuthorizationService};
use anyhow::Context;
use axum::Router;
use axum::extract::DefaultBodyLimit;
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_authorization::{
    InternalAuthConfig, MacroAuthJwtValidator, MacroAuthorizationState,
    PgUserApiKeyAuthorizationRepo, PgUserApiKeyAuthorizer,
};
use service_urls::StaticFilePublicUrl;
use macro_tower_layers::MacroRequestIdAndTracingLayer;
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use std::time::Duration;
use tower_http::limit::RequestBodyLimitLayer;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::MacroAuthJwtValidator,
    macro_authorization_outbound::PgUserApiKeyAuthorizationRepo,
    macro_authorization_outbound::PgUserApiKeyAuthorizer,
};

static MAX_REQUEST_SIZE: usize = 4096;

/// Identity assumed for internal service callers that don't forward an acting user.
pub const MACRO_INTERNAL_USER_ID: &str = "macro|INTERNAL@macro.com";

pub async fn setup_and_serve(
    config: Config,
    jwt_validation_args: JwtValidationArgs,
) -> anyhow::Result<()> {
    let aws_config = macro_aws_config::get_macro_aws_config().await;

    let metadata_client = DynamodbClient::new(
        &aws_config,
        config
            .static_file_service_dynamodb_table_name
            .as_ref()
            .to_owned(),
    );

    let sqs_client = aws_sdk_sqs::Client::new(&aws_config);
    let inner_client = macro_aws_config::s3_client().await;
    let storage_client = S3Client::new(
        inner_client,
        config.static_storage_bucket.as_ref().to_owned(),
    );

    // MacroDB only answers who a user API key belongs to (an agent teammate
    // uploading a screenshot); the files stay in DynamoDB and S3.
    let db = PgPoolOptions::new()
        .min_connections(1)
        .max_connections(5)
        .connect(&config.database_url)
        .await
        .context("could not connect to macrodb")?;

    let authorization_state = MacroAuthorizationState::new(Arc::new(AuthorizationService::new(
        MacroAuthJwtValidator::new(jwt_validation_args.clone()),
        InternalAuthConfig {
            api_key: config.internal_api_key.as_ref().to_string(),
            default_user_id: Some(MACRO_INTERNAL_USER_ID.to_string()),
        },
        macro_authorization_core::ports::NoBotAuthorizer,
        PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(db)),
    )));

    let state = AppState {
        metadata_client,
        storage_client: Arc::new(storage_client),
        sqs_client,
        config: Arc::new(config),
        public_url: Arc::new(StaticFilePublicUrl::new()?),
        authorization_state,
    };

    let state_clone = state.clone();
    if !cfg!(feature = "local_auth") {
        tokio::spawn(async move { event::poll::poll_s3_events(state_clone).await });
    }

    let port = state.config.port;
    let environment = state.config.environment;
    let app = app(state, jwt_validation_args);

    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", port))
        .await
        .unwrap();

    tracing::info!(
        "\n💀 static_file_service 💀\nenvironment: {:?}\nport: {}",
        environment,
        port
    );

    axum::serve(listener, app.into_make_service())
        .await
        .context("error starting service")
}

/// Every route the service serves. Authentication is enforced per handler by
/// `MacroAuthorizationExtractor`, which accepts user credentials (JWT) as well
/// as the internal service key. A code-mode credential is refused outside the
/// session scope it signs before any handler runs: this service has no
/// database to look its correlation up in, so it checks the signed claim.
fn app(state: AppState, jwt_validation_args: JwtValidationArgs) -> Router {
    Router::new()
        .nest(
            "/api", // needed for cdn routing
            Router::new().merge(file::router()).merge(health::router()),
        )
        .nest(
            "/internal",
            // Same file router; internal callers authenticate with the internal
            // service key headers instead of a jwt
            file::router(),
        )
        .with_state(state)
        .merge(
            SwaggerUi::new("/api/docs")
                .url("/api/api-doc/openapi.json", swagger::ApiDoc::openapi()),
        )
        .layer(axum::middleware::from_fn_with_state(
            jwt_validation_args,
            agent_correlation_inbound::enforce_signed_scope,
        ))
        .layer(macro_cors::cors_layer())
        .layer(DefaultBodyLimit::disable())
        .layer(RequestBodyLimitLayer::new(MAX_REQUEST_SIZE)) // 1GB
        // Outermost: each request's span adopts the caller's traceparent, so
        // an upload (the agent runtime's, the web's) joins the caller's trace.
        .layer(MacroRequestIdAndTracingLayer::new(Duration::from_millis(200)).into_inner())
}

#[cfg(test)]
mod test;
