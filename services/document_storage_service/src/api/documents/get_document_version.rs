use crate::api::context::{AuthorizationService, EntityAccessService};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use entity_access_core::models::EntityPermission;
use entity_access_inbound::axum_extractors::DocumentAccessExtractor;
use macro_db_client::document::get_document_version;
use macro_db_client::user_document_view_location::get::get_user_document_view_location;
use permissions_types::share_permission::access_level::{AccessLevel, ViewAccessLevel};
use serde::Deserialize;
use shared_types::document::response::{GetDocumentResponse, GetDocumentResponseData};
use shared_types::response::{GenericErrorResponse, GenericResponse};
use sqlx::PgPool;
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

#[derive(Deserialize)]
pub struct Params {
    pub document_id: String,
    pub document_version_id: i64,
}

/// Gets a particular document by its id
#[utoipa::path(
        tag = "document",
        get,
        path = "/documents/{document_id}/{document_version_id}",
        operation_id = "get_document_version",
        params(
            ("document_id" = String, Path, description = "Document ID"),
            ("document_version_id" = i64, Path, description = "Document Version ID")
        ),
        responses(
            (status = 200, body=GetDocumentResponse),
            (status = 401, body=GenericErrorResponse),
            (status = 404, body=GenericErrorResponse),
            (status = 500, body=GenericErrorResponse),
        )
    )]
#[tracing::instrument(skip(db, user, access), fields(user_id=?user.authorization.user.macro_user_id))]
pub async fn handler(
    access: DocumentAccessExtractor<ViewAccessLevel, EntityAccessService, AuthorizationService>,
    State(db): State<PgPool>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Path(Params {
        document_id,
        document_version_id,
    }): Path<Params>,
) -> impl IntoResponse {
    let document_metadata = match get_document_version(&db, &document_id, document_version_id).await
    {
        Ok(document_metadata) => document_metadata,
        Err(e) => {
            tracing::error!(error=?e, document_id=?document_id, document_version_id=?document_version_id, "unable to get document metadata");
            let mut status_code = StatusCode::INTERNAL_SERVER_ERROR;
            if e.to_string()
                .contains("no rows returned by a query that expected to return at least one row")
            {
                status_code = StatusCode::NOT_FOUND;
            }
            return GenericResponse::builder()
                .message("unable to get document")
                .is_error(true)
                .send(status_code);
        }
    };

    let view_location = match get_user_document_view_location(
        &db,
        user.authorization.user.macro_user_id.as_ref(),
        &document_id,
    )
    .await
    {
        Ok(view_location) => view_location,
        Err(e) => {
            tracing::error!(error=?e, "error getting view location");
            return GenericResponse::builder()
                .message("error getting view location")
                .is_error(true)
                .send(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    let user_access_level = match access.entity_access_receipt.entity_permission() {
        EntityPermission::AccessLevel { access_level } => *access_level,
        _ => AccessLevel::View,
    };

    let response_data = GetDocumentResponseData {
        document_metadata,
        user_access_level,
        view_location: view_location.map(|v| v.location),
    };
    GenericResponse::builder()
        .data(&response_data)
        .send(StatusCode::OK)
}
