//! The public routes vendors and authorization servers call: the OAuth
//! callback and client metadata document for servers signed in to by URL,
//! and the page a finished connect tab is sent to.
//!
//! Their paths are registered with third parties, so they never change.
//! None is authenticated as a user: the OAuth callback trusts only its
//! one-time state, and the consent page records nothing.

use crate::{ConnectorHook, fire};
use axum::{
    Json, Router,
    extract::{Query, State},
    http::StatusCode,
    response::{Html, IntoResponse},
    routing::get,
};
use integrations_core::models::{ConnectRedirect, ConnectorKey};
use integrations_core::service::ConnectionManagementService;
use model_error_response::ErrorResponse;
use serde::Deserialize;
use std::sync::Arc;
use utoipa::IntoParams;

#[cfg(test)]
mod test;

/// The OAuth callback route's path, registered as the redirect URI.
pub const OAUTH_CALLBACK_PATH: &str = "/mcp/servers/auth/callback";
/// The client metadata document's path, Macro's OAuth client id.
pub const CLIENT_METADATA_PATH: &str = "/mcp/servers/auth/client-metadata";
/// The page the app sends a finished connect tab to, which closes itself or
/// tells the user to.
pub const CONSENT_CALLBACK_PATH: &str = "/pipedream/mcp/connect/callback";

/// What the callback routes run on.
pub struct CallbacksState<S> {
    connectors: Arc<S>,
    client_metadata: Arc<serde_json::Value>,
    on_connected: Option<ConnectorHook>,
}

impl<S> Clone for CallbacksState<S> {
    fn clone(&self) -> Self {
        Self {
            connectors: self.connectors.clone(),
            client_metadata: self.client_metadata.clone(),
            on_connected: self.on_connected.clone(),
        }
    }
}

impl<S: ConnectionManagementService> CallbacksState<S> {
    /// The callbacks over the connectors service, publishing
    /// `client_metadata` as Macro's OAuth client metadata document.
    pub fn new(connectors: Arc<S>, client_metadata: serde_json::Value) -> Self {
        Self {
            connectors,
            client_metadata: Arc::new(client_metadata),
            on_connected: None,
        }
    }

    /// Run `hook` for what each finished sign-in connected.
    pub fn with_connected_hook(mut self, hook: ConnectorHook) -> Self {
        self.on_connected = Some(hook);
        self
    }
}

/// The OAuth callback, the client metadata document and the finished-connect
/// page. Mount outside authentication.
pub fn callbacks_router<S, Global>(state: CallbacksState<S>) -> Router<Global>
where
    S: ConnectionManagementService,
    Global: Send + Sync,
{
    Router::new()
        .route(OAUTH_CALLBACK_PATH, get(oauth_callback::<S>))
        .route(CLIENT_METADATA_PATH, get(client_metadata::<S>))
        .route(CONSENT_CALLBACK_PATH, get(consent_callback))
        .with_state(state)
}

/// Query parameters on the OAuth callback redirect.
///
/// Providers redirect here on success (`code` and `state`) and on failure
/// (`error`, maybe `error_description`; RFC 6749 §4.1.2.1). Every field is
/// optional so a refusal is still read and logged.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OAuthCallbackParams {
    /// The authorization code, on success.
    code: Option<String>,
    /// The one-time state the flow started with.
    state: Option<String>,
    /// The provider's error code, e.g. `access_denied`, on failure.
    error: Option<String>,
    /// The provider's description of the error.
    error_description: Option<String>,
}

/// Why the OAuth callback failed.
#[derive(Debug, thiserror::Error)]
pub enum CallbackError {
    /// The provider refused the authorization.
    #[error("authorization rejected by provider: {0}")]
    Rejected(String),
    /// The redirect carried neither a code nor an error.
    #[error("malformed OAuth callback: missing code and error parameters")]
    Malformed,
    /// Exchanging the code failed.
    #[error("the sign-in could not be completed")]
    Failed,
}

