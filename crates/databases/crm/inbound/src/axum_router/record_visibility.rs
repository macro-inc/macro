//! Read or change whether a company or person is private or shared with the team.

use super::{CrmHttpError, CrmRouterState};
use crate::axum_extractors::{
    CrmCompanyAccessLevelExtractor, CrmContactAccessLevelExtractor, as_sender,
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use crm_core::{
    model::CrmError,
    record_visibility::{
        PrivateRecordEligibility, RecordVisibility, RecordVisibilityApi, RecordVisibilityView,
    },
};
use entity_access_core::{
    models::{EditAccessLevel, ViewAccessLevel},
    ports::EntityAccessService,
};
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// Who sees a CRM record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum CrmRecordVisibility {
    /// Every teammate with CRM access.
    Team,
    /// Only its owner.
    Private,
}

impl From<RecordVisibility> for CrmRecordVisibility {
    fn from(visibility: RecordVisibility) -> Self {
        match visibility {
            RecordVisibility::Team => Self::Team,
            RecordVisibility::Private => Self::Private,
        }
    }
}

impl From<CrmRecordVisibility> for RecordVisibility {
    fn from(visibility: CrmRecordVisibility) -> Self {
        match visibility {
            CrmRecordVisibility::Team => Self::Team,
            CrmRecordVisibility::Private => Self::Private,
        }
    }
}

/// Whether the caller could make a record private, and if not, why. It
/// names no one else involved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum CrmPrivateRecordEligibility {
    /// The caller added the record, or only their email found it.
    Eligible,
    /// A person under a private company: the company decides who sees them.
    Inherited,
    /// Teammates' email or private people are part of the record.
    SharedWithOthers,
    /// The caller neither added the record nor contributed its email.
    NoOwnershipEvidence,
}

impl From<PrivateRecordEligibility> for CrmPrivateRecordEligibility {
    fn from(eligibility: PrivateRecordEligibility) -> Self {
        match eligibility {
            PrivateRecordEligibility::Eligible => Self::Eligible,
            PrivateRecordEligibility::Inherited => Self::Inherited,
            PrivateRecordEligibility::SharedWithOthers => Self::SharedWithOthers,
            PrivateRecordEligibility::NoOwnershipEvidence => Self::NoOwnershipEvidence,
        }
    }
}

/// A record's visibility, as the caller may act on it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CrmRecordVisibilityResponse {
    /// Who sees the record. A person under a private company is private.
    pub visibility: CrmRecordVisibility,
    /// Whether the caller could make the record private. Only when
    /// `authoring`: it rests on records and mail the caller may not see.
    pub eligibility: Option<CrmPrivateRecordEligibility>,
    /// Whether the caller may change any record's visibility: private records
    /// are on for them, and the request is their own, not a program's acting
    /// for them.
    pub authoring: bool,
}

impl From<RecordVisibilityView> for CrmRecordVisibilityResponse {
    fn from(view: RecordVisibilityView) -> Self {
        Self {
            visibility: view.visibility.into(),
            eligibility: view.eligibility.map(Into::into),
            authoring: view.authoring,
        }
    }
}

/// Make a record private, or share it with the team again.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetCrmRecordVisibilityRequest {
    /// The visibility to give the record.
    pub visibility: CrmRecordVisibility,
}

/// Why a visibility change was refused.
#[derive(Debug, Serialize, ToSchema)]
pub struct CrmRecordVisibilityErrorResponse {
    /// A stable code: `private_records_unavailable` (private records are off
    /// for the caller, or a program asked), `private_records_availability_unknown`
    /// (that couldn't be checked; try again), or the reason the record can't be
    /// made private: `inherited`, `shared_with_others` or
    /// `no_ownership_evidence`.
    pub code: String,
    /// What happened, for people.
    pub message: String,
}

/// HTTP response mapping for a visibility change: refusals carry a code, so
/// the app doesn't read them as a lost record.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct RecordVisibilityHttpError(#[from] CrmError);

impl IntoResponse for RecordVisibilityHttpError {
    fn into_response(self) -> Response {
        let (status, code) = match self.0 {
            CrmError::PrivateRecordsUnavailable => {
                (StatusCode::FORBIDDEN, "private_records_unavailable")
            }
            CrmError::PrivateRecordsAvailabilityUnknown => (
                StatusCode::SERVICE_UNAVAILABLE,
                "private_records_availability_unknown",
            ),
            CrmError::PrivateRecordRefused(eligibility) => (
                StatusCode::CONFLICT,
                match eligibility {
                    PrivateRecordEligibility::Eligible => "eligible",
                    PrivateRecordEligibility::Inherited => "inherited",
                    PrivateRecordEligibility::SharedWithOthers => "shared_with_others",
                    PrivateRecordEligibility::NoOwnershipEvidence => "no_ownership_evidence",
                },
            ),
            error => return CrmHttpError::from(error).into_response(),
        };
        (
            status,
            Json(CrmRecordVisibilityErrorResponse {
                code: code.into(),
                message: self.0.to_string(),
            }),
        )
            .into_response()
    }
}

