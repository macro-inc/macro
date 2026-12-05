use crate::api::context::{AuthorizationService, EntityAccessService};
use crate::model::response::documents::get::GetDocumentProcessingResultResponse;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use entity_access_inbound::axum_extractors::DocumentAccessExtractor;
use macro_db_client::document::get_document_process_content_from_job_id;
use permissions_types::share_permission::access_level::ViewAccessLevel;
use shared_types::response::GenericErrorResponse;
use shared_types::response::GenericResponse;
use sqlx::PgPool;
use {
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternalService,
};

#[derive(serde::Deserialize)]
pub struct Params {
    pub document_id: String,
    pub job_id: String,
}

/// Fetches the document processing result for a given document id and job id
#[utoipa::path(
        tag = "document",
        get,
        path = "/documents/{document_id}/processing/{job_id}",
        params(
            ("document_id" = String, Path, description = "Document ID"),
            ("job_id" = String, Path, description = "Job ID")
        ),
        responses(
            (status = 200, body=GetDocumentProcessingResultResponse),
            (status = 401, body=GenericErrorResponse),
            (status = 404, body=GenericErrorResponse),
            (status = 500, body=GenericErrorResponse),
        )
    )]
#[tracing::instrument(skip(db, user, _access), fields(actor = tracing::field::Empty))]
pub async fn job_processing_result_handler(
    _access: DocumentAccessExtractor<ViewAccessLevel, EntityAccessService, AuthorizationService>,
    State(db): State<PgPool>,
    user: OptionalMacroAuthorizationExtractor<AuthorizationService, UserOrInternalService>,
    Path(Params {
        document_id,
        job_id,
    }): Path<Params>,
) -> impl IntoResponse {
    if let Some(actor) = user.acting_entity() {
        tracing::Span::current().record("actor", tracing::field::display(actor));
    }

    let processing_result =
        match get_document_process_content_from_job_id(&db, job_id.as_str(), document_id.as_str())
            .await
        {
            Ok(content) => content,
            Err(err) => {
                tracing::error!(error=?err, "unable to get processing result");
                match err {
                    sqlx::Error::RowNotFound => {
                        return GenericResponse::builder()
                            .message("processing result not found")
                            .is_error(true)
                            .send(StatusCode::NOT_FOUND);
                    }
                    _ => {
                        return GenericResponse::builder()
                            .message("unable to get processing result")
                            .is_error(true)
                            .send(StatusCode::INTERNAL_SERVER_ERROR);
                    }
                }
            }
        };

    let response_data = serde_json::json!({
        "result": processing_result,
    });

    GenericResponse::builder()
        .data(&response_data)
        .send(StatusCode::OK)
}