impl IntoResponse for CallbackError {
    fn into_response(self) -> axum::response::Response {
        let status = match self {
            Self::Rejected(_) | Self::Malformed => StatusCode::BAD_REQUEST,
            Self::Failed => StatusCode::INTERNAL_SERVER_ERROR,
        };

        (
            status,
            Json(ErrorResponse {
                message: self.to_string().into(),
            }),
        )
            .into_response()
    }
}

/// The redirect's `(code, state)`, or why it carries none.
fn callback_code(params: OAuthCallbackParams) -> Result<(String, String), CallbackError> {
    if let Some(error) = params.error {
        let reason = match params.error_description {
            Some(description) => format!("{error}: {description}"),
            None => error,
        };
        tracing::warn!(reason, "MCP OAuth provider rejected authorization");
        return Err(CallbackError::Rejected(reason));
    }

    match (params.code, params.state) {
        (Some(code), Some(state)) => Ok((code, state)),
        _ => {
            tracing::warn!("MCP OAuth callback missing both code and error parameters");
            Err(CallbackError::Malformed)
        }
    }
}

#[utoipa::path(
    get,
    path = "/mcp/servers/auth/callback",
    tag = "connectors",
    operation_id = "connector_oauth_callback",
    params(OAuthCallbackParams),
    responses(
        (status = 200, description = "Signed in"),
        (status = 400, body = ErrorResponse, description = "The provider refused, or the redirect was malformed"),
        (status = 500, body = ErrorResponse),
    )
)]
/// Finish signing in to a server by URL: the authorization server redirects
/// the browser here with a code or an error.
#[tracing::instrument(skip_all, err)]
pub async fn oauth_callback<S: ConnectionManagementService>(
    State(state): State<CallbacksState<S>>,
    Query(params): Query<OAuthCallbackParams>,
) -> Result<&'static str, CallbackError> {
    let (code, csrf_state) = callback_code(params)?;
    let redirect = ConnectRedirect {
        state: csrf_state,
        code: Some(code),
        iss: None,
        error: None,
    };
    // The public route: no caller to check, the one-time state decides.
    let finished = state
        .connectors
        .finish_connect(None, &redirect)
        .await
        .map_err(|error| {
            tracing::warn!(error = ?error, "could not complete an MCP server sign-in");
            CallbackError::Failed
        })?;
    let keys: Vec<ConnectorKey> = finished
        .connectors()
        .iter()
        .map(|connector| connector.key().clone())
        .collect();
    fire(state.on_connected.as_ref(), finished.user(), &keys).await;

    Ok("Authorization successful. You can close this tab.")
}

#[utoipa::path(
    get,
    path = "/mcp/servers/auth/client-metadata",
    tag = "connectors",
    operation_id = "connector_oauth_client_metadata",
    responses(
        (status = 200, description = "Macro's OAuth client metadata document"),
    )
)]
/// Macro's public OAuth Client ID Metadata Document.
pub async fn client_metadata<S: ConnectionManagementService>(
    State(state): State<CallbacksState<S>>,
) -> Json<serde_json::Value> {
    Json(state.client_metadata.as_ref().clone())
}

/// Query the app appends to the finished-connect page.
#[derive(Debug, Deserialize)]
struct ConsentCallbackQuery {
    /// `connected` or `error`.
    status: Option<String>,
}

const CONSENT_CONNECTED: &str = "<!doctype html><meta charset=utf-8><title>Connected</title><p>Connected. You can close this window and return to Macro.</p><script>window.close()</script>";
const CONSENT_FAILED: &str = "<!doctype html><meta charset=utf-8><title>Not connected</title><p>The connection did not finish. Close this window and try again in Macro.</p>";

/// The page the app sends a finished connect tab to. It records nothing:
/// the app, polling `POST /connectors/{kind}/{id}/complete`, records the
/// connection itself, so nothing in this unauthenticated request is
/// trusted.
#[tracing::instrument(skip_all, fields(status = query.status.as_deref()))]
async fn consent_callback(Query(query): Query<ConsentCallbackQuery>) -> Html<&'static str> {
    Html(match query.status.as_deref() {
        Some("connected") => CONSENT_CONNECTED,
        _ => CONSENT_FAILED,
    })
}
