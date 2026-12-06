#![recursion_limit = "256"]
mod api;
mod config;
mod http_safety;
mod unfurl;
use anyhow::Context;
use config::Config;
use macro_entrypoint::MacroEntrypoint;
use {
    ::unfurl_core::service::UnfurlServiceImpl, ::unfurl_inbound::axum_router::UnfurlRouterState,
    ::unfurl_outbound::ReqwestUnfurlFetcher,
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    MacroEntrypoint::default().init();

    // Parse our configuration from the environment.
    let config = Config::from_env().context("expected to be able to generate config")?;

    tracing::trace!("initialized config");

    // The shared client serves the legacy bulk-unfurl and proxy routes.
    // Redirects are handled manually so every hop can be checked, while the
    // custom resolver rejects DNS rebinding at connection time.
    let http_client = http_safety::SsrfSafeHttpClient::new()
        .context("failed to build shared safe http client")?;

    let state = api::context::ApiContext {
        environment: config.environment,
        http_client,
    };

    // ReqwestUnfurlFetcher owns its own client with redirects disabled to
    // close the SSRF redirect-bypass: a 302 → internal IP must not be
    // followed past the assert_not_internal preflight on the original URL.
    let unfurl_fetcher =
        ReqwestUnfurlFetcher::new().context("failed to build unfurl http client")?;
    let unfurl_state = UnfurlRouterState::new(UnfurlServiceImpl::new(unfurl_fetcher));

    api::setup_and_serve(state, unfurl_state, config.port).await?;
    Ok(())
}
