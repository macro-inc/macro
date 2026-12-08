//! The authenticated user's own agent session notification settings.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use macro_authorization_inbound::{MacroAuthorizationExtractor, UserOrInternal};
use notification_core::agent_session_settings::{
    AgentSessionNotificationKind, AgentSessionNotificationSettings, AgentSessionSettingsWriteError,
};
use serde::{Deserialize, Serialize};
use shared_types::response::ErrorResponse;
use std::collections::BTreeSet;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::internal_error;
use crate::api::context::{ApiContext, AuthorizationService};

#[derive(Deserialize, IntoParams)]
pub struct AgentSessionPathParams {
    /// The agent session the settings apply to.
    pub session_id: Uuid,
}

/// One agent session's notification settings for the user.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionNotificationSettingsResponse {
    pub session_id: Uuid,
    /// Exactly the kinds the session notifies the user about. A kind
    /// turned off for the whole account stays off whatever this says.
    pub enabled: BTreeSet<AgentSessionNotificationKind>,
}

impl AgentSessionNotificationSettingsResponse {
    fn new(session_id: Uuid, settings: AgentSessionNotificationSettings) -> Self {
        Self {
            session_id,
            enabled: settings.enabled,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListAgentSessionNotificationSettingsResponse {
    /// Every session with any kind turned off; any other session notifies
    /// for every kind.
    pub sessions: Vec<AgentSessionNotificationSettingsResponse>,
}

/// The user's new settings for one session, replacing the old ones.
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAgentSessionNotificationSettingsRequest {
    /// Exactly the kinds the session should notify the user about; the rest
    /// are turned off.
    pub enabled: BTreeSet<AgentSessionNotificationKind>,
}

/// List the authenticated user's agent sessions that have any kind turned off.
#[utoipa::path(
    get,
    operation_id = "list_agent_session_notification_settings",
    path = "/notification_settings/agent_sessions",
    responses(
        (status = 200, body = ListAgentSessionNotificationSettingsResponse),
        (status = 401, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub(crate) async fn list_agent_session_settings(
    State(ctx): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
) -> Result<Response, Response> {
    let settings = ctx
        .agent_session_settings
        .list(user.authorization.user.macro_user_id)
        .await
        .map_err(|error| {
            tracing::error!(?error, "unable to list agent session notification settings");
            internal_error("unable to list agent session notification settings")
        })?;

    let sessions = settings
        .into_iter()
        .map(|(session_id, settings)| {
            AgentSessionNotificationSettingsResponse::new(session_id, settings)
        })
        .collect();
    Ok(Json(ListAgentSessionNotificationSettingsResponse { sessions }).into_response())
}

/// Choose which kinds one agent session notifies the authenticated user
/// about. Nobody else's notifications change. A session the user can't see
/// answers 404, like one that doesn't exist.
#[utoipa::path(
    put,
    operation_id = "update_agent_session_notification_settings",
    path = "/notification_settings/agent_sessions/{session_id}",
    params(AgentSessionPathParams),
    request_body = UpdateAgentSessionNotificationSettingsRequest,
    responses(
        (status = 200, body = AgentSessionNotificationSettingsResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all, fields(session_id = %session_id))]
pub(crate) async fn update_agent_session_settings(
    State(ctx): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Path(AgentSessionPathParams { session_id }): Path<AgentSessionPathParams>,
    Json(request): Json<UpdateAgentSessionNotificationSettingsRequest>,
) -> Result<Response, Response> {
    let settings = ctx
        .agent_session_settings
        .set(
            user.authorization.user.macro_user_id,
            session_id,
            AgentSessionNotificationSettings {
                enabled: request.enabled,
            },
        )
        .await
        .map_err(|error| match error {
            AgentSessionSettingsWriteError::UnknownSession => (
                StatusCode::NOT_FOUND,
                Json(ErrorResponse {
                    message: "agent session not found".into(),
                }),
            )
                .into_response(),
            AgentSessionSettingsWriteError::Access(error)
            | AgentSessionSettingsWriteError::Repository(error) => {
                tracing::error!(
                    ?error,
                    "unable to update agent session notification settings"
                );
                internal_error("unable to update agent session notification settings")
            }
        })?;

    Ok(Json(AgentSessionNotificationSettingsResponse::new(
        session_id, settings,
    ))
    .into_response())
}
