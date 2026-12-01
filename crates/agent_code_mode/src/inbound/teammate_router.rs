//! `/teammates/me/connected-apps`: an agent teammate's own connected apps,
//! for its scripts, which call with the teammate's own key.
use crate::domain::CodeModeError;
use crate::domain::connected_apps::{
    CallConnectedTool, ConnectedApp, ConnectedAppKind, ConnectedAppRef, ConnectedTool,
    ConnectedToolResult, ConnectedToolSearch,
};
use crate::domain::reviews::decode;
use crate::domain::teammate_apps::{SetStdioServer, StdioCatalog, StdioServer, TeammateAppService};
use crate::inbound::axum_router::{CodeExecutionApiError, ConnectedToolQuery};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{FromRef, Path, Query, State},
    http::StatusCode,
    routing::{get, post, put},
};
use macro_authorization::{
    AccountHolderOrInternal, MacroAuthorizationExtractor, MacroAuthorizationService,
    MacroAuthorizationState, UserOrInternalAuthorization, is_program_run,
};

/// A teammate route's failure, worded for these routes; the rest map as
/// the execution routes' do.
pub struct TeammateApiError(CodeModeError);

impl IntoResponse for TeammateApiError {
    fn into_response(self) -> Response {
        match self.0 {
            CodeModeError::NotFound => (StatusCode::NOT_FOUND, "not found").into_response(),
            CodeModeError::Unavailable | CodeModeError::Storage(_) => {
                tracing::error!(error = ?self.0, "a teammate route failed");
                (StatusCode::SERVICE_UNAVAILABLE, "try again later").into_response()
            }
            error => CodeExecutionApiError(error).into_response(),
        }
    }
}

/// The person on an owner's route: never an account manager's or a scoped
/// run's credential (the policy refuses those), nor any program's request.
fn person<'a>(
    authorization: &'a UserOrInternalAuthorization,
    headers: &HeaderMap,
) -> Result<&'a macro_user_id::user_id::MacroUserIdStr<'static>, TeammateApiError> {
    if is_program_run(authorization.user.attribution(), headers) {
        return Err(TeammateApiError(CodeModeError::Forbidden));
    }
    Ok(&authorization.user.macro_user_id)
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
        .route(
            "/teammates/me/stdio-servers",
            get(list_own_stdio_servers::<Auth>).put(report_own_stdio_servers::<Auth>),
        )
        .route(
            "/teammates/{account}/stdio-servers",
            get(list_teammate_stdio_servers::<Auth>),
        )
        .route(
            "/teammates/{account}/stdio-servers/{name}",
            put(set_teammate_stdio_server::<Auth>),
        )
        .with_state(state)
}

#[utoipa::path(get, path = "/teammates/me/connected-apps", tag = "teammates", operation_id = "list_own_connected_apps",
    responses((status = 200, body = Vec<ConnectedApp>), (status = 401), (status = 403)))]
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
    responses((status = 200, body = ConnectedToolSearch), (status = 401), (status = 403)))]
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
    responses((status = 200, body = Vec<ConnectedTool>), (status = 401), (status = 403), (status = 404)))]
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
    responses((status = 200, body = ConnectedToolResult), (status = 400), (status = 401), (status = 403), (status = 404), (status = 429), (status = 502)))]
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

#[utoipa::path(get, path = "/teammates/me/stdio-servers", tag = "teammates", operation_id = "list_own_stdio_servers",
    responses((status = 200, body = Vec<StdioServer>), (status = 401), (status = 403)))]
/// The local stdio servers the calling teammate's image can run, and which
/// its owner turned on.
pub async fn list_own_stdio_servers<Auth: MacroAuthorizationService>(
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    State(state): State<TeammateAppsRouterState<Auth>>,
) -> Result<Json<Vec<StdioServer>>, TeammateApiError> {
    state
        .apps
        .own_stdio_servers(&caller.authorization.user.macro_user_id)
        .await
        .map(Json)
        .map_err(TeammateApiError)
}

#[utoipa::path(put, path = "/teammates/me/stdio-servers", tag = "teammates", operation_id = "report_own_stdio_servers",
    request_body = StdioCatalog,
    responses((status = 200, body = Vec<StdioServer>), (status = 400), (status = 401), (status = 403)))]
/// Report the calling teammate's image catalog of local stdio servers.
pub async fn report_own_stdio_servers<Auth: MacroAuthorizationService>(
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    State(state): State<TeammateAppsRouterState<Auth>>,
    body: Bytes,
) -> Result<Json<Vec<StdioServer>>, TeammateApiError> {
    let catalog: StdioCatalog = decode(&body).map_err(TeammateApiError)?;
    state
        .apps
        .report_stdio_catalog(&caller.authorization.user.macro_user_id, catalog)
        .await
        .map(Json)
        .map_err(TeammateApiError)
}

#[utoipa::path(get, path = "/teammates/{account}/stdio-servers", tag = "teammates", operation_id = "list_teammate_stdio_servers",
    params(("account" = String, Path, description = "The teammate's Macro user id")),
    responses((status = 200, body = Vec<StdioServer>), (status = 401), (status = 403), (status = 404)))]
/// An owned teammate's local stdio servers, for its owner.
pub async fn list_teammate_stdio_servers<Auth: MacroAuthorizationService>(
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    State(state): State<TeammateAppsRouterState<Auth>>,
    Path(account): Path<String>,
) -> Result<Json<Vec<StdioServer>>, TeammateApiError> {
    state
        .apps
        .teammate_stdio_servers(person(&caller.authorization, &headers)?, &account)
        .await
        .map(Json)
        .map_err(TeammateApiError)
}

#[utoipa::path(put, path = "/teammates/{account}/stdio-servers/{name}", tag = "teammates", operation_id = "set_teammate_stdio_server",
    params(("account" = String, Path, description = "The teammate's Macro user id"), ("name" = String, Path, description = "The server's name in the image's catalog")),
    request_body = SetStdioServer,
    responses((status = 204), (status = 400), (status = 401), (status = 403), (status = 404)))]
/// Turn an owned teammate's local stdio server on or off.
pub async fn set_teammate_stdio_server<Auth: MacroAuthorizationService>(
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    State(state): State<TeammateAppsRouterState<Auth>>,
    Path((account, name)): Path<(String, String)>,
    body: Bytes,
) -> Result<StatusCode, TeammateApiError> {
    let set: SetStdioServer = decode(&body).map_err(TeammateApiError)?;
    state
        .apps
        .set_teammate_stdio_server(
            person(&caller.authorization, &headers)?,
            &account,
            &name,
            set,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(TeammateApiError)
}
