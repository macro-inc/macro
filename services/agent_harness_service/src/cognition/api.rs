use crate::cognition::api::context::ApiContext;
use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::post;
use context::GLOBAL_CONTEXT;
use shared_types::version::{ServiceNameState, VersionedApiServiceName, validate_api_version};
use tower::ServiceBuilder;
use tower_http::limit::RequestBodyLimitLayer;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

// Utilities
mod citations;
mod confirmed_actions;
pub mod context;
mod decisions;
mod health;
mod id_mapping;
mod preview;
pub mod stream;
pub(crate) mod swagger;
pub mod utils;

mod attachments;
mod chats;
mod database_query;
pub mod structured_completion;
pub(crate) mod tool_selection;

#[cfg(test)]
mod test;

const GATEWAY_PATH_PREFIX: &str = "/cognition";

/// Build the cognition API on the harness listener, preserving its gateway prefix.
pub fn build_router(state: ApiContext) -> Router {
    if GLOBAL_CONTEXT.set(state.clone()).is_err() {
        panic!("GLOBAL_CONTEXT is set already")
    }
    let routes = api_router(state)
        .merge(health::router())
        .layer(macro_cors::cors_layer())
        .layer(DefaultBodyLimit::disable())
        .layer(RequestBodyLimitLayer::new(1024 * 1024 * 1024))
        .layer(
            ServiceBuilder::new()
                .layer(
                    macro_tower_layers::MacroRequestIdAndTracingLayer::new(
                        std::time::Duration::from_millis(200),
                    )
                    .into_inner(),
                )
                .layer(axum::middleware::from_fn_with_state(
                    ServiceNameState {
                        service_name: VersionedApiServiceName::DocumentCognitionService,
                    },
                    validate_api_version,
                )),
        );
    mount_router(routes)
}

fn mount_router(routes: Router) -> Router {
    Router::new().nest(GATEWAY_PATH_PREFIX, routes).merge(
        SwaggerUi::new("/cognition/docs")
            .url("/cognition/api-doc/openapi.json", prefixed_openapi()),
    )
}

fn prefixed_openapi() -> utoipa::openapi::OpenApi {
    let mut openapi = swagger::ApiDoc::openapi();
    openapi.servers = Some(vec![utoipa::openapi::Server::new(GATEWAY_PATH_PREFIX)]);
    openapi
}

