//! HTTP routes for removing what one mailbox alone added, for deleting
//! records, and for the CRM Trash those records wait in. Mount at `/crm`. Every handler is a thin
//! adapter over [`MailboxRemovals`], which checks the caller's role.

#[cfg(test)]
mod test;

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;
use {
    entity_access_core::models::MemberTeamRole, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::MacroUserTeamExtractorV2,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};

use crm_core::{
    auth::CrmTeamReceipt,
    mailbox_removal::{
        RecordRemoval, RecordRemovalDetail, RemovalCommand, RemovalError, RemovalOutcome,
        RemovalPreview, RestoreOutcome, RestoreRequest, SharedMailbox,
        deletion::{DeletionCommand, DeletionOutcome, DeletionPreview, DeletionPreviewRequest},
        service::MailboxRemovals,
    },
    model::CrmError,
};

use crate::axum_extractors::CrmRequestSender;

/// Services the removal routes run through.
pub struct RemovalRouterState<Removals, Eas, Auth> {
    /// The removal use case.
    pub removals: Arc<Removals>,
    /// Resolves the caller's team role.
    pub entity_access: Arc<Eas>,
    /// Authentication state.
    pub authorization: MacroAuthorizationState<Auth>,
}

impl<Removals, Eas, Auth> Clone for RemovalRouterState<Removals, Eas, Auth> {
    fn clone(&self) -> Self {
        Self {
            removals: self.removals.clone(),
            entity_access: self.entity_access.clone(),
            authorization: self.authorization.clone(),
        }
    }
}

impl<Removals, Eas, Auth> FromRef<RemovalRouterState<Removals, Eas, Auth>> for Arc<Eas> {
    fn from_ref(state: &RemovalRouterState<Removals, Eas, Auth>) -> Self {
        state.entity_access.clone()
    }
}

impl<Removals, Eas, Auth> FromRef<RemovalRouterState<Removals, Eas, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &RemovalRouterState<Removals, Eas, Auth>) -> Self {
        state.authorization.clone()
    }
}

/// Mount at `/crm`.
pub fn router<Removals, Eas, Auth, S>(state: RemovalRouterState<Removals, Eas, Auth>) -> Router<S>
where
    Removals: MailboxRemovals,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/shared-mailboxes",
            get(shared_mailboxes::<Removals, Eas, Auth>),
        )
        .route(
            "/mailbox-removals/preview",
            post(preview::<Removals, Eas, Auth>),
        )
        .route("/mailbox-removals", post(remove::<Removals, Eas, Auth>))
        .route(
            "/record-deletions/preview",
            post(preview_deletion::<Removals, Eas, Auth>),
        )
        .route(
            "/record-deletions",
            post(delete_records::<Removals, Eas, Auth>),
        )
        .route("/trash", get(trash::<Removals, Eas, Auth>))
        .route("/trash/{removal_id}", get(removal::<Removals, Eas, Auth>))
        .route(
            "/trash/{removal_id}/restore",
            post(restore::<Removals, Eas, Auth>),
        )
        .with_state(state)
}

/// The mailbox whose records a removal would take.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemovalPreviewRequest {
    /// The mailbox (`email_links.id`).
    pub link_id: Uuid,
}

/// Why a removal, a Trash read or a restore was refused.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemovalErrorResponse {
    /// A stable code: `removal_permission_required`,
    /// `deletion_permission_required`, `mailbox_unavailable`,
    /// `mailbox_still_sharing`, `records_unavailable`,
    /// `deletion_too_large`, `confirmation_required` (a program asked to
    /// delete records),
    /// `removal_preview_stale` (review again),
    /// `removal_request_reused`, `removal_unavailable`, `invalid_request`,
    /// `storage_error`.
    pub code: String,
    /// What happened, for people.
    pub message: String,
}

/// HTTP response mapping for a mailbox removal error.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct RemovalHttpError(#[from] RemovalError);

impl From<CrmError> for RemovalHttpError {
    fn from(error: CrmError) -> Self {
        Self(RemovalError::from(error))
    }
}

