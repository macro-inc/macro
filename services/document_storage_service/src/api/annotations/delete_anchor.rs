use std::sync::Arc;

use crate::api::context::AuthorizationService;
use crate::api::context::DssAnnotationService;
use crate::service::conn_gateway::update_live_comment_state;
use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use connection_gateway_client::ConnectionGatewayClient;
use shared_types::{
    annotations::{
        AnnotationIncrementalUpdate,
        delete::{DeleteUnthreadedAnchorRequest, DeleteUnthreadedAnchorResponse},
    },
    response::ErrorResponse,
};
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

/// Deletes a highlight and any attached discussion under the annotation policy.
#[utoipa::path(
        delete,
        path = "/annotations/anchors",
        operation_id = "delete_anchor",
        responses(
            (status = 200, body=DeleteUnthreadedAnchorResponse),
            (status = 401, body=ErrorResponse),
            (status = 404, body=ErrorResponse),
            (status = 500, body=ErrorResponse),
        )
    )]
#[axum::debug_handler(state = crate::api::context::ApiContext)]
pub async fn delete_anchor_handler(
    State(service): State<Arc<DssAnnotationService>>,
    State(conn_gateway_client): State<Arc<ConnectionGatewayClient>>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Json(req): Json<DeleteUnthreadedAnchorRequest>,
) -> Result<Response, Response> {
    let user_id = user.authorization.user.macro_user_id.as_ref();
    match service
        .delete(
            &user.authorization.user.macro_user_id,
            user.authorization
                .user
                .user_context
                .organization_id
                .map(i64::from),
            req,
        )
        .await
    {
        Ok(res) => {
            let response: DeleteUnthreadedAnchorResponse = res;
            let document_id = response.document_id.as_str();
            update_live_comment_state(
                &conn_gateway_client,
                document_id,
                AnnotationIncrementalUpdate::DeleteUnthreadedAnchor {
                    sender: user_id,
                    document_id,
                    response: &response,
                },
            )
            .await;
            Ok((StatusCode::OK, Json(response)).into_response())
        }
        Err(e) => Err(messages_inbound::axum_router::MessageHttpError::from(e).into_response()),
    }
}
