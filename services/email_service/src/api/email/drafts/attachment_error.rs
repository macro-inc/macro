use axum::{
    Json,
    http::{StatusCode, header::RETRY_AFTER},
    response::{IntoResponse, Response},
};
use email_core::draft_attachments::AttachmentError;
use shared_types::response::ErrorResponse;

#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct AttachmentApiError(#[from] pub AttachmentError);
impl IntoResponse for AttachmentApiError {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            AttachmentError::ContentTooLarge => {
                return crate::api::email::provider_error::ContentTooLargeResponse::default()
                    .into_response();
            }
            AttachmentError::NotFound => StatusCode::NOT_FOUND,
            AttachmentError::Forbidden => StatusCode::FORBIDDEN,
            AttachmentError::DeliveryConflict => StatusCode::CONFLICT,
            AttachmentError::Invalid(_) => StatusCode::BAD_REQUEST,
            AttachmentError::Reauthorization => StatusCode::CONFLICT,
            AttachmentError::RateLimited { .. } => StatusCode::TOO_MANY_REQUESTS,
            AttachmentError::Infrastructure | AttachmentError::Contended => {
                StatusCode::SERVICE_UNAVAILABLE
            }
        };
        let body = Json(ErrorResponse {
            message: self.to_string().into(),
        });
        // A 409 here means the draft changed under its approval, so a busy
        // inbox answers 503 and says when to retry instead.
        if matches!(self.0, AttachmentError::Contended) {
            return (status, [(RETRY_AFTER, "5")], body).into_response();
        }
        // Whole seconds, rounded up, at least one: a client that retries
        // sooner than the gate's delay is refused again.
        if let AttachmentError::RateLimited { retry_after } = self.0 {
            let seconds = retry_after
                .map_or(1, |delay| delay.as_millis().div_ceil(1_000))
                .max(1);
            return (status, [(RETRY_AFTER, seconds.to_string())], body).into_response();
        }
        (status, body).into_response()
    }
}

#[cfg(test)]
mod test;
