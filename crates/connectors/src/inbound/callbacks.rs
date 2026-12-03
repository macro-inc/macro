//! The public routes vendors and authorization servers call: the OAuth
//! callback and client metadata document for servers signed in to by URL,
//! Macro Connect's consent page, and Pipedream's webhook.
//!
//! Their paths are registered with third parties, so they never change.
//! None is authenticated as a user: the OAuth callback trusts only its
//! one-time state, the consent page only its one-time consent id (and then
//! only to pick which connect to check with Connect), and the webhook checks
//! a shared secret. The OAuth callback and the consent page record what
//! they finish and tell the hosts' hooks how it ended.

use crate::domain::consent::{PendingConsent, PendingConsents};
use crate::domain::models::ConnectorKey;
use crate::domain::service::ConnectionManagementService;
use crate::domain::sign_in::ServerSignInService;
use crate::inbound::{
    ConnectOutcome, ConnectorHook, REASON_NOT_RECORDED, ResultHook, ended_with, finish_recorded,
    fire, report,
};
use axum::{
    Json, Router,
    extract::{Query, State},
    http::StatusCode,
    response::{Html, IntoResponse},
    routing::{get, post},
};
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
/// The page Macro Connect sends the browser to after consent.
pub const CONSENT_CALLBACK_PATH: &str = "/pipedream/mcp/connect/callback";
/// Where Pipedream posts connect-flow outcomes.
pub const WEBHOOK_PATH: &str = "/pipedream/mcp/webhook";

/// What the callback routes run on.
pub struct CallbacksState<G, S> {
    sign_ins: Arc<G>,
    connections: Arc<S>,
    consents: PendingConsents,
    on_connected: Option<ConnectorHook>,
    on_result: Option<ResultHook>,
}

impl<G, S> Clone for CallbacksState<G, S> {
    fn clone(&self) -> Self {
        Self {
            sign_ins: self.sign_ins.clone(),
            connections: self.connections.clone(),
            consents: self.consents.clone(),
            on_connected: self.on_connected.clone(),
            on_result: self.on_result.clone(),
        }
    }
}

impl<G: ServerSignInService, S: ConnectionManagementService> CallbacksState<G, S> {
    /// The callbacks over the server sign-ins, and the connection services
    /// that record a Connect consent found in `consents`.
    pub fn new(sign_ins: G, connections: S, consents: PendingConsents) -> Self {
        Self {
            sign_ins: Arc::new(sign_ins),
            connections: Arc::new(connections),
            consents,
            on_connected: None,
            on_result: None,
        }
    }

    /// Run `hook` for what each finished sign-in or consent connected.
    pub fn with_connected_hook(mut self, hook: ConnectorHook) -> Self {
        self.on_connected = Some(hook);
        self
    }

    /// Tell `hook` how each sign-in or consent that can be traced to its
    /// user finished: connected, failed or rejected.
    pub fn with_result_hook(mut self, hook: ResultHook) -> Self {
        self.on_result = Some(hook);
        self
    }

    /// Report a sign-in the authorization server refused with `code`, when
    /// `csrf_state` still names one in flight. The flow is over either way,
    /// so its state is dropped.
    async fn report_refused_sign_in(&self, code: &str, csrf_state: &str) {
        let signed_in = match self.sign_ins.abandon_sign_in(csrf_state).await {
            Ok(Some(signed_in)) => signed_in,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(error = ?error, "could not end a refused MCP server sign-in");
                return;
            }
        };
        let (outcome, reason) = ended_with(Some(code));
        report(
            self.on_result.as_ref(),
            signed_in.user(),
            signed_in.keys(),
            outcome,
            Some(reason),
        )
        .await;
    }

    /// The consent `pending` names, at most once. A missing, unknown or
    /// expired id, or a store that cannot be read, names none.
    async fn take_consent(&self, pending: Option<&str>) -> Option<PendingConsent> {
        self.consents
            .take(pending?)
            .await
            .inspect_err(
                |error| tracing::warn!(error = ?error, "could not read a pending Connect consent"),
            )
            .ok()
            .flatten()
    }

    /// Record the connection Connect says `consent` made. Connect's own API
    /// is the proof: the service records it only when Connect lists it.
    async fn record_consent(&self, consent: PendingConsent) -> ConnectOutcome {
        match self
            .connections
            .complete_connect(&consent.user, &consent.app)
            .await
        {
            Ok(connector) => {
                finish_recorded(
                    self.on_connected.as_ref(),
                    self.on_result.as_ref(),
                    &consent.user,
                    &connector,
                )
                .await
            }
            Err(error) => {
                tracing::warn!(
                    error = ?error,
                    connector.app = %consent.app,
                    "could not record a connection Connect reported"
                );
                report(
                    self.on_result.as_ref(),
                    &consent.user,
                    &[ConnectorKey::App(consent.app)],
                    ConnectOutcome::Failed,
                    Some(REASON_NOT_RECORDED),
                )
                .await;
                ConnectOutcome::Failed
            }
        }
    }
}

