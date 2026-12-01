//! The OpenBao team-vault provisioner: an internal HTTP service that creates
//! a team's Passwords vault on the document storage service's request. It
//! is the only holder of the provisioner identity; see `crates/vault_provisioning`.
use axum::{Router, routing::get};
use macro_authorization::{
    InternalAuthConfig, MacroAuthorizationServiceImpl, MacroAuthorizationState, NoBotAuthorizer,
    NoUserApiKeyAuthorizer, NoopMacroAuthJwtValidator,
};
use macro_entrypoint::{MacroEntrypoint, shutdown_signal};
use macro_env::Environment;
use macro_service_urls::OpenBaoServiceUrl;
use macro_tower_layers::MacroRequestIdAndTracingLayer;
use openbao_jwt_signer::{KmsJwtSigner, KmsKeyId};
use std::{sync::Arc, time::Duration};
use tower::ServiceBuilder;
use vault_provisioning::{
    domain::{service::TeamVaultProvisioner, spec::TeamVaultSpec},
    inbound::axum_router::{VaultRouterState, vault_router},
    outbound::{clock::SystemClock, openbao::OpenBaoVaultAdmin},
};

mod config;

#[tokio::main]
async fn main() -> Result<(), rootcause::Report> {
    let entrypoint = MacroEntrypoint::default().init();
    let result = run().await;
    entrypoint.shutdown();
    result
}

async fn run() -> Result<(), rootcause::Report> {
    let config = macro_config::ConfigLoader::load::<config::Config>()?;
    let spec = TeamVaultSpec::embedded()?;

    // LocalStack's key id changes every run, so local stacks name it by alias.
    let key = KmsKeyId::parse(
        config.openbao_provisioner_kms_key_id.as_ref(),
        matches!(config.environment, Environment::Local),
    )?;
    let aws_config = macro_aws_config::get_macro_aws_config().await;
    let signer = KmsJwtSigner::new(aws_sdk_kms::Client::new(&aws_config), key);
    let admin = OpenBaoVaultAdmin::new(
        OpenBaoServiceUrl::new()?.as_ref(),
        config.openbao_provisioner_jwt_issuer.to_string(),
        Arc::new(signer),
    )?;
    let provisioner = TeamVaultProvisioner::new(admin, SystemClock, spec);

    // Internal callers only: user, bot, and API-key credentials are refused.
    let authorization = MacroAuthorizationServiceImpl::new(
        NoopMacroAuthJwtValidator,
        InternalAuthConfig {
            api_key: config.openbao_provisioner_auth_key.to_string(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    let api = vault_router(VaultRouterState::new(
        Arc::new(provisioner),
        MacroAuthorizationState::new(Arc::new(authorization)),
    ))
    .layer(
        ServiceBuilder::new()
            .layer(MacroRequestIdAndTracingLayer::new(Duration::from_millis(200)).into_inner()),
    );
    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .merge(api);

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", config.port)).await?;
    tracing::info!(port = config.port, "openbao provisioner listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}
