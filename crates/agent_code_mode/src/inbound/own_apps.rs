//! A person's own connected apps, outside any session: for the person in
//! Macro, and for an artifact's page acting as its viewer. Refusals carry a
//! typed `code`, so Macro's frame can ask the person to connect an app or to
//! confirm a write.
use crate::domain::{
    CodeModeError,
    connected_apps::{
        CallConnectedTool, ConnectedApp, ConnectedTool, ConnectedToolResult,
        own::{OwnAppCaller, OwnAppCredential, OwnAppService, OwnAppUse},
    },
    reviews::decode,
};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{FromRef, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use macro_authorization::{
    MacroAuthorizationExtractor, MacroAuthorizationService, MacroAuthorizationState,
    MacroUserAuthentication, UserOnly, is_program_run,
};
use serde::Serialize;
use utoipa::ToSchema;

/// Dependencies for the own-app routes.
pub struct OwnAppRouterState<Auth> {
    service: OwnAppService,
    authorization: MacroAuthorizationState<Auth>,
}

impl<Auth> OwnAppRouterState<Auth> {
    /// Bind the service and the authorization boundary.
    pub fn new(service: OwnAppService, authorization: MacroAuthorizationState<Auth>) -> Self {
        Self {
            service,
            authorization,
        }
    }
}

impl<Auth> Clone for OwnAppRouterState<Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            authorization: self.authorization.clone(),
        }
    }
}

impl<Auth> FromRef<OwnAppRouterState<Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &OwnAppRouterState<Auth>) -> Self {
        state.authorization.clone()
    }
}

/// Mount at the harness's root.
pub fn own_app_router<Auth>(state: OwnAppRouterState<Auth>) -> Router
where
    Auth: MacroAuthorizationService,
{
    Router::new()
        .route("/connected-apps", get(list_own_connected_apps::<Auth>))
        .route(
            "/connected-apps/{key}/tools",
            get(list_own_app_tools::<Auth>),
        )
        .route(
            "/connected-apps/{key}/calls",
            post(call_own_app_tool::<Auth>),
        )
        .with_state(state)
}

/// Why a request for one's own apps was refused.
#[derive(Clone, Copy, Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OwnAppErrorCode {
    /// The caller may not reach a person's own apps: only the person, or an
    /// artifact's page, may.
    Forbidden,
    /// The person has not connected the app, or it needs authorizing again.
    AppNotConnected,
    /// A page's write, which only the person can make after confirming it.
    ConfirmationRequired,
    /// A page at "Can view" asked to write.
    ReadOnly,
    /// No such tool, or arguments that are not an object.
    Invalid,
    /// The app could not be reached.
    Unreachable,
    /// Too many calls to the app for this account; this one did not run.
    RateLimited,
    /// The harness could not answer.
    Unavailable,
}

/// A refusal's body.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnAppError {
    /// Why it was refused.
    pub code: OwnAppErrorCode,
    /// A sentence saying so.
    pub message: String,
}

/// Map domain failures to typed refusals.
pub struct OwnAppApiError(CodeModeError);

impl IntoResponse for OwnAppApiError {
    fn into_response(self) -> Response {
        let message = self.0.to_string();
        let (status, code) = match self.0 {
            CodeModeError::Forbidden => (StatusCode::FORBIDDEN, OwnAppErrorCode::Forbidden),
            CodeModeError::AppNotConnected => {
                (StatusCode::CONFLICT, OwnAppErrorCode::AppNotConnected)
            }
            CodeModeError::ConfirmationRequired => {
                (StatusCode::FORBIDDEN, OwnAppErrorCode::ConfirmationRequired)
            }
            CodeModeError::ReadOnly => (StatusCode::FORBIDDEN, OwnAppErrorCode::ReadOnly),
            CodeModeError::NotFound | CodeModeError::Invalid(_) => {
                (StatusCode::BAD_REQUEST, OwnAppErrorCode::Invalid)
            }
            CodeModeError::ConnectedAppUnreachable => {
                (StatusCode::BAD_GATEWAY, OwnAppErrorCode::Unreachable)
            }
            CodeModeError::ConnectedAppRateLimited { retry_after } => {
                let seconds = retry_after
                    .map_or(1, |wait| {
                        wait.as_secs() + u64::from(wait.subsec_nanos() > 0)
                    })
                    .max(1);
                let body = OwnAppError {
                    code: OwnAppErrorCode::RateLimited,
                    message,
                };
                return (
                    StatusCode::TOO_MANY_REQUESTS,
                    [(axum::http::header::RETRY_AFTER, seconds.to_string())],
                    Json(body),
                )
                    .into_response();
            }
            error => {
                tracing::error!(?error, "a person's own app request failed");
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    OwnAppErrorCode::Unavailable,
                )
            }
        };
        (status, Json(OwnAppError { code, message })).into_response()
    }
}

