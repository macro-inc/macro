#[cfg(test)]
mod test;

use ::macro_auth::{
    error::MacroAuthError,
    middleware::decode_jwt::{self, JwtToken, JwtValidationArgs},
};
use rootcause::Report;
use tracing::Level;

use macro_authorization_core::{
    models::{CredentialOrigin, MacroAuthorizationError, ValidatedCredential, ValidatedIdentity},
    ports::JwtValidator,
};

/// JWT validator backed by the shared `macro_auth` validation implementation.
///
/// The adapter delegates all cryptographic and claims validation to
/// [`decode_jwt::handler`] and converts validated token claims into the
/// authorization domain model.
#[derive(Clone)]
pub struct MacroAuthJwtValidator {
    jwt_validation_args: JwtValidationArgs,
}

impl MacroAuthJwtValidator {
    /// Create a validator with resolved Macro authentication configuration.
    pub fn new(jwt_validation_args: JwtValidationArgs) -> Self {
        Self {
            jwt_validation_args,
        }
    }
}

impl JwtValidator for MacroAuthJwtValidator {
    #[tracing::instrument(err(level = Level::DEBUG), skip(self, jwt))]
    fn validate_credential(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        decode_jwt::handler(&self.jwt_validation_args, jwt)
            .map(identity_from_token)
            .map_err(validation_error)
    }

    fn permission_gated(&self, jwt: &str) -> bool {
        claims_permission_gated(jwt)
            && matches!(
                decode_jwt::handler(&self.jwt_validation_args, jwt),
                Ok(JwtToken::MacroApiToken(token)) if token.permission_gated == Some(true)
            )
    }
}

/// The one claim [`claims_permission_gated`] reads.
#[derive(serde::Deserialize)]
struct PermissionGatedClaim {
    #[serde(default)]
    permission_gated: Option<bool>,
}

/// Whether `jwt`'s payload claims `permission_gated`, read without checking
/// its signature. Layers that ask on every request (a person's session never
/// claims it) skip a second signature check and its error log this way; a
/// token that claims it is then verified in full, so a forged claim is no.
fn claims_permission_gated(jwt: &str) -> bool {
    jsonwebtoken::dangerous::insecure_decode::<PermissionGatedClaim>(jwt)
        .is_ok_and(|token| token.claims.permission_gated == Some(true))
}

fn identity_from_token(token: JwtToken) -> ValidatedCredential {
    match token {
        JwtToken::MacroAccessToken(token) => ValidatedCredential {
            origin: CredentialOrigin::Session,
            identity: ValidatedIdentity {
                agent_id: None,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: token.macro_user_id,
                fusion_user_id: token.root_macro_id.unwrap_or(token.fusion_user_id),
                organization_id: token.macro_organization_id,
                permissions: None,
            },
        },
        JwtToken::MacroApiToken(token) => ValidatedCredential {
            // An artifact's credential is scoped even if it signed no scope,
            // so it can never issue a credential.
            origin: if token.agent_scope.is_some() || token.artifact_id.is_some() {
                CredentialOrigin::ScopedMacroApiJwt
            } else {
                CredentialOrigin::MacroApiJwt
            },
            identity: ValidatedIdentity {
                agent_id: token.agent_id.map(bot_id::BotId::new_from_uuid),
                agent_via: token.agent_id.and(token.agent_via),
                routine_id: token.routine_id,
                artifact_id: token.artifact_id,
                user_id: token.macro_user_id,
                fusion_user_id: token.fusion_user_id,
                organization_id: token.macro_organization_id,
                permissions: None,
            },
        },
    }
}

fn validation_error(error: MacroAuthError) -> Report<MacroAuthorizationError> {
    let authorization_error = match &error {
        MacroAuthError::JwtExpired => MacroAuthorizationError::CredentialsExpired,
        _ => MacroAuthorizationError::InvalidCredentials,
    };

    Report::new(error).context(authorization_error)
}
