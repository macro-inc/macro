//! `MacroTokens` on Macro's own JWT verification (`macro_auth`), exactly as
//! Macro's services verify a login token (`decode_jwt`): an HS256 access token
//! from FusionAuth, or an RS256 Macro API token (`kid: macro`, users and
//! agents acting for them).

#[cfg(test)]
mod test;

use connector_core::model::{Error, MacroUserId};
use connector_core::ports::outbound::MacroTokens;
use macro_auth::error::MacroAuthError;
use macro_auth::middleware::decode_jwt::{self, JwtToken, JwtValidationArgs};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;

/// [`MacroTokens`] with Macro's signing keys. The binary builds the
/// [`JwtValidationArgs`] with `JwtValidationArgs::new_with_secret_manager`,
/// which reads `AUDIENCE`, `ISSUER`, `MACRO_API_TOKEN_ISSUER`, `JWT_SECRET_KEY`
/// and `MACRO_API_TOKEN_PUBLIC_KEY`, as every Macro service does.
#[derive(Clone)]
pub struct JwtMacroTokens {
    args: JwtValidationArgs,
}

impl JwtMacroTokens {
    /// Verifies with `args`.
    pub fn new(args: JwtValidationArgs) -> Self {
        JwtMacroTokens { args }
    }
}

impl MacroTokens for JwtMacroTokens {
    /// Every refusal (bad signature, audience or issuer, expired, malformed,
    /// no usable user ID) is `Invalid`.
    fn verify(&self, bearer: &str) -> Result<MacroUserId, Error> {
        let token = decode_jwt::handler(&self.args, bearer).map_err(|e| match e {
            MacroAuthError::JwtExpired => Error::Invalid("the Macro token is expired".into()),
            _ => Error::Invalid("the Macro token is invalid".into()),
        })?;

        let user_id = match &token {
            JwtToken::MacroAccessToken(claims) => claims.macro_user_id.as_str(),
            JwtToken::MacroApiToken(claims) => claims.macro_user_id.as_str(),
        };
        MacroUserIdStr::parse_from_str(user_id)
            .map(CowLike::into_owned)
            .map_err(|_| Error::Invalid("the Macro token names no valid user".into()))
    }
}
