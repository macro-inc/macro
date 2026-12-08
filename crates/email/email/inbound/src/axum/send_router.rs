use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::post,
};
use axum_extra::extract::Cached;
use model_error_response::ErrorResponse;
use thiserror::Error;
use {
    macro_authorization_core::models::CredentialAttribution,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::UserOrInternal, macro_authorization_inbound::is_agent_run,
};

use email_core::{models::EmailErr, ports::EmailService};

use super::{
    api_types::{SendMessageRequest, SendMessageResponse},
    axum_impls::{EmailLinkExtractor, MultiEmailLinkExtractor},
    previews_router::EmailRouterState,
};

/// Create the send router with a `POST /` handler.
pub fn send_router<S, T, Auth>() -> Router<S>
where
    S: Send + Sync + Clone + 'static,
    T: EmailService,
    Auth: MacroAuthorizationService,
    EmailRouterState<T>: axum::extract::FromRef<S>,
    MacroAuthorizationState<Auth>: axum::extract::FromRef<S>,
{
    Router::new().route("/", post(send_message_handler::<T, Auth>))
}

#[cfg(test)]
mod test;

/// Why an agent's program may not send this way: a person has to see an
/// email before it leaves, as with the `SendEmail` tool.
pub const PROGRAM_SEND_REFUSAL: &str = "An agent's program cannot send email without the user seeing it first. In an agent session, present it with execution.reviews.create({kind: 'email', ...}) and return the review's reference. In a channel or document thread, write the email out, ask whether to send it, and only after the user replies approving it call macro.email.sendConfirmed (or EmailMessage.forwardConfirmed, EmailDraft.send, EmailDraft.schedule) with their reply quoted in userConfirmation.";

/// Refuse a send from an agent's program (see [`is_agent_run`]) that does
/// not quote the user's approval. A person in the app sends from the
/// composer, which is their confirmation; a route that takes no
/// `confirmation` refuses every program.
pub fn refuse_program_send(
    attribution: CredentialAttribution,
    headers: &HeaderMap,
    confirmation: Option<&str>,
) -> Result<(), SendMessageError> {
    let confirmed = confirmation.is_some_and(|quote| !quote.trim().is_empty());
    if is_agent_run(attribution, headers) && !confirmed {
        return Err(SendMessageError::ConfirmationRequired);
    }
    Ok(())
}

/// Errors from the send message handler.
#[derive(Debug, Error)]
pub enum SendMessageError {
    /// Validation error (bad request).
    #[error("{0}")]
    Validation(String),
    /// Not found.
    #[error("{0}")]
    NotFound(String),
    /// An agent's program asked to send without the user seeing the email.
    #[error("{PROGRAM_SEND_REFUSAL}")]
    ConfirmationRequired,
    /// The inbox is busy; the same request succeeds once it settles.
    #[error("{0}")]
    Conflict(String),
    /// The lexical service could not render the Markdown body.
    #[error("Failed to render the email body")]
    BodyRender(EmailErr),
    /// Internal error.
    #[error("Internal error")]
    Internal(EmailErr),
}

impl IntoResponse for SendMessageError {
    fn into_response(self) -> axum::response::Response {
        if matches!(
            self,
            SendMessageError::Internal(_) | SendMessageError::BodyRender(_)
        ) {
            tracing::error!(error=?self, "send message error");
        }

        let status = match &self {
            SendMessageError::Validation(_) => StatusCode::BAD_REQUEST,
            SendMessageError::NotFound(_) => StatusCode::NOT_FOUND,
            SendMessageError::ConfirmationRequired => StatusCode::FORBIDDEN,
            SendMessageError::Conflict(_) => StatusCode::CONFLICT,
            SendMessageError::BodyRender(_) => StatusCode::BAD_GATEWAY,
            SendMessageError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };

        let message = self.to_string();
        (
            status,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response()
    }
}

impl From<EmailErr> for SendMessageError {
    fn from(err: EmailErr) -> Self {
        match &err {
            EmailErr::MessageNotFound(_) => SendMessageError::NotFound(err.to_string()),
            EmailErr::DraftGenerationConflict(_)
            | EmailErr::MessageAlreadySent(_)
            | EmailErr::InvalidDraft(_)
            | EmailErr::MessageDeliveryConflict(_)
            | EmailErr::CannotReplyToDraft
            | EmailErr::Base64DecodeError(_)
            | EmailErr::Utf8Error(_)
            | EmailErr::InvalidSender
            | EmailErr::UnverifiedSendingAlias { .. }
            | EmailErr::SendAsPermissionRequired => SendMessageError::Validation(err.to_string()),
            EmailErr::Contended => SendMessageError::Conflict(err.to_string()),
            EmailErr::BodyRenderFailed(_) => SendMessageError::BodyRender(err),
            _ => SendMessageError::Internal(err),
        }
    }
}

/// Send a message.
#[utoipa::path(
    post,
    tag = "Messages",
    path = "/email/messages",
    operation_id = "send_message",
    request_body = SendMessageRequest,
    responses(
        (status = 201, body = SendMessageResponse),
        (status = 400, body = ErrorResponse),
        (status = 403, body = ErrorResponse, description = "An agent's program asked to send; it must go through a review or a confirmed send"),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 502, body = ErrorResponse, description = "The Markdown body could not be rendered"),
    )
)]
#[tracing::instrument(
    err,
    skip(state, headers, link, accessible_inboxes, authorization, body)
)]
pub async fn send_message_handler<T: EmailService, Auth: MacroAuthorizationService>(
    State(state): State<EmailRouterState<T>>,
    Cached(EmailLinkExtractor(link, _)): Cached<EmailLinkExtractor<T, Auth>>,
    Cached(MultiEmailLinkExtractor(accessible_inboxes, _)): Cached<
        MultiEmailLinkExtractor<T, Auth>,
    >,
    Cached(authorization): Cached<MacroAuthorizationExtractor<Auth, UserOrInternal>>,
    headers: HeaderMap,
    Json(body): Json<SendMessageRequest>,
) -> Result<impl IntoResponse, SendMessageError> {
    refuse_program_send(
        authorization.authorization.user.attribution(),
        &headers,
        None,
    )?;
    let mut input = body.into_domain()?;
    // Attribute the send to the authenticated caller, who is not necessarily
    // the link owner (delegated inboxes).
    input.actor = Some(authorization.authorization.user.macro_user_id.clone());
    let created = state
        .inner
        .send_message(&link, &accessible_inboxes, input)
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(SendMessageResponse {
            message: created.into(),
        }),
    ))
}
