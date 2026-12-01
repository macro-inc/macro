#[cfg(test)]
mod test;

use rootcause::Report;

use crate::domain::{
    models::{MacroAuthorizationError, ValidatedCredential},
    ports::JwtValidator,
};

/// JWT validator for services that only support internal authorization.
///
/// Every user credential is refused as invalid, so a caller that sends one
/// gets a 401 instead of reaching any handler.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoopMacroAuthJwtValidator;

impl JwtValidator for NoopMacroAuthJwtValidator {
    fn validate_credential(
        &self,
        _jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}
