#![deny(missing_docs)]
//! The internal route the email service calls to write a reply draft.
use axum::{
    Json, Router,
    extract::{FromRef, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::post,
};
use email_reply_writer_core::{ReplyModel, ReplyWriterService, WriteReplyError, WriteReplyRequest};
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{
    InternalOnly, MacroAuthorizationExtractor, MacroAuthorizationState,
};
use serde::Serialize;
use std::sync::Arc;

/// Error code for a model that wrote nothing usable.
pub const MODEL_REFUSED_CODE: &str = "model_refused";

/// Route state; the model call is composed by the host.
pub struct ReplyWriterRouterState<M, A> {
    service: Arc<ReplyWriterService<M>>,
    authorization: MacroAuthorizationState<A>,
}

impl<M, A> Clone for ReplyWriterRouterState<M, A> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            authorization: self.authorization.clone(),
        }
    }
}

impl<M, A> ReplyWriterRouterState<M, A> {
    /// Attach the use case and the host's authorization service.
    pub fn new(
        service: Arc<ReplyWriterService<M>>,
        authorization: MacroAuthorizationState<A>,
    ) -> Self {
        Self {
            service,
            authorization,
        }
    }
}

impl<M, A> FromRef<ReplyWriterRouterState<M, A>> for MacroAuthorizationState<A> {
    fn from_ref(state: &ReplyWriterRouterState<M, A>) -> Self {
        state.authorization.clone()
    }
}

/// The internal reply route to mount under `/email_reply`. It meters against
/// the acting user, so only services reach it.
pub fn reply_writer_router<M, A>(state: ReplyWriterRouterState<M, A>) -> Router
where
    M: ReplyModel,
    A: MacroAuthorizationService,
{
    Router::new()
        .route("/draft", post(write_reply::<M, A>))
        .with_state(state)
}

#[derive(Serialize)]
struct ErrorBody {
    error: String,
    code: &'static str,
}

/// Write a reply for the acting user who owns the thread.
async fn write_reply<M, A>(
    State(state): State<ReplyWriterRouterState<M, A>>,
    internal: MacroAuthorizationExtractor<A, InternalOnly>,
    Json(request): Json<WriteReplyRequest>,
) -> Result<Response, Response>
where
    M: ReplyModel,
    A: MacroAuthorizationService,
{
    let Some(owner) = internal.authorization.acting_user else {
        // Usage is the owner's: never guess whom to meter it against.
        return Err(StatusCode::BAD_REQUEST.into_response());
    };
    let written = state
        .service
        .write(owner.macro_user_id, request)
        .await
        .map_err(error_response)?;
    Ok(Json(written).into_response())
}

fn error_response(error: WriteReplyError) -> Response {
    match error {
        WriteReplyError::InvalidRequest => StatusCode::BAD_REQUEST.into_response(),
        // 402 with the billing code, or 503: the caller shows the usage limit.
        WriteReplyError::Admission(error) => (*error).into_response(),
        WriteReplyError::Refused => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(ErrorBody {
                error: error.to_string(),
                code: MODEL_REFUSED_CODE,
            }),
        )
            .into_response(),
        WriteReplyError::Model => StatusCode::BAD_GATEWAY.into_response(),
        WriteReplyError::Timeout => StatusCode::GATEWAY_TIMEOUT.into_response(),
    }
}