/// The OAuth callback, the client metadata document and the Connect consent
/// page. Mount outside authentication.
pub fn callbacks_router<G, S, Global>(state: CallbacksState<G, S>) -> Router<Global>
where
    G: ServerSignInService,
    S: ConnectionManagementService,
    Global: Send + Sync,
{
    Router::new()
        .route(OAUTH_CALLBACK_PATH, get(oauth_callback::<G, S>))
        .route(CLIENT_METADATA_PATH, get(client_metadata::<G, S>))
        .route(CONSENT_CALLBACK_PATH, get(consent_callback::<G, S>))
        .with_state(state)
}

/// Pipedream's webhook. Mount outside authentication, and only when the
/// shared secret in the configured webhook URI is set.
///
/// Pipedream posts connect-flow outcomes here, including the failures inside
/// its hosted dialog that never reach an authenticated route of ours.
pub fn pipedream_webhook_router<Global>(secret: String) -> Router<Global>
where
    Global: Send + Sync,
{
    Router::new()
        .route(WEBHOOK_PATH, post(pipedream_webhook))
        .with_state(WebhookState {
            secret: Arc::from(secret),
        })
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
///
/// A finished sign-in is reported connected, and a refusal whose state still
/// names a sign-in in flight is reported rejected or failed for that user.
/// A failed exchange is reported to no one: the exchange consumes the state
/// before it fails, and its error does not say whose sign-in it was.
#[tracing::instrument(skip_all, err)]
pub async fn oauth_callback<G, S>(
    State(state): State<CallbacksState<G, S>>,
    Query(params): Query<OAuthCallbackParams>,
) -> Result<&'static str, CallbackError>
where
    G: ServerSignInService,
    S: ConnectionManagementService,
{
    let refused = params.error.clone().zip(params.state.clone());
    let (code, csrf_state) = match callback_code(params) {
        Ok(redirect) => redirect,
        Err(error) => {
            if let Some((code, csrf_state)) = refused {
                state.report_refused_sign_in(&code, &csrf_state).await;
            }
            return Err(error);
        }
    };
    let signed_in = state
        .sign_ins
        .complete_sign_in(&code, &csrf_state)
        .await
        .map_err(|error| {
            tracing::warn!(error = ?error, "could not complete an MCP server sign-in");
            CallbackError::Failed
        })?;
    fire(
        state.on_connected.as_ref(),
        signed_in.user(),
        signed_in.keys(),
    )
    .await;
    report(
        state.on_result.as_ref(),
        signed_in.user(),
        signed_in.keys(),
        ConnectOutcome::Connected,
        None,
    )
    .await;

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
pub async fn client_metadata<G, S>(
    State(state): State<CallbacksState<G, S>>,
) -> Json<serde_json::Value>
where
    G: ServerSignInService,
    S: ConnectionManagementService,
{
    Json(state.sign_ins.client_metadata())
}

/// Query on the consent callback: Macro's own `pending` id (and
/// `app_slug`), with what Macro Connect appends.
#[derive(Deserialize)]
struct ConsentCallbackQuery {
    /// `connected` or `error`.
    status: Option<String>,
    /// The one-time id naming whose connect this was. Never logged.
    pending: Option<String>,
    /// Connect's error code on `error`, e.g. `denied`.
    reason: Option<String>,
}

/// The status Connect reports for a consent that made a connection.
const STATUS_CONNECTED: &str = "connected";
/// The status Connect reports for a consent that did not.
const STATUS_ERROR: &str = "error";

const CONSENT_CONNECTED: &str = "<!doctype html><meta charset=utf-8><title>Connected</title><p>Connected. You can close this window and return to Macro.</p><script>window.close()</script>";
const CONSENT_FAILED: &str = "<!doctype html><meta charset=utf-8><title>Not connected</title><p>The connection did not finish. Close this window and try again in Macro.</p>";

/// The page Connect sends the browser to after consent.
///
/// When its `pending` id names a connect in flight (once: the id is taken),
/// the connect is finished here: on `connected` the connection is recorded,
/// which Connect's own API must confirm, and the connected hook runs as on
/// `POST /connectors/{kind}/{id}/complete`; either way the result hook hears
/// how it ended. Nothing else in this unauthenticated request is trusted.
/// Without such an id it records nothing and only shows the page.
#[tracing::instrument(
    skip_all,
    fields(status = consent_status(query.status.as_deref()), outcome = tracing::field::Empty)
)]
async fn consent_callback<G, S>(
    State(state): State<CallbacksState<G, S>>,
    Query(query): Query<ConsentCallbackQuery>,
) -> Html<&'static str>
where
    G: ServerSignInService,
    S: ConnectionManagementService,
{
    let connected = query.status.as_deref() == Some(STATUS_CONNECTED);
    let Some(consent) = state.take_consent(query.pending.as_deref()).await else {
        return consent_page(connected);
    };

    let outcome = if connected {
        state.record_consent(consent).await
    } else {
        let (outcome, reason) = ended_with(query.reason.as_deref());
        report(
            state.on_result.as_ref(),
            &consent.user,
            &[ConnectorKey::App(consent.app)],
            outcome,
            Some(reason),
        )
        .await;
        outcome
    };
    tracing::Span::current().record("outcome", tracing::field::debug(outcome));

    consent_page(outcome == ConnectOutcome::Connected)
}