/// Read whether a company is private, and whether the caller could make it so.
#[utoipa::path(
    get,
    path = "/crm/companies/{company_id}/visibility",
    operation_id = "get_crm_company_visibility",
    params(("company_id" = Uuid, Path, description = "The company to read")),
    responses(
        (status = 200, body = CrmRecordVisibilityResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 503, body = CrmRecordVisibilityErrorResponse, description = "Whether private records are on for the caller couldn't be checked (`private_records_availability_unknown`); try again"),
    ),
)]
#[tracing::instrument(skip_all, err, fields(%company_id))]
pub async fn get_company_handler<
    C: RecordVisibilityApi,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: CrmCompanyAccessLevelExtractor<ViewAccessLevel, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Path(company_id): Path<Uuid>,
) -> Result<Json<CrmRecordVisibilityResponse>, RecordVisibilityHttpError> {
    let view = as_sender(
        access.by_program,
        state.service.company_visibility(&access.receipt),
    )
    .await?;
    Ok(Json(view.into()))
}

/// Make a company private, or share it with the team again. Only someone
/// who added the company, or whose email alone found it, may make it private,
/// and only its owner may share it again; its people follow it. Idempotent.
#[utoipa::path(
    put,
    path = "/crm/companies/{company_id}/visibility",
    operation_id = "set_crm_company_visibility",
    params(("company_id" = Uuid, Path, description = "The company to change")),
    request_body = SetCrmRecordVisibilityRequest,
    responses(
        (status = 200, body = CrmRecordVisibilityResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = CrmRecordVisibilityErrorResponse, description = "Private records are off for the caller, or a program asked (`private_records_unavailable`)"),
        (status = 404, body = ErrorResponse),
        (status = 409, body = CrmRecordVisibilityErrorResponse, description = "The company can't be made private (`shared_with_others`, `no_ownership_evidence`)"),
        (status = 500, body = ErrorResponse),
        (status = 503, body = ErrorResponse, description = "Another change to the team's records held the lock, or whether private records are on for the caller couldn't be checked (`private_records_availability_unknown`); try again"),
    ),
)]
#[tracing::instrument(skip_all, err, fields(%company_id, to = ?req.visibility))]
pub async fn set_company_handler<
    C: RecordVisibilityApi,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: CrmCompanyAccessLevelExtractor<EditAccessLevel, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Path(company_id): Path<Uuid>,
    Json(req): Json<SetCrmRecordVisibilityRequest>,
) -> Result<Json<CrmRecordVisibilityResponse>, RecordVisibilityHttpError> {
    refuse_programs(access.by_program)?;
    let view = state
        .service
        .set_company_visibility(&access.receipt, req.visibility.into())
        .await?;
    Ok(Json(view.into()))
}

/// Read whether a person is private, and whether the caller could make them so.
#[utoipa::path(
    get,
    path = "/crm/contacts/{contact_id}/visibility",
    operation_id = "get_crm_contact_visibility",
    params(("contact_id" = Uuid, Path, description = "The contact to read")),
    responses(
        (status = 200, body = CrmRecordVisibilityResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 503, body = CrmRecordVisibilityErrorResponse, description = "Whether private records are on for the caller couldn't be checked (`private_records_availability_unknown`); try again"),
    ),
)]
#[tracing::instrument(skip_all, err, fields(%contact_id))]
pub async fn get_contact_handler<
    C: RecordVisibilityApi,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: CrmContactAccessLevelExtractor<ViewAccessLevel, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Path(contact_id): Path<Uuid>,
) -> Result<Json<CrmRecordVisibilityResponse>, RecordVisibilityHttpError> {
    let view = as_sender(
        access.by_program,
        state.service.contact_visibility(&access.receipt),
    )
    .await?;
    Ok(Json(view.into()))
}

/// Make a person private, or share them with the team again, under the same
/// rules as a company. A person under a private company follows the company
/// (`inherited`). Idempotent.
#[utoipa::path(
    put,
    path = "/crm/contacts/{contact_id}/visibility",
    operation_id = "set_crm_contact_visibility",
    params(("contact_id" = Uuid, Path, description = "The contact to change")),
    request_body = SetCrmRecordVisibilityRequest,
    responses(
        (status = 200, body = CrmRecordVisibilityResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = CrmRecordVisibilityErrorResponse, description = "Private records are off for the caller, or a program asked (`private_records_unavailable`)"),
        (status = 404, body = ErrorResponse),
        (status = 409, body = CrmRecordVisibilityErrorResponse, description = "The person can't change visibility (`inherited`, `shared_with_others`, `no_ownership_evidence`)"),
        (status = 500, body = ErrorResponse),
        (status = 503, body = ErrorResponse, description = "Another change to the team's records held the lock, or whether private records are on for the caller couldn't be checked (`private_records_availability_unknown`); try again"),
    ),
)]
#[tracing::instrument(skip_all, err, fields(%contact_id, to = ?req.visibility))]
pub async fn set_contact_handler<
    C: RecordVisibilityApi,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: CrmContactAccessLevelExtractor<EditAccessLevel, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Path(contact_id): Path<Uuid>,
    Json(req): Json<SetCrmRecordVisibilityRequest>,
) -> Result<Json<CrmRecordVisibilityResponse>, RecordVisibilityHttpError> {
    refuse_programs(access.by_program)?;
    let view = state
        .service
        .set_contact_visibility(&access.receipt, req.visibility.into())
        .await?;
    Ok(Json(view.into()))
}

/// Only the person decides who sees a record, never a program or a service
/// acting with their access.
fn refuse_programs(by_program: bool) -> Result<(), RecordVisibilityHttpError> {
    if by_program {
        tracing::warn!("refused a visibility change from a program");
        return Err(CrmError::PrivateRecordsUnavailable.into());
    }
    Ok(())
}
