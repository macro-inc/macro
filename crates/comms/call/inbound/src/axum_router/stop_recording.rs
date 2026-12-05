//! The owner stopping a live call's recording.

use super::*;
use call_core::models::CallRecordingStopped;

/// Why a program may not stop a recording: whether a call is captured is the
/// owner's own decision, made in the call.
const PROGRAM_STOP_REFUSAL: &str = "An agent's program cannot stop a call's recording. Tell the call's owner to stop it from the call.";

/// Handler for `POST /call/record/{call_id}/recording/stop`. Stops recording
/// and transcribing the rest of a live call; what was recorded so far is kept.
/// Only the call's owner may; stopping again answers with the first stop.
#[utoipa::path(
    post,
    operation_id = "stop_call_recording",
    path = "/call/record/{call_id}/recording/stop",
    params(("call_id" = Uuid, Path, description = "The live call")),
    responses(
        (status = 200, body = CallRecordingStopped),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse, description = "Not the call's owner, or an agent's program"),
        (status = 404, body = ErrorResponse, description = "No live call with this id"),
        (status = 409, body = ErrorResponse, description = "The call isn't recorded"),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all, fields(call.id = %call_id))]
pub async fn stop_recording_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    axum::extract::Path(call_id): axum::extract::Path<Uuid>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    headers: HeaderMap,
) -> Result<Json<CallRecordingStopped>, CallHttpError> {
    if is_program_run(user.authorization.user.attribution(), &headers) {
        return Err(CallError::Forbidden(PROGRAM_STOP_REFUSAL.to_string()).into());
    }
    let stopped = state
        .service
        .stop_call_recording(user.authorization.user.macro_user_id.clone(), call_id)
        .await?;
    Ok(Json(stopped))
}
