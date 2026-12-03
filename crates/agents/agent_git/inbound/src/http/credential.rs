//! Who a git request comes from.

use axum::{
    extract::{FromRef, FromRequestParts},
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use axum_extra::headers::{Authorization, HeaderMapExt, authorization::Basic};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationRejection,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
    macro_authorization_inbound::UserOnly,
};

use agent_git_core::models::{CloneToken, GitCredential, RepoToken};

/// Realm git shows when it asks for credentials.
pub(crate) const BASIC_CHALLENGE: &str = "Basic realm=\"Macro agent workspace\"";

/// HTTP Basic (password = repo token or clone token, username ignored),
/// else a Macro user
/// credential (session cookie, bearer JWT, or `x-macro-user-api-key`).
pub struct GitCredentialExtractor<Auth> {
    /// The caller.
    pub credential: GitCredential,
    _authorization: std::marker::PhantomData<fn() -> Auth>,
}

/// Why no credential was established.
pub enum GitCredentialRejection {
    /// Nothing presented: challenge so git asks for credentials.
    Missing,
    /// A Macro credential failed.
    Macro(MacroAuthorizationRejection),
}

impl IntoResponse for GitCredentialRejection {
    fn into_response(self) -> Response {
        match self {
            GitCredentialRejection::Missing => (
                StatusCode::UNAUTHORIZED,
                [(header::WWW_AUTHENTICATE, BASIC_CHALLENGE)],
                "authentication required\n",
            )
                .into_response(),
            GitCredentialRejection::Macro(rejection) => rejection.into_response(),
        }
    }
}

impl<State, Auth> FromRequestParts<State> for GitCredentialExtractor<Auth>
where
    MacroAuthorizationState<Auth>: FromRef<State>,
    Auth: MacroAuthorizationService,
    State: Send + Sync + 'static,
{
    type Rejection = GitCredentialRejection;

    async fn from_request_parts(parts: &mut Parts, state: &State) -> Result<Self, Self::Rejection> {
        if let Some(Authorization(basic)) = parts.headers.typed_get::<Authorization<Basic>>() {
            let password = basic.password().to_owned();
            let credential = if CloneToken::claims(&password) {
                GitCredential::CloneToken(
                    CloneToken::parse(password).map_err(|_| GitCredentialRejection::Missing)?,
                )
            } else {
                GitCredential::RepoToken(
                    RepoToken::parse(password).map_err(|_| GitCredentialRejection::Missing)?,
                )
            };
            return Ok(Self {
                credential,
                _authorization: std::marker::PhantomData,
            });
        }

        let user =
            OptionalMacroAuthorizationExtractor::<Auth, UserOnly>::from_request_parts(parts, state)
                .await
                .map_err(GitCredentialRejection::Macro)?
                .authorization
                .ok_or(GitCredentialRejection::Missing)?;

        Ok(Self {
            credential: GitCredential::User(user.macro_user_id),
            _authorization: std::marker::PhantomData,
        })
    }
}
