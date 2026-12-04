//! The owner discarding a live call's recording.

use super::*;
use crate::domain::models::CallRecordingDiscarded;

/// Why a program may not discard a recording: whether a call is captured,
/// and what of it is kept, is the owner's own decision, made in the call.
const PROGRAM_DISCARD_REFUSAL: &str = "An agent's program cannot discard a call's recording. Tell the call's owner to discard it from the call.";

/// Handler for `POST /call/record/{call_id}/recording/discard`. Stops
/// recording and transcribing a live call and deletes everything recorded
/// and transcribed so far, so none of it is kept or shared. The owner may
/// resume it afterwards, from then on. Only the call's owner may;
/// discarding again answers with the first discard.
#[utoipa::path(
    post,
    operation_id = "discard_call_recording",
    path = "/call/record/{call_id}/recording/discard",
    params(("call_id" = Uuid, Path, description = "The live call")),
    responses(
        (status = 200, body = CallRecordingDiscarded),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse, description = "Not the call's owner, or an agent's program"),
        (status = 404, body = ErrorResponse, description = "No live call with this id"),
        (status = 409, body = ErrorResponse, description = "The call isn't recorded, or a stop, discard or resume is under way"),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all, fields(call.id = %call_id))]
pub async fn discard_recording_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    axum::extract::Path(call_id): axum::extract::Path<Uuid>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    headers: HeaderMap,
) -> Result<Json<CallRecordingDiscarded>, CallError> {
    if is_program_run(user.authorization.user.attribution(), &headers) {
        return Err(CallError::Forbidden(PROGRAM_DISCARD_REFUSAL.to_string()));
    }
    let discarded = state
        .service
        .discard_call_recording(user.authorization.user.macro_user_id.clone(), call_id)
        .await?;
    Ok(Json(discarded))
}
