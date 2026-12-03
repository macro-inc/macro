use std::sync::Arc;

use crate::api::context::{AuthorizationService, EntityAccessService};
use crate::service::conn_gateway::update_live_comment_state;
use axum::{
    Json,
    extract::{Extension, Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use connection_gateway_client::ConnectionGatewayClient;
use entity_access_inbound::axum_extractors::DocumentAccessExtractor;
use macro_db_client::annotations::create_anchor::create_unthreaded_anchor;
use permissions_types::share_permission::access_level::CommentAccessLevel;
use shared_types::{
    annotations::{
        AnnotationIncrementalUpdate,
        create::{CreateUnthreadedAnchorRequest, CreateUnthreadedAnchorResponse},
    },
    document::DocumentBasic,
    response::ErrorResponse,
};
use sqlx::PgPool;
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

use super::annotation_error_response;

#[derive(serde::Deserialize)]
pub struct Params {
    pub document_id: String,
}

/// Creates an unthreaded anchor for a document
/// Attach a discussion through the shared message API.
#[utoipa::path(
        post,
        path = "/annotations/anchors/document/{document_id}",
        params(
            ("document_id" = String, Path, description = "The document id")
        ),
        operation_id = "create_anchor",
        responses(
            (status = 200, body=CreateUnthreadedAnchorResponse),
            (status = 401, body=ErrorResponse),
            (status = 404, body=ErrorResponse),
            (status = 500, body=ErrorResponse),
        )
    )]
#[axum::debug_handler(state = crate::api::context::ApiContext)]
pub async fn create_anchor_handler(
    _access: DocumentAccessExtractor<CommentAccessLevel, EntityAccessService, AuthorizationService>,
    State(db): State<PgPool>,
    State(connection_gateway_client): State<Arc<ConnectionGatewayClient>>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    document_context: Extension<DocumentBasic>,
    Path(Params { document_id }): Path<Params>,
    Json(req): Json<CreateUnthreadedAnchorRequest>,
) -> Result<Response, Response> {
    if document_context.deleted_at.is_some() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                message: "cannot modify deleted document".into(),
            }),
        )
            .into_response());
    }
    let user_id = user.authorization.user.macro_user_id.as_ref();
    let document_id = document_id.as_str();
    match create_unthreaded_anchor(&db, user_id, document_id, req).await {
        Ok(res) => {
            let response: CreateUnthreadedAnchorResponse = res;
            update_live_comment_state(
                &connection_gateway_client,
                document_id,
                AnnotationIncrementalUpdate::CreateUnthreadedAnchor {
                    sender: user_id,
                    document_id,
                    response: &response,
                },
            )
            .await;
            Ok((StatusCode::OK, Json(response)).into_response())
        }
        Err(e) => Err(annotation_error_response(e, "Error creating anchor")),
    }
}
