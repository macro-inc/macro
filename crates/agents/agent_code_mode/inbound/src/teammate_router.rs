//! `/teammates/me/connected-apps`: an agent teammate's own connected apps,
//! for its scripts, which call with the teammate's own key.
use crate::axum_router::ConnectedToolQuery;
use agent_code_mode_core::CodeModeError;
use agent_code_mode_core::connected_apps::{
    CallConnectedTool, ConnectedApp, ConnectedAppKind, ConnectedAppRef, ConnectedTool,
    ConnectedToolResult, ConnectedToolSearch,
};
use agent_code_mode_core::reviews::decode;
use agent_code_mode_core::teammate_apps::TeammateAppService;
use axum::response::{IntoResponse, Response};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{FromRef, Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use model_error_response::ErrorResponse;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::AccountHolderOrInternal,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
};

/// A teammate route's failure, answered as an [`ErrorResponse`].
pub struct TeammateApiError(CodeModeError);

impl IntoResponse for TeammateApiError {
    fn into_response(self) -> Response {
        let retry_after = match &self.0 {
            CodeModeError::ConnectedAppRateLimited { retry_after } => Some(
                retry_after
                    .map_or(1, |wait| {
                        wait.as_secs() + u64::from(wait.subsec_nanos() > 0)
                    })
                    .max(1),
            ),
            _ => None,
        };
        let (status, message) = match self.0 {
            CodeModeError::Forbidden => (StatusCode::FORBIDDEN, "forbidden".to_owned()),
            CodeModeError::NotFound => (StatusCode::NOT_FOUND, "not found".to_owned()),
            CodeModeError::Invalid(message) => (StatusCode::BAD_REQUEST, message),
            error @ CodeModeError::ConnectedAppUnreachable => {
                (StatusCode::BAD_GATEWAY, error.to_string())
            }
            error @ CodeModeError::ConnectedAppRateLimited { .. } => {
                (StatusCode::TOO_MANY_REQUESTS, error.to_string())
            }
            error @ CodeModeError::TeammateAppsUnavailable => {
                (StatusCode::SERVICE_UNAVAILABLE, error.to_string())
            }
            error => {
                tracing::error!(error = ?error, "a teammate route failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "the teammate route failed".to_owned(),
                )
            }
        };
        let body = Json(ErrorResponse {
            message: message.into(),
        });
        match retry_after {
            Some(seconds) => (
                status,
                [(axum::http::header::RETRY_AFTER, seconds.to_string())],
                body,
            )
                .into_response(),
            None => (status, body).into_response(),
        }
    }
}

/// What the teammate routes need.
pub struct TeammateAppsRouterState<Auth> {
    apps: TeammateAppService,
    authorization: MacroAuthorizationState<Auth>,
}

impl<Auth> TeammateAppsRouterState<Auth> {
    /// Bind the service and the authorization boundary.
    pub fn new(apps: TeammateAppService, authorization: MacroAuthorizationState<Auth>) -> Self {
        Self {
            apps,
            authorization,
        }
    }
}

impl<Auth> Clone for TeammateAppsRouterState<Auth> {
    fn clone(&self) -> Self {
        Self {
            apps: self.apps.clone(),
            authorization: self.authorization.clone(),
        }
    }
}

impl<Auth> FromRef<TeammateAppsRouterState<Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &TeammateAppsRouterState<Auth>) -> Self {
        state.authorization.clone()
    }
}

/// The `/teammates` routes, mounted at the service root.
pub fn teammate_apps_router<Auth>(state: TeammateAppsRouterState<Auth>) -> Router
where
    Auth: MacroAuthorizationService,
{
    Router::new()
        .route(
            "/teammates/me/connected-apps",
            get(list_own_connected_apps::<Auth>),
        )
        .route(
            "/teammates/me/connected-apps/tools",
            get(search_own_connected_app_tools::<Auth>),
        )
        .route(
            "/teammates/me/connected-apps/{kind}/{key}/tools",
            get(list_own_connected_app_tools::<Auth>),
        )
        .route(
            "/teammates/me/connected-apps/{kind}/{key}/calls",
            post(call_own_connected_app_tool::<Auth>),
        )
        .with_state(state)
}

