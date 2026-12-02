//! HTTP response mapping for chat domain errors.
//!
//! Lives in inbound so the domain error type stays transport-free.

#[cfg(test)]
mod test;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use entity_access::domain::models::AccessError;

use ai_chat_core::models::ChatErr;

/// A chat domain error on its way out of an HTTP handler.
#[derive(Debug)]
pub struct ChatApiError(pub ChatErr);

impl std::fmt::Display for ChatApiError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

impl From<ChatErr> for ChatApiError {
    fn from(error: ChatErr) -> Self {
        Self(error)
    }
}

/// The result of a chat HTTP handler.
pub type Result<T, E = ChatApiError> = std::result::Result<T, E>;

impl IntoResponse for ChatApiError {
    fn into_response(self) -> Response {
        let ChatApiError(error) = self;
        let (status, msg) = match &error {
            ChatErr::NotFound => (StatusCode::NOT_FOUND, "Not found"),
            ChatErr::BadRequest(_) => (StatusCode::BAD_REQUEST, "Bad request"),
            ChatErr::Conflict(_) => (StatusCode::CONFLICT, "Conflict"),
            ChatErr::Access(AccessError::Unauthorized) => (StatusCode::FORBIDDEN, "Forbidden"),
            ChatErr::Access(AccessError::UnauthorizedWithMessage(message)) => {
                (StatusCode::FORBIDDEN, *message)
            }
            ChatErr::Access(AccessError::NotFound(_)) => (StatusCode::NOT_FOUND, "Not found"),
            ChatErr::Access(AccessError::BadRequest(_)) => (StatusCode::BAD_REQUEST, "Bad request"),
            ChatErr::Unknown(_) | ChatErr::Access(_) => {
                tracing::error!(error=?error, "chat handler error");
                (StatusCode::INTERNAL_SERVER_ERROR, "Internal server error")
            }
        };

        (status, msg.to_string()).into_response()
    }
}
