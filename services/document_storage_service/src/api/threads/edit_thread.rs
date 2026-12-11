use crate::api::context::ApiContext;
use crate::api::context::{AuthorizationService, EntityAccessService};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Json, extract};
use entity_access_core::models::EntityPermission;
use entity_access_inbound::axum_extractors::ProjectBodyAccessLevelExtractorV2;
use entity_access_inbound::axum_extractors::ThreadAccessLevelExtractor;
use macro_db_client::share_permission::edit::edit_thread_permission;
use macro_middleware::cloud_storage::thread::ensure_thread_exists::insert_thread_share_permissions;
use permissions_types::share_permission::access_level::{
    AccessLevel, EditAccessLevel, OwnerAccessLevel,
};
use shared_types::response::{
    ErrorResponse, GenericErrorResponse, GenericSuccessResponse, SuccessResponse,
};
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

#[derive(serde::Deserialize)]
pub struct ThreadParams {
    pub thread_id: String,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PatchThreadRequestV2 {
    /// The new project that the thread will belong to.
    pub project_id: Option<String>,
    /// The share permissions for the thread.
    pub share_permission:
        Option<permissions_types::share_permission::UpdateSharePermissionRequestV2>,
}

/// Edits the share permissions of a thread.
#[utoipa::path(
    tag = "threads",
    patch,
    operation_id="edit_thread_v2",
    path = "/threads/{thread_id}",
    params(
            ("thread_id" = String, Path, description = "thread ID")
    ),
    request_body = PatchThreadRequestV2,
    responses(
            (status = 200, body=SuccessResponse),
            (status = 401, body=GenericErrorResponse),
            (status = 500, body=GenericErrorResponse),
    )
)]
#[tracing::instrument(skip(ctx, user, project, thread_access), fields(user_id=?user.authorization.user.macro_user_id))]
pub async fn edit_thread_handler(
    thread_access: ThreadAccessLevelExtractor<
        OwnerAccessLevel,
        EntityAccessService,
        AuthorizationService,
    >,
    State(ctx): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    extract::Path(ThreadParams { thread_id }): extract::Path<ThreadParams>,
    project: ProjectBodyAccessLevelExtractorV2<
        EditAccessLevel,
        PatchThreadRequestV2,
        EntityAccessService,
        AuthorizationService,
    >,
) -> Result<Response, Response> {
    let req = project.into_inner();

    // A scoped session shares nothing; this route's path can't say whether
    // its body does.
    if let Err(refused) = agent_attribution::context::refuse_sharing(req.share_permission.is_some())
    {
        return Err((
            StatusCode::FORBIDDEN,
            Json(ErrorResponse {
                message: refused.to_string().into(),
            }),
        )
            .into_response());
    }

    // A public link outlasts an account manager's access and reaches anybody.
    if req
        .share_permission
        .as_ref()
        .is_some_and(|share| share.opens_public_link())
    {
        macro_authorization_inbound::refuse_account_manager(&user.authorization.user)
            .map_err(IntoResponse::into_response)?;
    }

    let access_level = match thread_access.entity_access_receipt.entity_permission() {
        EntityPermission::AccessLevel { access_level } => *access_level,
        _ => AccessLevel::Owner,
    };

    if req.project_id.is_some() && access_level != AccessLevel::Owner {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(ErrorResponse {
                message: "you do not have valid permissions to move this item".into(),
            }),
        )
            .into_response());
    }

    if req.share_permission.is_some() && access_level != AccessLevel::Owner {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(ErrorResponse {
                message: "you do not have valid permission to modify share permissions".into(),
            }),
        )
            .into_response());
    }

    if let Some(share_permission) = req.share_permission {
        let thread_uuid = macro_uuid::string_to_uuid(&thread_id).map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                Json(ErrorResponse {
                    message: "invalid thread id".into(),
                }),
            )
                .into_response()
        })?;
        // Synced threads get their share permission on first share; only an
        // owner, authorized above, gets this far.
        let thread_context = insert_thread_share_permissions(&ctx.db, &thread_id)
            .await
            .map_err(|e| {
                tracing::error!(error=?e, "unable to ensure thread share permissions");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ErrorResponse {
                        message: "unable to edit thread".into(),
                    }),
                )
                    .into_response()
            })?;

        let mut tx = ctx.db.begin().await.map_err(|e| {
            tracing::error!(error=?e, "unable to edit thread");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    message: "unable to edit thread".into(),
                }),
            )
                .into_response()
        })?;

        edit_thread_permission(
            &mut tx,
            &thread_uuid,
            &thread_context.share_permission_id,
            &share_permission,
        )
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "unable to update thread share permissions");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    message: "unable to update thread share permissions".into(),
                }),
            )
                .into_response()
        })?;

        tx.commit().await.map_err(|e| {
            tracing::error!(error=?e, "unable to edit thread");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    message: "unable to edit thread".into(),
                }),
            )
                .into_response()
        })?;
    }

    Ok((
        StatusCode::OK,
        Json(SuccessResponse {
            error: false,
            data: GenericSuccessResponse::default(),
        }),
    )
        .into_response())
}
