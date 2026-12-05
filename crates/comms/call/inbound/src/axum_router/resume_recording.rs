//! The owner resuming a live call's stopped recording.

use super::*;
use call_core::models::CallRecordingResumed;

/// Why a program may not resume a recording: whether a call is captured is
/// the owner's own decision, made in the call.
const PROGRAM_RESUME_REFUSAL: &str = "An agent's program cannot resume a call's recording. Tell the call's owner to resume it from the call.";

/// Handler for `POST /call/record/{call_id}/recording/resume`. Resumes
/// recording and transcribing a live call its owner stopped, from now on, in
/// a new part; what was said while it was stopped stays out of the record.
/// Only the call's owner may; resuming again answers with the same resume.
#[utoipa::path(
    post,
    operation_id = "resume_call_recording",
    path = "/call/record/{call_id}/recording/resume",
    params(("call_id" = Uuid, Path, description = "The live call")),
    responses(
        (status = 200, body = CallRecordingResumed),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse, description = "Not the call's owner, or an agent's program"),
        (status = 404, body = ErrorResponse, description = "No live call with this id"),
        (status = 409, body = ErrorResponse, description = "The call isn't recorded, its recording was never stopped, or a stop or resume is under way"),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all, fields(call.id = %call_id))]
pub async fn resume_recording_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    axum::extract::Path(call_id): axum::extract::Path<Uuid>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    headers: HeaderMap,
) -> Result<Json<CallRecordingResumed>, CallHttpError> {
    if is_program_run(user.authorization.user.attribution(), &headers) {
        return Err(CallError::Forbidden(PROGRAM_RESUME_REFUSAL.to_string()).into());
    }
    let resumed = state
        .service
        .resume_call_recording(user.authorization.user.macro_user_id.clone(), call_id)
        .await?;
    Ok(Json(resumed))
}