impl IntoResponse for RemovalHttpError {
    fn into_response(self) -> Response {
        let error = self.0;
        if let RemovalError::Crm(error) = error {
            return match error {
                CrmError::AccessDenied
                | CrmError::CrmDisabledForTeam
                | CrmError::Contended
                | CrmError::BlocksConnectedMailbox(_) => {
                    crate::axum_router::CrmHttpError::from(error).into_response()
                }
                other => {
                    tracing::error!(error = ?other, "mailbox removal failed");
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(RemovalErrorResponse {
                            code: "storage_error".into(),
                            message: "the request failed; nothing was changed".into(),
                        }),
                    )
                        .into_response()
                }
            };
        }
        let status = match &error {
            RemovalError::PermissionRequired
            | RemovalError::DeletionPermissionRequired(_)
            | RemovalError::ConfirmationRequired => StatusCode::FORBIDDEN,
            RemovalError::MailboxUnavailable
            | RemovalError::RemovalUnavailable
            | RemovalError::RecordsUnavailable => StatusCode::NOT_FOUND,
            RemovalError::Invalid(_) => StatusCode::BAD_REQUEST,
            RemovalError::DeletionTooLarge => StatusCode::UNPROCESSABLE_ENTITY,
            _ => StatusCode::CONFLICT,
        };
        (
            status,
            Json(RemovalErrorResponse {
                code: error.code().into(),
                message: error.to_string(),
            }),
        )
            .into_response()
    }
}

fn receipt(
    access: MacroUserTeamExtractorV2<
        MemberTeamRole,
        impl EntityAccessService,
        impl MacroAuthorizationService,
    >,
) -> Result<CrmTeamReceipt<MemberTeamRole>, RemovalError> {
    Ok(CrmTeamReceipt::from_team_receipt(
        access.entity_access_receipt,
    )?)
}

/// The team members' mailboxes that share with the team's CRM now, or added
/// records to it before. Admins and owners only.
#[utoipa::path(
    get,
    path = "/crm/shared-mailboxes",
    operation_id = "list_crm_shared_mailboxes",
    responses(
        (status = 200, body = Vec<SharedMailbox>),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 403, body = RemovalErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn shared_mailboxes<
    Removals: MailboxRemovals,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<RemovalRouterState<Removals, Eas, Auth>>,
) -> Result<Json<Vec<SharedMailbox>>, RemovalHttpError> {
    Ok(Json(
        state.removals.shared_mailboxes(&receipt(access)?).await?,
    ))
}

/// Count the companies and people only this mailbox added that nobody has
/// worked on. Read-only. The mailbox's owner, or an admin or owner for any
/// mailbox.
#[utoipa::path(
    post,
    path = "/crm/mailbox-removals/preview",
    operation_id = "preview_crm_mailbox_removal",
    request_body = RemovalPreviewRequest,
    responses(
        (status = 200, body = RemovalPreview),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 403, body = RemovalErrorResponse),
        (status = 404, body = RemovalErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn preview<
    Removals: MailboxRemovals,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<RemovalRouterState<Removals, Eas, Auth>>,
    Json(request): Json<RemovalPreviewRequest>,
) -> Result<Json<RemovalPreview>, RemovalHttpError> {
    Ok(Json(
        state
            .removals
            .preview(&receipt(access)?, request.link_id)
            .await?,
    ))
}

/// Remove the companies and people a preview counted. They go to the CRM
/// Trash for 30 days. An admin's removal from a mailbox that still shares
/// stops it sharing first; its owner must stop sharing themselves. Refused
/// with `removal_preview_stale` when the records changed since the preview.
#[utoipa::path(
    post,
    path = "/crm/mailbox-removals",
    operation_id = "remove_crm_mailbox_records",
    request_body = RemovalCommand,
    responses(
        (status = 200, body = RemovalOutcome),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 403, body = RemovalErrorResponse),
        (status = 404, body = RemovalErrorResponse),
        (status = 409, body = RemovalErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn remove<
    Removals: MailboxRemovals,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<RemovalRouterState<Removals, Eas, Auth>>,
    Json(command): Json<RemovalCommand>,
) -> Result<Json<RemovalOutcome>, RemovalHttpError> {
    Ok(Json(
        state.removals.remove(&receipt(access)?, &command).await?,
    ))
}

/// The CRM Trash, newest first: every removal for an admin or owner, a
/// member's own otherwise.
#[utoipa::path(
    get,
    path = "/crm/trash",
    operation_id = "list_crm_trash",
    responses(
        (status = 200, body = Vec<RecordRemoval>),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 403, body = RemovalErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn trash<
    Removals: MailboxRemovals,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<RemovalRouterState<Removals, Eas, Auth>>,
) -> Result<Json<Vec<RecordRemoval>>, RemovalHttpError> {
    Ok(Json(state.removals.removals(&receipt(access)?).await?))
}

