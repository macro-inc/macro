use std::collections::HashSet;

use axum::{
    Json,
    extract::{FromRef, FromRequestParts},
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response},
};
use shared_types::response::ErrorResponse;
use sqlx::PgPool;
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::UserOrInternal,
};

use crate::api::context::AuthorizationService;

/// An authorized user and their current database-backed permissions.
pub(crate) struct DbPermissionsExtractor {
    pub(crate) authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    pub(crate) permissions: HashSet<String>,
}

impl<S> FromRequestParts<S> for DbPermissionsExtractor
where
    S: Send + Sync + 'static,
    PgPool: FromRef<S>,
    MacroAuthorizationState<AuthorizationService>: FromRef<S>,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let authorization =
            MacroAuthorizationExtractor::<AuthorizationService, UserOrInternal>::from_request_parts(
                parts, state,
            )
                .await
                .map_err(IntoResponse::into_response)?;
        let db = PgPool::from_ref(state);
        let permissions = macro_db_client::user::get_permissions::get_user_permissions(
            &db,
            &authorization.authorization.user.user_context.user_id,
        )
        .await
        .map_err(|error| {
            tracing::error!(
                error = ?error,
                fusionauth_user_id = %authorization.authorization.user.user_context.fusion_user_id,
                "unable to get user permissions"
            );
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    message: "internal error".into(),
                }),
            )
                .into_response()
        })?;

        Ok(Self {
            authorization,
            permissions,
        })
    }
}
