use crate::{
    constants::DEFAULT_TIMEOUT_THRESHOLD,
    context::{ApiContext, AppState, AuthorizationService},
};
use anyhow::Result;
use axum::{
    Json as JsonResponse, Router,
    extract::{FromRef, Path, Query, State},
    http::StatusCode,
    response::ErrorResponse,
    routing::get,
};
use entity_kind::Entity;
use utoipa::ToSchema;
use {
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
};

pub fn router<S>() -> Router<S>
where
    ApiContext: FromRef<S>,
    MacroAuthorizationState<AuthorizationService>: FromRef<S>,
    S: Send + Sync + Clone + 'static,
{
    Router::new().route("/{entity_type}/{entity_id}", get(get_entity_handler))
}

#[derive(serde::Deserialize, Debug, ToSchema)]
pub struct QueryParams {
    /// the threshold in seconds to consider a user active
    pub timeout_threshold: Option<u64>,
}

#[utoipa::path(
        get,
        path = "/track/{entity_type}/{entity_id}",
        security(("internal-api-key" = [])),
        params(
            ("entity_type" = String, Path, description = "the type of the entity to send the msssage to e.g. \"user\" | \"channel\" | \"document\" etc..."),
            ("entity_id" = String, Path, description = "the id of the entity to send the message to"),
        ),
        responses(
            (status = 200, body=Vec<String>),
            (status = 401, body=String),
            (status = 500, body=String),
        )
    )]
#[tracing::instrument(skip(_internal_authorization, ctx))]
#[axum::debug_handler(state = AppState)]
pub async fn get_entity_handler(
    _internal_authorization: MacroAuthorizationExtractor<AuthorizationService, InternalOnly>,
    State(ctx): State<ApiContext>,
    Path(entity): Path<Entity<'static>>,
    Query(query_params): Query<QueryParams>,
) -> Result<JsonResponse<Vec<String>>, ErrorResponse> {
    let entities = ctx
        .connection_manager
        .get_entries_by_entity(&entity)
        .await
        .map_err(|_| {
            ErrorResponse::from((
                StatusCode::INTERNAL_SERVER_ERROR,
                "unable to get entries by entity",
            ))
        })?;

    let timeout_threshold = query_params
        .timeout_threshold
        .unwrap_or(DEFAULT_TIMEOUT_THRESHOLD);

    let users: Vec<String> = entities
        .into_iter()
        .filter_map(|c| {
            if c.is_active_in_threshold(Some(timeout_threshold)) {
                Some(c.user_id)
            } else {
                None
            }
        })
        .collect();

    Ok(JsonResponse(users))
}
