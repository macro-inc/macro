use crate::api::context::{ApiContext, AuthorizationService};
use crate::api::email::backfill::get::job_error_response;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Json, Response};
use email_core::backfill_jobs::BackfillJobAccess;
use email_types::email::service::backfill::BackfillJob;
use sqlx::types::Uuid;
use utoipa::ToSchema;
use {
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

/// The response returned from the get backfill job endpoint
#[derive(Debug, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct GetBackfillJobResponse {
    pub job: BackfillJob,
}

/// Get a backfill job.
pub async fn handler(
    State(ctx): State<ApiContext>,
    _: MacroAuthorizationExtractor<AuthorizationService, InternalOnly>,
    Path(job_id): Path<Uuid>,
) -> Result<Response, Response> {
    let job = ctx
        .backfill_jobs
        .get(job_id, BackfillJobAccess::Internal)
        .await
        .map_err(job_error_response)?;

    Ok(Json(GetBackfillJobResponse { job }).into_response())
}
