//! Authenticated project-template REST adapter.
use crate::{
    api::{ApiContext, context::AuthorizationService},
    service::project_templates::{self as application_service, service},
};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use entity_registry_inbound::CreationPrincipalExtractor;
use serde::Deserialize;
use shared_types::response::ErrorResponse;
use utoipa::ToSchema;
use uuid::Uuid;
use {
    ::project_templates_core::CreateProjectTemplateRequest, ::project_templates_core::Error,
    ::project_templates_core::ProjectTemplate,
    ::project_templates_core::UpdateProjectTemplateRequest,
    ::project_templates_core::application::ApplyRequest,
    ::project_templates_core::application::ApplyResponse,
};
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

pub fn router() -> Router<ApiContext> {
    Router::new()
        .route(
            "/",
            get(list_project_templates).post(create_project_template),
        )
        .route("/apply", axum::routing::post(apply_project_template))
        .route(
            "/capture/{initiative_id}",
            axum::routing::post(capture_project_template),
        )
        .route(
            "/{id}",
            get(get_project_template)
                .put(update_project_template)
                .delete(delete_project_template),
        )
}

#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct ApiError(#[from] Error);
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            Error::NotFound => StatusCode::NOT_FOUND,
            Error::Forbidden => StatusCode::FORBIDDEN,
            Error::Conflict => StatusCode::CONFLICT,
            Error::Invalid => StatusCode::BAD_REQUEST,
            Error::Internal(_) => {
                tracing::error!(error = %self.0, "project template operation failed");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (
            status,
            Json(ErrorResponse {
                message: self.0.to_string().into(),
            }),
        )
            .into_response()
    }
}

#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct ApplyApiError(#[from] application_service::ApplyError);

impl IntoResponse for ApplyApiError {
    fn into_response(self) -> Response {
        match self.0 {
            application_service::ApplyError::Template(error) => ApiError(error).into_response(),
            application_service::ApplyError::Application(error) => {
                let status = match error {
                    ::project_templates_core::application::Error::Invalid => {
                        StatusCode::BAD_REQUEST
                    }
                    ::project_templates_core::application::Error::Conflict => StatusCode::CONFLICT,
                    ::project_templates_core::application::Error::NotAdmitted => {
                        StatusCode::NOT_FOUND
                    }
                    ::project_templates_core::application::Error::Port(_) => {
                        StatusCode::INTERNAL_SERVER_ERROR
                    }
                };
                if status == StatusCode::INTERNAL_SERVER_ERROR {
                    tracing::error!(%error, "project template application failed");
                }
                (
                    status,
                    Json(ErrorResponse {
                        message: error.to_string().into(),
                    }),
                )
                    .into_response()
            }
        }
    }
}

#[utoipa::path(post, path = "/project_templates/apply", tag = "project_templates", request_body = ApplyRequest, responses((status = 200, body = ApplyResponse), (status = 400, body = ErrorResponse), (status = 403, body = ErrorResponse), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse)))]
#[tracing::instrument(skip_all, fields(template_id = %request.template_id, creation_id = %request.creation_id), err)]
pub(crate) async fn apply_project_template(
    State(ctx): State<ApiContext>,
    principal: CreationPrincipalExtractor<AuthorizationService>,
    Json(request): Json<ApplyRequest>,
) -> Result<Json<ApplyResponse>, ApplyApiError> {
    Ok(Json(
        application_service::apply(
            ctx.db.clone(),
            &ctx.project_template_applications,
            ctx.whole_day_dates.as_ref(),
            &ctx.initiative_service,
            &ctx.documents_state,
            &principal.principal,
            request,
        )
        .await?,
    ))
}
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListProjectTemplatesQuery {
    pub team_id: Option<Uuid>,
    /// Continue after the final ID of the previous page (100 records per page).
    pub after: Option<Uuid>,
}

#[derive(Deserialize, ToSchema)]
pub struct DeleteProjectTemplateQuery {
    pub revision: i64,
}

#[utoipa::path(get, path = "/project_templates", tag = "project_templates", params(("teamId" = Option<Uuid>, Query), ("after" = Option<Uuid>, Query)), responses((status = 200, body = Vec<ProjectTemplate>), (status = 403, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err)]
pub(crate) async fn list_project_templates(
    State(ctx): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Query(query): Query<ListProjectTemplatesQuery>,
) -> Result<Json<Vec<ProjectTemplate>>, ApiError> {
    Ok(Json(
        service(ctx.db.clone())
            .list(
                user.authorization.user.macro_user_id.as_ref(),
                query.team_id,
                query.after,
            )
            .await?,
    ))
}

