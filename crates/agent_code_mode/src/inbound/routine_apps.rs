//! A routine code step's routes to the apps its routine declares. The
//! credential is the authority: a code step's token is signed for its
//! routine, and a dry run's for the `dry_run` scope.
use crate::domain::{
    connected_apps::{
        CallConnectedTool, ConnectedApp, ConnectedTool, ConnectedToolResult,
        routine::{RoutineAppService, RoutineCaller},
    },
    reviews::decode,
};
use crate::inbound::axum_router::CodeExecutionApiError;
use agent_correlation::scope::SessionScope;
use axum::{
    Json, Router,
    body::Bytes,
    extract::{FromRef, Path, State},
    routing::{get, post},
};
use macro_authorization::{
    MacroAuthorizationExtractor, MacroAuthorizationService, MacroAuthorizationState,
    MacroUserAuthentication, UserOnly,
};
use macro_uuid::Uuid;

/// Dependencies for a code step's app routes.
pub struct RoutineAppRouterState<Auth> {
    service: RoutineAppService,
    authorization: MacroAuthorizationState<Auth>,
}

impl<Auth> RoutineAppRouterState<Auth> {
    /// Bind the service and the authorization boundary.
    pub fn new(service: RoutineAppService, authorization: MacroAuthorizationState<Auth>) -> Self {
        Self {
            service,
            authorization,
        }
    }
}

impl<Auth> Clone for RoutineAppRouterState<Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            authorization: self.authorization.clone(),
        }
    }
}

impl<Auth> FromRef<RoutineAppRouterState<Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &RoutineAppRouterState<Auth>) -> Self {
        state.authorization.clone()
    }
}

/// Mount at the harness's root.
pub fn routine_app_router<Auth>(state: RoutineAppRouterState<Auth>) -> Router
where
    Auth: MacroAuthorizationService,
{
    Router::new()
        .route(
            "/routines/{routine_id}/connected-apps",
            get(list_routine_connected_apps::<Auth>),
        )
        .route(
            "/routines/{routine_id}/connected-apps/{key}/tools",
            get(list_routine_app_tools::<Auth>),
        )
        .route(
            "/routines/{routine_id}/connected-apps/{key}/calls",
            post(call_routine_app_tool::<Auth>),
        )
        .with_state(state)
}

/// What the request's signed credential says: its user, the routine it is
/// signed for, and whether it is a dry run's (the scope `propagate` read).
fn caller(user: &MacroUserAuthentication) -> RoutineCaller<'_> {
    RoutineCaller {
        user: &user.macro_user_id,
        signed_routine: user.routine_id,
        dry_run: agent_correlation::context::current_scope() == Some(SessionScope::DryRun),
    }
}

#[utoipa::path(get, path = "/routines/{routine_id}/connected-apps", tag = "routines", operation_id = "list_routine_connected_apps",
    params(("routine_id" = Uuid, Path, description = "The routine whose code step is running")),
    responses((status = 200, body = Vec<ConnectedApp>), (status = 403), (status = 404)))]
/// List the apps the routine declares that its owner has connected. Only the
/// routine's own code step, while it runs or in a dry run, may ask.
pub async fn list_routine_connected_apps<Auth: MacroAuthorizationService>(
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    State(state): State<RoutineAppRouterState<Auth>>,
    Path(routine): Path<Uuid>,
) -> Result<Json<Vec<ConnectedApp>>, CodeExecutionApiError> {
    state
        .service
        .apps(caller(&user.authorization), routine)
        .await
        .map(Json)
        .map_err(CodeExecutionApiError)
}

#[utoipa::path(get, path = "/routines/{routine_id}/connected-apps/{key}/tools", tag = "routines", operation_id = "list_routine_app_tools",
    params(("routine_id" = Uuid, Path), ("key" = String, Path, description = "The app's slug")),
    responses((status = 200, body = Vec<ConnectedTool>), (status = 403), (status = 404)))]
/// List the tools one of the routine's apps serves.
pub async fn list_routine_app_tools<Auth: MacroAuthorizationService>(
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    State(state): State<RoutineAppRouterState<Auth>>,
    Path((routine, key)): Path<(Uuid, String)>,
) -> Result<Json<Vec<ConnectedTool>>, CodeExecutionApiError> {
    state
        .service
        .tools(caller(&user.authorization), routine, &key)
        .await
        .map(Json)
        .map_err(CodeExecutionApiError)
}

#[utoipa::path(post, path = "/routines/{routine_id}/connected-apps/{key}/calls", tag = "routines", operation_id = "call_routine_app_tool",
    params(("routine_id" = Uuid, Path), ("key" = String, Path, description = "The app's slug")),
    request_body = CallConnectedTool,
    responses((status = 200, body = ConnectedToolResult), (status = 400), (status = 403), (status = 404)))]
/// Call one tool of one of the routine's apps, in its owner's account.
pub async fn call_routine_app_tool<Auth: MacroAuthorizationService>(
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    State(state): State<RoutineAppRouterState<Auth>>,
    Path((routine, key)): Path<(Uuid, String)>,
    body: Bytes,
) -> Result<Json<ConnectedToolResult>, CodeExecutionApiError> {
    let call: CallConnectedTool = decode(&body).map_err(CodeExecutionApiError)?;
    state
        .service
        .call(caller(&user.authorization), routine, &key, call)
        .await
        .map(Json)
        .map_err(CodeExecutionApiError)
}
