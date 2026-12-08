//! Axum router for initiative endpoints.

#[cfg(test)]
mod test;

pub mod activity;
pub mod appearance;
pub mod create;
pub mod delete;
pub mod description;
pub mod get;
pub mod list;
pub mod page;
pub mod update;

use std::str::FromStr;
use std::sync::Arc;

use axum::{
    Json, Router,
    body::Body,
    extract::{FromRef, Path, State},
    http::{Request, StatusCode},
    middleware::{self, Next},
    response::IntoResponse,
    routing::{self},
};
use entity_access_core::ports::EntityAccessService;
use model_error_response::ErrorResponse;
use serde::{Deserialize, Serialize};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};

pub use self::{
    activity::{
        InitiativeActivityRouterState, get_initiative_activity_handler, initiative_activity_router,
    },
    create::create_initiative_handler,
    delete::delete_initiative_handler,
    description::get_initiative_description_handler,
    get::get_initiative_handler,
    list::list_initiatives_handler,
    page::page_initiatives_handler,
    update::update_initiative_handler,
};
use project_core::{
    models::{InitiativeBasic, InitiativeError, InitiativeId},
    ports::InitiativeService,
};

/// Router state for initiative endpoints.
pub struct InitiativeRouterState<S, Eas, Auth> {
    service: Arc<S>,
    entity_access_service: Arc<Eas>,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<S, Eas, Auth> Clone for InitiativeRouterState<S, Eas, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            entity_access_service: self.entity_access_service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<S, Eas, Auth> InitiativeRouterState<S, Eas, Auth>
where
    S: InitiativeService,
    Eas: EntityAccessService,
{
    /// Create router state from shared service references and authorization state.
    pub fn new(
        service: Arc<S>,
        entity_access_service: Arc<Eas>,
        authorization_state: MacroAuthorizationState<Auth>,
    ) -> Self {
        Self {
            service,
            entity_access_service,
            authorization_state,
        }
    }
}

impl<S, Eas, Auth> FromRef<InitiativeRouterState<S, Eas, Auth>> for Arc<Eas> {
    fn from_ref(state: &InitiativeRouterState<S, Eas, Auth>) -> Self {
        state.entity_access_service.clone()
    }
}

impl<S, Eas, Auth> FromRef<InitiativeRouterState<S, Eas, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &InitiativeRouterState<S, Eas, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// Successful mutation with no payload.
#[derive(Debug, Clone, Copy, Serialize, utoipa::ToSchema)]
pub struct GenericSuccessResponse {
    /// Whether the mutation succeeded.
    pub success: bool,
}

/// Path parameters for `{initiative_id}` routes.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Path)]
pub struct InitiativeIdParams {
    /// Initiative identifier.
    pub initiative_id: String,
}

/// Build the initiative router.
///
/// Nested under `/initiatives` by the composition root.
pub fn initiative_router<S, Eas, Auth, T>(state: InitiativeRouterState<S, Eas, Auth>) -> Router<T>
where
    S: InitiativeService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
    T: Send + Sync + 'static,
{
    let initiative_id_routes = Router::new()
        .route(
            "/{initiative_id}",
            routing::get(get::get_initiative_handler_route::<S, Eas, Auth>)
                .patch(update::update_initiative_handler_route::<S, Eas, Auth>)
                .delete(delete::delete_initiative_handler_route::<S, Eas, Auth>),
        )
        .route(
            "/{initiative_id}/appearance",
            routing::put(appearance::set_initiative_appearance_route::<S, Eas, Auth>),
        )
        .route(
            "/{initiative_id}/description",
            routing::get(description::get_initiative_description_handler_route::<S, Eas, Auth>),
        )
        .layer(middleware::from_fn_with_state(
            state.clone(),
            ensure_initiative_exists::<S, Eas, Auth>,
        ));

    Router::new()
        .merge(initiative_id_routes)
        .route(
            "/",
            routing::get(list::list_initiatives_handler_route::<S, Eas, Auth>)
                .post(create::create_initiative_handler_route::<S, Eas, Auth>),
        )
        .route(
            "/page",
            routing::get(page::page_initiatives_handler_route::<S, Eas, Auth>),
        )
        .with_state(state)
}

#[tracing::instrument(skip(state, request, next))]
async fn ensure_initiative_exists<S, Eas, Auth>(
    State(state): State<InitiativeRouterState<S, Eas, Auth>>,
    Path(InitiativeIdParams { initiative_id }): Path<InitiativeIdParams>,
    mut request: Request<Body>,
    next: Next,
) -> impl IntoResponse
where
    S: InitiativeService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let id = match InitiativeId::from_str(&initiative_id) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(ErrorResponse {
                    message: "invalid initiative id".into(),
                }),
            )
                .into_response();
        }
    };

    let basic: InitiativeBasic = match state.service.internal_get_basic(id).await {
        Ok(basic) => basic,
        Err(InitiativeError::NotFound) => {
            return (
                StatusCode::NOT_FOUND,
                Json(ErrorResponse {
                    message: format!("initiative with id \"{initiative_id}\" was not found").into(),
                }),
            )
                .into_response();
        }
        Err(error) => {
            tracing::error!(
                error=?error,
                initiative_id=?initiative_id,
                "unable to check if initiative exists"
            );
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    message: "unknown error occurred".into(),
                }),
            )
                .into_response();
        }
    };

    request.extensions_mut().insert(basic);
    next.run(request).await.into_response()
}

/// HTTP rendering of an initiative domain error.
#[derive(Debug)]
pub struct InitiativeApiError(
    /// The domain failure rendered by this adapter.
    pub InitiativeError,
);

impl From<InitiativeError> for InitiativeApiError {
    fn from(error: InitiativeError) -> Self {
        Self(error)
    }
}

impl std::fmt::Display for InitiativeApiError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, formatter)
    }
}

impl std::error::Error for InitiativeApiError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

impl IntoResponse for InitiativeApiError {
    fn into_response(self) -> axum::response::Response {
        let status_code = match &self.0 {
            InitiativeError::NotFound => StatusCode::NOT_FOUND,
            InitiativeError::Unauthorized => StatusCode::UNAUTHORIZED,
            InitiativeError::Forbidden(_) => StatusCode::FORBIDDEN,
            InitiativeError::BadRequest(_) => StatusCode::BAD_REQUEST,
            InitiativeError::Conflict(_) => StatusCode::CONFLICT,
            InitiativeError::NameTooLong { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            InitiativeError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };

        let message = match &self.0 {
            InitiativeError::Internal(e) => {
                tracing::error!(error=?e, "initiative request failed");
                "internal server error".to_string()
            }
            error => error.to_string(),
        };

        (
            status_code,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response()
    }
}