#[utoipa::path(get, path = "/project_templates/{id}", tag = "project_templates", params(("id" = Uuid, Path)), responses((status = 200, body = ProjectTemplate), (status = 404, body = ErrorResponse)))]
#[tracing::instrument(skip_all, fields(template_id = %id), err)]
pub(crate) async fn get_project_template(
    State(ctx): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Path(id): Path<Uuid>,
) -> Result<Json<ProjectTemplate>, ApiError> {
    Ok(Json(
        service(ctx.db.clone())
            .get(user.authorization.user.macro_user_id.as_ref(), id)
            .await?,
    ))
}

#[utoipa::path(post, path = "/project_templates", tag = "project_templates", request_body = CreateProjectTemplateRequest, responses((status = 201, body = ProjectTemplate), (status = 400, body = ErrorResponse), (status = 403, body = ErrorResponse), (status = 409, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err)]
pub(crate) async fn create_project_template(
    State(ctx): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Json(input): Json<CreateProjectTemplateRequest>,
) -> Result<(StatusCode, Json<ProjectTemplate>), ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(
            service(ctx.db.clone())
                .create(user.authorization.user.macro_user_id.as_ref(), input)
                .await?,
        ),
    ))
}

#[utoipa::path(put, path = "/project_templates/{id}", tag = "project_templates", params(("id" = Uuid, Path)), request_body = UpdateProjectTemplateRequest, responses((status = 200, body = ProjectTemplate), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse)))]
#[tracing::instrument(skip_all, fields(template_id = %id), err)]
pub(crate) async fn update_project_template(
    State(ctx): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Path(id): Path<Uuid>,
    Json(input): Json<UpdateProjectTemplateRequest>,
) -> Result<Json<ProjectTemplate>, ApiError> {
    Ok(Json(
        service(ctx.db.clone())
            .update(user.authorization.user.macro_user_id.as_ref(), id, input)
            .await?,
    ))
}

#[utoipa::path(delete, path = "/project_templates/{id}", tag = "project_templates", params(("id" = Uuid, Path), ("revision" = i64, Query)), responses((status = 204), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse)))]
#[tracing::instrument(skip_all, fields(template_id = %id), err)]
pub(crate) async fn delete_project_template(
    State(ctx): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Path(id): Path<Uuid>,
    Query(query): Query<DeleteProjectTemplateQuery>,
) -> Result<StatusCode, ApiError> {
    service(ctx.db.clone())
        .delete(
            user.authorization.user.macro_user_id.as_ref(),
            id,
            query.revision,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Time zone for calendar-day capture.
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CaptureProjectTemplateRequest {
    /// IANA time zone.
    pub time_zone: String,
}

#[utoipa::path(post, path = "/project_templates/capture/{initiative_id}", tag = "project_templates", params(("initiative_id" = Uuid, Path)), request_body = CaptureProjectTemplateRequest, responses((status = 200, body = ::project_templates_core::ProjectTemplateConfiguration), (status = 400, body = ErrorResponse), (status = 401, body = ErrorResponse), (status = 404, body = ErrorResponse)))]
#[tracing::instrument(skip_all, fields(initiative_id = %initiative_id), err)]
pub(crate) async fn capture_project_template(
    State(ctx): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Path(initiative_id): Path<Uuid>,
    Json(input): Json<CaptureProjectTemplateRequest>,
) -> Result<Json<::project_templates_core::ProjectTemplateConfiguration>, ApiError> {
    use {
        entity_access_core::models::EntityType, entity_access_core::models::ViewAccessLevel,
        entity_access_core::ports::EntityAccessService,
    };
    let receipt = ctx
        .entity_access_service
        .generate_entity_access_receipt::<ViewAccessLevel>(
            &user.authorization.user.macro_user_id,
            None,
            &initiative_id.to_string(),
            EntityType::Initiative,
        )
        .await
        .map_err(|error| match error {
            entity_access_core::models::AccessError::Unauthorized => Error::NotFound,
            other => Error::Internal(rootcause::Report::new(other).into_dynamic()),
        })?;
    let source = application_service::CaptureSource {
        initiative: &ctx.initiative_service,
        documents: &ctx.documents_state,
        properties: &ctx.properties_service,
        access: &ctx.entity_access_service,
    };
    Ok(Json(
        ::project_templates_core::capture::Service(source)
            .capture(receipt, &input.time_zone)
            .await?,
    ))
}
