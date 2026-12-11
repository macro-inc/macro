use crate::api::context::ApiContext;
use anyhow::Context;
use axum::Router;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;
use {
    ::unfurl_core::ports::UnfurlFetcher, ::unfurl_core::service::UnfurlServiceImpl,
    ::unfurl_inbound::axum_router::UnfurlRouterState,
};

pub mod context;
mod health;
mod proxy;
pub(crate) mod swagger;
mod unfurl;

pub async fn setup_and_serve<F>(
    state: ApiContext,
    unfurl_state: UnfurlRouterState<UnfurlServiceImpl<F>>,
    port: usize,
) -> anyhow::Result<()>
where
    F: UnfurlFetcher,
    anyhow::Error: From<F::Err>,
{
    let cors = macro_cors::cors_layer();

    let env = state.environment;
    let app = app_router(state, unfurl_state)
        .layer(cors)
        .merge(SwaggerUi::new("/docs").url("/api-doc/openapi.json", swagger::ApiDoc::openapi()))
        .merge(
            SwaggerUi::new("/unfurl/docs")
                .url("/unfurl/api-doc/openapi.json", swagger::ApiDoc::openapi()),
        );

    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", port))
        .await
        .unwrap();

    tracing::info!(
        "\n📜 unfurl_service 📜\nenvironment {:?}\nport: {}",
        &env,
        &port
    );

    axum::serve(listener, app.into_make_service())
        .await
        .context("error starting service")
}

fn api_router<F>(
    state: &ApiContext,
    unfurl_state: UnfurlRouterState<UnfurlServiceImpl<F>>,
) -> Router<ApiContext>
where
    F: UnfurlFetcher,
    anyhow::Error: From<F::Err>,
{
    Router::new()
        .nest(
            "/unfurl",
            unfurl::router(
                state.authorization_state.clone(),
                state.jwt_validation_args.clone(),
                unfurl_state,
            ),
        )
        .nest("/proxy", proxy::router(state.authorization_state.clone()))
}

fn app_router<F>(state: ApiContext, unfurl_state: UnfurlRouterState<UnfurlServiceImpl<F>>) -> Router
where
    F: UnfurlFetcher,
    anyhow::Error: From<F::Err>,
{
    let inner = api_router(&state, unfurl_state)
        .with_state(state)
        .merge(health::router());
    Router::new().merge(inner.clone()).nest("/unfurl", inner)
}

#[cfg(test)]
mod test;