/// What the consent callback's `status` says, as a fixed label to trace:
/// the query is unauthenticated, so its own text is never recorded.
fn consent_status(status: Option<&str>) -> &'static str {
    match status {
        Some(STATUS_CONNECTED) => STATUS_CONNECTED,
        Some(STATUS_ERROR) => STATUS_ERROR,
        Some(_) => "other",
        None => "none",
    }
}

/// The page that says whether the consent connected.
fn consent_page(connected: bool) -> Html<&'static str> {
    Html(if connected {
        CONSENT_CONNECTED
    } else {
        CONSENT_FAILED
    })
}

/// The webhook's shared secret.
#[derive(Clone)]
struct WebhookState {
    secret: Arc<str>,
}

/// The secret the configured webhook URI carries.
#[derive(Debug, Deserialize)]
struct WebhookQuery {
    secret: Option<String>,
}

/// Log a connect-flow outcome Pipedream reports.
///
/// The body is raw JSON on purpose: its shape is Pipedream's to change, and
/// an endpoint whose job is telling us why connections fail must not start
/// refusing events the day they add a field. Only opaque ids, the app and
/// Pipedream's error text are logged: the payload also carries the connect
/// token and the account's name, which are personal data.
#[tracing::instrument(skip_all)]
async fn pipedream_webhook(
    State(state): State<WebhookState>,
    Query(query): Query<WebhookQuery>,
    Json(payload): Json<serde_json::Value>,
) -> StatusCode {
    if query.secret.as_deref() != Some(state.secret.as_ref()) {
        // Anyone can reach this route, so the payload stays out of the log.
        tracing::warn!("rejected Pipedream webhook with a bad or missing secret");
        return StatusCode::UNAUTHORIZED;
    }

    let str_at = |pointer: &str| payload.pointer(pointer).and_then(serde_json::Value::as_str);
    let event = str_at("/event");
    let error = str_at("/error");
    let account_id = str_at("/account/id");
    let app_slug = str_at("/account/app/name_slug");
    let connect_session_id = payload.get("connect_session_id").map(ToString::to_string);
    let failed =
        error.is_some() || event.is_some_and(|event| event.to_ascii_uppercase().contains("ERROR"));

    if failed {
        tracing::warn!(
            event,
            error,
            account_id,
            connector.app_slug = app_slug,
            connect_session_id,
            "Pipedream connect flow failed"
        );
    } else {
        tracing::info!(
            event,
            account_id,
            connector.app_slug = app_slug,
            connect_session_id,
            "Pipedream connect flow event"
        );
    }

    StatusCode::NO_CONTENT
}