fn api_router(api_context: ApiContext) -> Router {
    let memory_service = api_context.memory_service.clone();
    let usage_service = api_context.usage_service.clone();
    let import_service = api_context.import_service.clone();
    let onboarding_service = api_context.onboarding_service.clone();
    let authorization_state = api_context.authorization_state.clone();

    let image_generation_state =
        image_generation_inbound::axum_router::ImageGenerationRouterState {
            service: std::sync::Arc::new(
                image_generation_core::service::AdmittedImageGenerationService::new(
                    api_context
                        .tool_service_context
                        .image_generation_tool_context
                        .service
                        .clone(),
                    api_context.ai_admission.clone(),
                ),
            ),
            authorization_state: authorization_state.clone(),
            non_user_owners: api_context.non_user_owners,
        };

    let web_state = web_search_inbound::axum_router::WebRouterState::new(
        std::sync::Arc::new(web_search_core::service::WebSearchService::new(
            api_context.tool_service_context.web_search_provider.clone(),
            api_context.ai_admission.clone(),
            api_context.tool_service_context.recorder.clone(),
        )),
        api_context.web_rate_limiter.clone(),
        authorization_state.clone(),
    );
    let translation_state = message_translation_inbound::axum_router::TranslationRouterState::new(
        api_context.translation_service.clone(),
        api_context.web_rate_limiter.clone(),
        authorization_state.clone(),
    );

    let activity_state = activity_inbound::axum_router::ActivityRouterState::new(
        api_context.tool_service_context.activity_service.clone(),
        authorization_state.clone(),
    );

    let skill_state = skills_inbound::axum_router::SkillRouterState::new(
        api_context
            .tool_service_context
            .skill_tool_context
            .service
            .clone(),
        authorization_state.clone(),
    );

    let internal_router = Router::new()
        .nest("/chats", chats::router(api_context.clone()))
        .nest("/stream", stream::router())
        .route(
            "/structured-completion",
            post(structured_completion::structured_completion),
        )
        .route("/decisions", decisions::route())
        .route("/decisions/batch", decisions::batch_route())
        .route(
            "/email/send-confirmed",
            post(confirmed_actions::send_confirmed_email),
        )
        .route(
            "/calendar/events/create-confirmed",
            post(confirmed_actions::create_confirmed_calendar_event),
        )
        .route(
            "/database-query",
            post(database_query::generate_database_query),
        )
        .nest("/attachments", attachments::router())
        .nest("/citations", citations::router())
        .nest("/preview", preview::router())
        .nest("/id_mapping", id_mapping::router())
        .merge(memory_inbound::axum_router::memory_router(
            memory_inbound::axum_router::MemoryRouterState {
                service: memory_service,
                authorization_state: authorization_state.clone(),
            },
        ))
        .merge(import_inbound::axum_router::import_router(
            import_inbound::axum_router::ImportRouterState {
                service: import_service,
                authorization_state: authorization_state.clone(),
            },
        ))
        .merge(onboarding_inbound::axum_router::onboarding_router(
            onboarding_inbound::axum_router::OnboardingRouterState {
                service: onboarding_service,
                authorization_state: authorization_state.clone(),
            },
        ))
        .merge(ai_usage_inbound::ai_usage_router(
            ai_usage_inbound::AiUsageRouterState {
                service: usage_service,
                authorization_state: authorization_state.clone(),
            },
        ))
        .merge(
            image_generation_inbound::axum_router::image_generation_router(image_generation_state),
        )
        .merge(web_search_inbound::axum_router::web_router(web_state))
        .merge(message_translation_inbound::axum_router::translation_router(translation_state))
        .merge(activity_inbound::axum_router::activity_router(
            activity_state,
        ))
        .merge(skills_inbound::axum_router::skills_router(skill_state))
        .merge(connectors_inbound::axum_router::connectors_router(
            api_context.connectors_state.clone(),
        ))
        // An agent teammate's owner connects its apps for it.
        .merge(connectors_inbound::managed::managed_connectors_router(
            api_context.connectors_state.clone(),
        ))
        .with_state(api_context.clone());

    // Authorization servers, the connector service and Pipedream call these
    // themselves, at paths registered with them, so they sit outside the
    // authenticated router. Pipedream's webhook is guarded by the secret
    // baked into the configured `webhook_uri`; unset, it is not mounted.
    let app = Router::new()
        .nest("/{version}", internal_router.clone())
        .merge(internal_router)
        .merge(connectors_inbound::callbacks::callbacks_router(
            api_context.callbacks_state.clone(),
        ))
        .merge(granola_sync_inbound::webhook_router(
            api_context.granola_sync.clone(),
        ));

    // The connector reads Macro's client keys here (its `jwks_uri`): public
    // keys only, 404 when none are configured to publish.
    let app = app.merge(connectors_inbound::client_jwks::client_jwks_router(
        api_context.client_jwks.clone(),
    ));

    // The connector pushes its grant events here (RFC 8935); each is a JWS
    // checked against the keys it publishes at its /jwks.json.
    let app = match api_context.connector_events.clone() {
        Some(events) => {
            app.merge(connectors_inbound::connector_events::connector_events_router(events))
        }
        None => app,
    };

    match api_context.config.pipedream_webhook_secret.value() {
        Some(secret) => app.merge(connectors_inbound::callbacks::pipedream_webhook_router(
            secret.to_owned(),
        )),
        None => app,
    }
}
