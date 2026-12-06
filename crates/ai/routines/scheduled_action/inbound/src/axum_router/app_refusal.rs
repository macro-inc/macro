//! The answer to a run refused over the apps its routine requires.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use scheduled_action_core::models::RoutineAppsError;

/// A run refused over the apps its routine requires.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RoutineAppsErrorBody {
    /// Human-readable explanation naming the apps.
    pub error: String,
    pub code: RoutineAppsCode,
    /// The routine's apps by name, each once.
    pub apps: Vec<String>,
}

/// Stable code clients match on.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RoutineAppsCode {
    /// The owner hasn't connected every one of the apps.
    AppsNotConnected,
    /// The routine's agent can't use apps.
    AppsUnsupported,
}

/// 422, with the apps for the client to name.
pub(super) fn response(refusal: &RoutineAppsError) -> Response {
    let code = match refusal {
        RoutineAppsError::NotConnected(_) => RoutineAppsCode::AppsNotConnected,
        RoutineAppsError::Unsupported(_) => RoutineAppsCode::AppsUnsupported,
    };
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(RoutineAppsErrorBody {
            error: refusal.to_string(),
            code,
            apps: refusal.apps().to_vec(),
        }),
    )
        .into_response()
}
