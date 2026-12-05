//! Axum router for the user language endpoints.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, State},
    http::StatusCode,
    response::IntoResponse,
    routing::get,
};
use model_error_response::ErrorResponse;
use model_user::UserLanguage;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::UserOrInternal,
};

use user_language_core::{models::UserLanguageError, ports::UserLanguageService};

/// Router state for the user language endpoints.
pub struct UserLanguageRouterState<S, Auth> {
    service: Arc<S>,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<S, Auth> Clone for UserLanguageRouterState<S, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<S: UserLanguageService, Auth> UserLanguageRouterState<S, Auth> {
    /// Create router state from a shared service and authorization state.
    pub fn new(service: Arc<S>, authorization_state: MacroAuthorizationState<Auth>) -> Self {
        Self {
            service,
            authorization_state,
        }
    }
}

impl<S, Auth> FromRef<UserLanguageRouterState<S, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &UserLanguageRouterState<S, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// Build the user language router.
///
/// Routes:
/// - `GET /language` — the caller's language.
/// - `PUT /language` — set or clear the caller's language.
pub fn user_language_router<S, Auth, T>(state: UserLanguageRouterState<S, Auth>) -> Router<T>
where
    S: UserLanguageService,
    Auth: MacroAuthorizationService,
    T: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/language",
            get(get_user_language_handler::<S, Auth>).put(put_user_language_handler::<S, Auth>),
        )
        .with_state(state)
}

/// Get the caller's interface language.
#[utoipa::path(
    get,
    tag = "user",
    operation_id = "get_user_language",
    path = "/user/language",
    responses(
        (status = 200, body = UserLanguage),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_user_language_handler<S, Auth>(
    State(state): State<UserLanguageRouterState<S, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
) -> Result<Json<UserLanguage>, UserLanguageApiError>
where
    S: UserLanguageService,
    Auth: MacroAuthorizationService,
{
    let language = state
        .service
        .get_language(&user.authorization.user.macro_user_id)
        .await?;
    Ok(Json(UserLanguage { language }))
}

/// Set the caller's interface language, or clear it to follow their team's,
/// else their browser's.
#[utoipa::path(
    put,
    tag = "user",
    operation_id = "put_user_language",
    path = "/user/language",
    request_body = UserLanguage,
    responses(
        (status = 204, description = "Language updated"),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn put_user_language_handler<S, Auth>(
    State(state): State<UserLanguageRouterState<S, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Json(body): Json<UserLanguage>,
) -> Result<StatusCode, UserLanguageApiError>
where
    S: UserLanguageService,
    Auth: MacroAuthorizationService,
{
    state
        .service
        .set_language(&user.authorization.user.macro_user_id, body.language)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// HTTP response mapping for user language use-case errors.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct UserLanguageApiError(#[from] UserLanguageError);

impl IntoResponse for UserLanguageApiError {
    fn into_response(self) -> axum::response::Response {
        let Self(error) = self;
        let (status_code, message) = match &error {
            UserLanguageError::UserNotFound => (StatusCode::NOT_FOUND, error.to_string()),
            UserLanguageError::Internal(_) => {
                tracing::error!(error=?error, "user language internal server error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal server error".to_string(),
                )
            }
        };
        (
            status_code,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response()
    }
}
