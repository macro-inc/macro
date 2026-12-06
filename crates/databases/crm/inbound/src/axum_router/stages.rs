use super::CrmHttpError;
use axum::{Json, extract::State, http::StatusCode};
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;
use {
    entity_access_core::models::MemberTeamRole, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::MacroUserTeamExtractorV2,
};

use crm_core::{
    auth::CrmTeamReceipt,
    stages::{CrmStageService, DefaultStages, StageInput},
};

use super::CrmRouterState;

/// One stage in a `PUT /crm/stages` body.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CrmStageInput {
    /// Existing stage to keep; omit to add one.
    #[serde(default)]
    pub id: Option<Uuid>,
    /// Label after the update; non-blank and unique within the set.
    pub label: String,
}

/// Request body for `PUT /crm/stages`: the whole list in order.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ReplaceCrmStagesRequest {
    /// Stages first to last.
    pub stages: Vec<CrmStageInput>,
}

/// One of the team's default stages.
#[derive(Debug, Serialize, ToSchema)]
pub struct CrmStageResponse {
    /// Stable id, kept through renames and moves.
    pub id: Uuid,
    /// Label.
    pub label: String,
}

/// The stages the team's new pipelines start with.
#[derive(Debug, Serialize, ToSchema)]
pub struct CrmStagesResponse {
    /// Whether the team chose its own; otherwise these are Macro's.
    pub customized: bool,
    /// Stages in pipeline order.
    pub stages: Vec<CrmStageResponse>,
}

impl From<DefaultStages> for CrmStagesResponse {
    fn from(set: DefaultStages) -> Self {
        Self {
            customized: set.customized,
            stages: set
                .stages
                .into_iter()
                .map(|stage| CrmStageResponse {
                    id: stage.id,
                    label: stage.label,
                })
                .collect(),
        }
    }
}

/// The stages the team's new pipelines start with, Macro's when it has none
/// of its own.
#[utoipa::path(
    get,
    path = "/crm/stages",
    operation_id = "get_crm_team_stages",
    responses(
        (status = 200, body = CrmStagesResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn get_handler<
    C,
    St: CrmStageService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
) -> Result<Json<CrmStagesResponse>, CrmHttpError> {
    let receipt = CrmTeamReceipt::from_team_receipt(access.entity_access_receipt)?;
    let stages = state.stage_service.default_stages(&receipt).await?;
    Ok(Json(stages.into()))
}

/// Replace the stages the team's new pipelines start with; existing pipelines
/// and companies keep theirs. Requires `edit_stages_role` (403 otherwise).
#[utoipa::path(
    put,
    path = "/crm/stages",
    operation_id = "put_crm_team_stages",
    request_body = ReplaceCrmStagesRequest,
    responses(
        (status = 200, body = CrmStagesResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn replace_handler<
    C,
    St: CrmStageService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Json(req): Json<ReplaceCrmStagesRequest>,
) -> Result<Json<CrmStagesResponse>, CrmHttpError> {
    let receipt = CrmTeamReceipt::from_team_receipt(access.entity_access_receipt)?;
    let stages = req
        .stages
        .into_iter()
        .map(|stage| StageInput {
            id: stage.id,
            label: stage.label,
        })
        .collect();
    let set = state.stage_service.replace_stages(&receipt, stages).await?;
    Ok(Json(set.into()))
}

/// Start the team's new pipelines with Macro's default stages again; existing
/// pipelines and companies keep theirs. Gated like `PUT /crm/stages`.
#[utoipa::path(
    delete,
    path = "/crm/stages",
    operation_id = "reset_crm_team_stages",
    responses(
        (status = 204),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn reset_handler<
    C,
    St: CrmStageService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
) -> Result<StatusCode, CrmHttpError> {
    let receipt = CrmTeamReceipt::from_team_receipt(access.entity_access_receipt)?;
    state.stage_service.reset_stages(&receipt).await?;
    Ok(StatusCode::NO_CONTENT)
}