/// One removal in the Trash, with its companies and the people outside them.
#[utoipa::path(
    get,
    path = "/crm/trash/{removal_id}",
    operation_id = "get_crm_trash_removal",
    params(("removal_id" = Uuid, Path, description = "The removal")),
    responses(
        (status = 200, body = RecordRemovalDetail),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 403, body = RemovalErrorResponse),
        (status = 404, body = RemovalErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, fields(removal_id = %removal_id), err)]
pub async fn removal<
    Removals: MailboxRemovals,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<RemovalRouterState<Removals, Eas, Auth>>,
    Path(removal_id): Path<Uuid>,
) -> Result<Json<RecordRemovalDetail>, RemovalHttpError> {
    Ok(Json(
        state
            .removals
            .removal(&receipt(access)?, removal_id)
            .await?,
    ))
}

/// Put records from the Trash back under their own ids: every record of the
/// removal, or the ones named. A company comes back with its people, and a
/// person with their company. A record whose domain or address the CRM holds
/// again is left out: a mailbox removal's leaves the Trash, a deletion's stays
/// in it.
#[utoipa::path(
    post,
    path = "/crm/trash/{removal_id}/restore",
    operation_id = "restore_crm_trash_records",
    params(("removal_id" = Uuid, Path, description = "The removal")),
    request_body = RestoreRequest,
    responses(
        (status = 200, body = RestoreOutcome),
        (status = 400, body = RemovalErrorResponse),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 403, body = RemovalErrorResponse),
        (status = 404, body = RemovalErrorResponse),
        (status = 409, body = RemovalErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, fields(removal_id = %removal_id), err)]
pub async fn restore<
    Removals: MailboxRemovals,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<RemovalRouterState<Removals, Eas, Auth>>,
    Path(removal_id): Path<Uuid>,
    Json(request): Json<RestoreRequest>,
) -> Result<Json<RestoreOutcome>, RemovalHttpError> {
    Ok(Json(
        state
            .removals
            .restore(&receipt(access)?, removal_id, request.records.as_deref())
            .await?,
    ))
}

/// Count what deleting companies and people would take: a company takes its
/// people. Read-only. Only members the team's CRM settings let delete
/// records, admins and owners unless they name owners only. Refused with
/// `deletion_too_large` when the records and the companies' people are more
/// than one deletion takes.
#[utoipa::path(
    post,
    path = "/crm/record-deletions/preview",
    operation_id = "preview_crm_record_deletion",
    request_body = DeletionPreviewRequest,
    responses(
        (status = 200, body = DeletionPreview),
        (status = 400, body = RemovalErrorResponse),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 403, body = RemovalErrorResponse),
        (status = 404, body = RemovalErrorResponse),
        (status = 422, body = RemovalErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn preview_deletion<
    Removals: MailboxRemovals,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<RemovalRouterState<Removals, Eas, Auth>>,
    Json(request): Json<DeletionPreviewRequest>,
) -> Result<Json<DeletionPreview>, RemovalHttpError> {
    Ok(Json(
        state
            .removals
            .preview_deletion(&receipt(access)?, &request.records)
            .await?,
    ))
}

/// Delete the companies and people a preview counted. They go to the CRM
/// Trash for 30 days with their discussions, where whoever may delete records
/// can restore them. Refused with `removal_preview_stale` when the records
/// changed since the preview, and with `confirmation_required` when anything
/// but the person's own session sends it: an agent, a routine, an API key or
/// another service.
/// Answered 503 while other CRM writes hold the records; retry with the same
/// request key.
#[utoipa::path(
    post,
    path = "/crm/record-deletions",
    operation_id = "delete_crm_records",
    request_body = DeletionCommand,
    responses(
        (status = 200, body = DeletionOutcome),
        (status = 400, body = RemovalErrorResponse),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 403, body = RemovalErrorResponse),
        (status = 404, body = RemovalErrorResponse),
        (status = 409, body = RemovalErrorResponse),
        (status = 422, body = RemovalErrorResponse),
        (status = 503, body = model_error_response::ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn delete_records<
    Removals: MailboxRemovals,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    sender: CrmRequestSender<Auth>,
    State(state): State<RemovalRouterState<Removals, Eas, Auth>>,
    Json(command): Json<DeletionCommand>,
) -> Result<Json<DeletionOutcome>, RemovalHttpError> {
    if sender.by_program {
        tracing::warn!("refused a record deletion from a program");
        return Err(RemovalError::ConfirmationRequired.into());
    }
    Ok(Json(
        state.removals.delete(&receipt(access)?, &command).await?,
    ))
}