/// Admit the request's caller: the person in their own session, or an
/// artifact's page by its signed credential and scope.
fn admitted(
    user: &MacroUserAuthentication,
    headers: &HeaderMap,
) -> Result<OwnAppUse, OwnAppApiError> {
    let credential = OwnAppCredential {
        artifact: user.artifact_id,
        scope: agent_correlation::context::current_scope(),
        person_session: user.is_human_session() && !is_program_run(user.attribution(), headers),
    };
    let caller = OwnAppCaller::admit(credential).map_err(OwnAppApiError)?;
    Ok(OwnAppUse {
        user: user.macro_user_id.clone(),
        caller,
    })
}

#[utoipa::path(get, path = "/connected-apps", tag = "connected-apps", operation_id = "list_own_connected_apps",
    responses((status = 200, body = Vec<ConnectedApp>), (status = 403, body = OwnAppError)))]
/// List the apps the person has connected. For the person in Macro, and for
/// an artifact's page acting as them.
pub async fn list_own_connected_apps<Auth: MacroAuthorizationService>(
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    headers: HeaderMap,
    State(state): State<OwnAppRouterState<Auth>>,
) -> Result<Json<Vec<ConnectedApp>>, OwnAppApiError> {
    let usage = admitted(&user.authorization, &headers)?;
    state
        .service
        .apps(&usage)
        .await
        .map(Json)
        .map_err(OwnAppApiError)
}

#[utoipa::path(get, path = "/connected-apps/{key}/tools", tag = "connected-apps", operation_id = "list_own_app_tools",
    params(("key" = String, Path, description = "The app's slug")),
    responses((status = 200, body = Vec<ConnectedTool>), (status = 403, body = OwnAppError), (status = 409, body = OwnAppError)))]
/// List the tools one of the person's connected apps serves, each marked
/// when the app says it only reads.
pub async fn list_own_app_tools<Auth: MacroAuthorizationService>(
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    headers: HeaderMap,
    State(state): State<OwnAppRouterState<Auth>>,
    Path(key): Path<String>,
) -> Result<Json<Vec<ConnectedTool>>, OwnAppApiError> {
    let usage = admitted(&user.authorization, &headers)?;
    state
        .service
        .tools(&usage, &key)
        .await
        .map(Json)
        .map_err(OwnAppApiError)
}

#[utoipa::path(post, path = "/connected-apps/{key}/calls", tag = "connected-apps", operation_id = "call_own_app_tool",
    params(("key" = String, Path, description = "The app's slug")),
    request_body = CallConnectedTool,
    responses((status = 200, body = ConnectedToolResult), (status = 400, body = OwnAppError), (status = 403, body = OwnAppError), (status = 409, body = OwnAppError), (status = 429, body = OwnAppError)))]
/// Call one tool of one of the person's connected apps, in their account.
/// A page's call runs only when the app marks the tool read-only; a write is
/// refused with `confirmation_required`, and Macro sends it with the
/// person's own session once they confirm it.
pub async fn call_own_app_tool<Auth: MacroAuthorizationService>(
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    headers: HeaderMap,
    State(state): State<OwnAppRouterState<Auth>>,
    Path(key): Path<String>,
    body: Bytes,
) -> Result<Json<ConnectedToolResult>, OwnAppApiError> {
    let usage = admitted(&user.authorization, &headers)?;
    let call: CallConnectedTool = decode(&body).map_err(OwnAppApiError)?;
    state
        .service
        .call(&usage, &key, call)
        .await
        .map(Json)
        .map_err(OwnAppApiError)
}
