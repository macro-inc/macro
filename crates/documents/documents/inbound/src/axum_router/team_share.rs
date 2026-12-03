//! Handlers for `GET`/`PUT /documents/{document_id}/team_share`.

use crate::axum_router::DocumentRejection;
use axum::{Json, extract::State};
use documents_core::adapters::DocumentAdapters;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::DocumentAccessExtractor;
use macro_authorization_core::ports::MacroAuthorizationService;
use permissions_types::share_permission::access_level::{EditAccessLevel, ViewAccessLevel};

use super::DocumentRouterState;
use documents_core::models::{
    DocumentError, DocumentTeamShareResponse, SetDocumentTeamShareRequest,
};
use documents_core::ports::DocumentService;

/// Gets the team-share state of a document. The team is resolved from the
/// document owner's team membership; `teamId` is omitted when the owner does
/// not belong to a team.
#[utoipa::path(
    tag = "document",
    get,
    path = "/documents/{document_id}/team_share",
    operation_id = "get_document_team_share",
    params(
        ("document_id" = String, Path, description = "Document ID")
    ),
    responses(
        (status = 200, body = DocumentTeamShareResponse),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 404, body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip(state, access), err)]
pub async fn get_team_share_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<Json<DocumentTeamShareResponse>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async {
        let response = state
            .service
            .get_team_share(access.entity_access_receipt)
            .await?;

        Ok(Json(response))
    }
    .await;
    result.map_err(DocumentRejection)
}

/// Sets explicit team sharing. Requires a verified acting identity matching
/// the persisted document owner, not merely effective Edit or Owner access.
/// Initial enable defaults to Edit; repeated enable preserves the chosen level.
/// Clear removes only the managed direct grant, not inherited team access.
#[utoipa::path(
    tag = "document",
    put,
    path = "/documents/{document_id}/team_share",
    operation_id = "set_document_team_share",
    params(
        ("document_id" = String, Path, description = "Document ID")
    ),
    request_body = SetDocumentTeamShareRequest,
    responses(
        (status = 200, body = DocumentTeamShareResponse),
        (status = 400, description = "Owner has no team", body = model_error_response::ErrorResponse),
        (status = 401, description = "Acting identity is absent or is not the actual owner", body = model_error_response::ErrorResponse),
        (status = 404, body = model_error_response::ErrorResponse),
        (status = 409, description = "Sharing facts changed or an untracked grant conflicts", body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip(state, access, request), err)]
pub async fn set_team_share_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    access: DocumentAccessExtractor<EditAccessLevel, Svc, Auth>,
    Json(request): Json<SetDocumentTeamShareRequest>,
) -> Result<Json<DocumentTeamShareResponse>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async {
        let response = state
            .service
            .set_team_share(access.entity_access_receipt, request.share_with_team)
            .await?;

        Ok(Json(response))
    }
    .await;
    result.map_err(DocumentRejection)
}
