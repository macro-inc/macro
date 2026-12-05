//! Authenticated HTTP adapter for fresh agent-model discovery.

use std::sync::Arc;

use axum::Router;
use axum::extract::{FromRef, Json, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use harness_id::HarnessId;
use macro_uuid::Uuid;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState, macro_authorization_inbound::UserOnly,
};

use agent_harness_core::model_load::{
    AgentModels, AgentModelsService, AgentModelsStatus, LoadAgentModels, LoadAgentModelsError,
    ModelHarness,
};

#[cfg(test)]
mod test;

/// HTTP request selecting one provider to probe.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LoadAgentModelsRequest {
    /// Provider to probe.
    pub harness: ModelHarnessDto,
    /// Required for macrod and forbidden for other targets.
    pub harness_id: Option<Uuid>,
}

/// Harness names accepted by the model discovery endpoint.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ModelHarnessDto {
    /// Macro's in-process agent.
    InMemory,
    /// The caller's Cursor account.
    Cursor,
    /// A paired macrod runtime.
    Macrod,
}

impl TryFrom<LoadAgentModelsRequest> for LoadAgentModels {
    type Error = LoadAgentModelsError;

    fn try_from(value: LoadAgentModelsRequest) -> Result<Self, Self::Error> {
        let harness = match value.harness {
            ModelHarnessDto::InMemory => ModelHarness::InMemory,
            ModelHarnessDto::Cursor => ModelHarness::Cursor,
            ModelHarnessDto::Macrod => ModelHarness::Macrod,
        };
        Ok(Self {
            harness,
            harness_id: value.harness_id.map(HarnessId::new_from_uuid),
        })
    }
}

/// One model picker option.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentModelDto {
    /// Provider model id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Optional provider description.
    pub description: Option<String>,
    /// Image input support, absent when the runtime does not advertise it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supports_images: Option<bool>,
    /// Optional group heading supplied by the provider.
    pub group: Option<String>,
}

/// Successful model-discovery response.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LoadAgentModelsResponse {
    /// Model-selection availability.
    pub status: AgentModelsStatusDto,
    /// Current provider model, if model selection is available.
    pub current_model: Option<String>,
    /// Ordered model catalog.
    pub models: Vec<AgentModelDto>,
    /// When a paired runtime that is off or unreachable last reported this
    /// catalog; null when it was probed live.
    pub cached_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Model-selection availability returned over HTTP.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AgentModelsStatusDto {
    /// A model select was advertised.
    Available,
    /// The provider does not advertise model selection.
    Unsupported,
}

impl From<AgentModels> for LoadAgentModelsResponse {
    fn from(value: AgentModels) -> Self {
        Self {
            status: match value.status {
                AgentModelsStatus::Available => AgentModelsStatusDto::Available,
                AgentModelsStatus::Unsupported => AgentModelsStatusDto::Unsupported,
            },
            current_model: value.current_model,
            models: value
                .models
                .into_iter()
                .map(|model| AgentModelDto {
                    id: model.id,
                    name: model.name,
                    description: model.description,
                    group: model.group,
                    supports_images: model.supports_images,
                })
                .collect(),
            cached_at: value.cached_at,
        }
    }
}

/// Error body for a provider that refused the caller's connected credential.
///
/// JSON rather than the plain text other failures answer with, so a client
/// can tell this 409 from a disconnected runtime and show `message` as is.
#[derive(Debug, Serialize, ToSchema)]
pub struct CredentialRejectedResponse {
    /// Always [`Self::CODE`].
    pub code: &'static str,
    /// What to tell the caller, e.g. which kind of key to reconnect with.
    pub message: String,
}

impl CredentialRejectedResponse {
    /// The `code` this body always carries.
    pub const CODE: &'static str = "provider_credential_rejected";

    /// The 409 response carrying `message`.
    pub fn into_response(message: String) -> Response {
        (
            StatusCode::CONFLICT,
            Json(Self {
                code: Self::CODE,
                message,
            }),
        )
            .into_response()
    }
}

/// Router state for model discovery.
pub struct AgentModelsRouterState<Service, Auth> {
    service: Arc<Service>,
    authorization: MacroAuthorizationState<Auth>,
}

impl<Service, Auth> AgentModelsRouterState<Service, Auth> {
    /// Build model-discovery route state.
    pub fn new(service: Arc<Service>, authorization: MacroAuthorizationState<Auth>) -> Self {
        Self {
            service,
            authorization,
        }
    }
}

impl<Service, Auth> Clone for AgentModelsRouterState<Service, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
            authorization: self.authorization.clone(),
        }
    }
}

impl<Service, Auth> FromRef<AgentModelsRouterState<Service, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &AgentModelsRouterState<Service, Auth>) -> Self {
        state.authorization.clone()
    }
}

/// Build `POST /agent-models/load`.
pub fn agent_models_router<Service, Auth, S>(
    state: AgentModelsRouterState<Service, Auth>,
) -> Router<S>
where
    Service: AgentModelsService,
    Auth: MacroAuthorizationService,
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            "/agent-models/load",
            post(load_agent_models_handler::<Service, Auth>),
        )
        .with_state(state)
}

/// Probe one provider's model catalog without creating an agent session.
#[utoipa::path(
    post,
    path = "/agent-models/load",
    tag = "agent-models",
    security(("bearerAuth" = [])),
    request_body = LoadAgentModelsRequest,
    responses(
        (status = 200, description = "Fresh provider model catalog", body = LoadAgentModelsResponse),
        (status = 400, description = "Invalid target"),
        (status = 401, description = "Unauthenticated"),
        (status = 403, description = "Harness is not visible to caller"),
        (status = 409, description = "Macrod machine or Cursor account is not connected (plain text), or the provider refused the connected credential (JSON)", content((CredentialRejectedResponse = "application/json"), (String = "text/plain"))),
        (status = 504, description = "Macrod probe timed out"),
        (status = 502, description = "Provider probe failed"),
    )
)]
pub async fn load_agent_models_handler<Service, Auth>(
    State(state): State<AgentModelsRouterState<Service, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, UserOnly>,
    Json(request): Json<LoadAgentModelsRequest>,
) -> Response
where
    Service: AgentModelsService,
    Auth: MacroAuthorizationService,
{
    let request = match request.try_into() {
        Ok(request) => request,
        Err(error) => return model_error_response(error),
    };
    match state
        .service
        .load(authorization.authorization.macro_user_id.clone(), request)
        .await
    {
        Ok(models) => (StatusCode::OK, Json(LoadAgentModelsResponse::from(models))).into_response(),
        Err(error) => model_error_response(error),
    }
}

fn model_error_response(error: LoadAgentModelsError) -> Response {
    let status = match error {
        LoadAgentModelsError::CredentialRejected(message) => {
            return CredentialRejectedResponse::into_response(message);
        }
        LoadAgentModelsError::BadRequest(_) => StatusCode::BAD_REQUEST,
        LoadAgentModelsError::Forbidden => StatusCode::FORBIDDEN,
        LoadAgentModelsError::Disconnected => StatusCode::CONFLICT,
        LoadAgentModelsError::Timeout => StatusCode::GATEWAY_TIMEOUT,
        LoadAgentModelsError::Probe(_) => StatusCode::BAD_GATEWAY,
    };
    (status, error.to_string()).into_response()
}