#[utoipa::path(get, path = "/teammates/me/connected-apps", tag = "teammates", operation_id = "list_own_connected_apps",
    responses((status = 200, body = Vec<ConnectedApp>), (status = 401), (status = 403, body = ErrorResponse), (status = 503, body = ErrorResponse)))]
/// The connected apps and custom MCP servers the calling teammate has.
pub async fn list_own_connected_apps<Auth: MacroAuthorizationService>(
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    State(state): State<TeammateAppsRouterState<Auth>>,
) -> Result<Json<Vec<ConnectedApp>>, TeammateApiError> {
    state
        .apps
        .apps(&caller.authorization.user.macro_user_id)
        .await
        .map(Json)
        .map_err(TeammateApiError)
}

#[utoipa::path(get, path = "/teammates/me/connected-apps/tools", tag = "teammates", operation_id = "search_own_connected_app_tools",
    params(ConnectedToolQuery),
    responses((status = 200, body = ConnectedToolSearch), (status = 401), (status = 403, body = ErrorResponse), (status = 503, body = ErrorResponse)))]
/// Find tools across the calling teammate's connected apps by keywords.
pub async fn search_own_connected_app_tools<Auth: MacroAuthorizationService>(
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    State(state): State<TeammateAppsRouterState<Auth>>,
    Query(query): Query<ConnectedToolQuery>,
) -> Result<Json<ConnectedToolSearch>, TeammateApiError> {
    state
        .apps
        .search_tools(&caller.authorization.user.macro_user_id, &query.query)
        .await
        .map(Json)
        .map_err(TeammateApiError)
}

#[utoipa::path(get, path = "/teammates/me/connected-apps/{kind}/{key}/tools", tag = "teammates", operation_id = "list_own_connected_app_tools",
    params(("kind" = ConnectedAppKind, Path), ("key" = String, Path, description = "The app's slug or custom server key")),
    responses((status = 200, body = Vec<ConnectedTool>), (status = 401), (status = 403, body = ErrorResponse), (status = 404, body = ErrorResponse), (status = 503, body = ErrorResponse)))]
/// The tools one of the calling teammate's connected apps serves.
pub async fn list_own_connected_app_tools<Auth: MacroAuthorizationService>(
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    State(state): State<TeammateAppsRouterState<Auth>>,
    Path((kind, key)): Path<(ConnectedAppKind, String)>,
) -> Result<Json<Vec<ConnectedTool>>, TeammateApiError> {
    state
        .apps
        .tools(
            &caller.authorization.user.macro_user_id,
            ConnectedAppRef { kind, key },
        )
        .await
        .map(Json)
        .map_err(TeammateApiError)
}

#[utoipa::path(post, path = "/teammates/me/connected-apps/{kind}/{key}/calls", tag = "teammates", operation_id = "call_own_connected_app_tool",
    params(("kind" = ConnectedAppKind, Path), ("key" = String, Path, description = "The app's slug or custom server key")),
    request_body = CallConnectedTool,
    responses((status = 200, body = ConnectedToolResult), (status = 400, body = ErrorResponse), (status = 401), (status = 403, body = ErrorResponse), (status = 404, body = ErrorResponse), (status = 429, body = ErrorResponse), (status = 502, body = ErrorResponse), (status = 503, body = ErrorResponse)))]
/// Call one tool of the calling teammate's connected app, as the teammate.
pub async fn call_own_connected_app_tool<Auth: MacroAuthorizationService>(
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    State(state): State<TeammateAppsRouterState<Auth>>,
    Path((kind, key)): Path<(ConnectedAppKind, String)>,
    body: Bytes,
) -> Result<Json<ConnectedToolResult>, TeammateApiError> {
    let call: CallConnectedTool = decode(&body).map_err(TeammateApiError)?;
    state
        .apps
        .call(
            &caller.authorization.user.macro_user_id,
            ConnectedAppRef { kind, key },
            call,
        )
        .await
        .map(Json)
        .map_err(TeammateApiError)
}
