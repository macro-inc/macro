use crate::api::context::{ApiContext, AuthorizationService};
use crate::service::starter_docs;
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Json, Response},
};
use macro_authorization_inbound::{MacroAuthorizationExtractor, UserOrInternal};
use shared_types::document_storage_service_internal::{
    InitializeStarterDocsResponse, StarterDocHowToGuide,
};
use shared_types::response::GenericResponse;

pub async fn handler(
    State(state): State<ApiContext>,
    auth: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
) -> Result<Response, Response> {
    let user = auth.authorization.user;
    let organization_id = user.user_context.organization_id.map(i64::from);
    let guide_id = starter_docs::initialize(&state, &user.macro_user_id, organization_id)
        .await
        .map_err(|_| {
            GenericResponse::builder()
                .message("starter document initialization incomplete; retry required")
                .is_error(true)
                .send(StatusCode::INTERNAL_SERVER_ERROR)
        })?;

    Ok(Json(InitializeStarterDocsResponse {
        how_to_guide: Some(StarterDocHowToGuide {
            document_id: guide_id.to_string(),
            document_name: starter_docs::HOW_TO_GUIDE_NAME.to_string(),
        }),
    })
    .into_response())
}
