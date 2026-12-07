//! `MacroTokens` on the connector token (`connector_token`, design D4): an
//! ES256 JWT minted for one Macro user and this deployment's audience, at
//! most 300 s long, signed by a key whose public half is configured here.
//!
//! Macro's own session and API tokens are refused: verifying a session token
//! would need FusionAuth's HS256 secret, which can also forge tokens (CS-37),
//! and an API token has no audience.

#[cfg(test)]
mod test;

use std::sync::Arc;

use connector_core::model::{Caller, Error, MacroUserId};
use connector_core::ports::outbound::{Clock, MacroTokens};
use connector_token::{Verifier, VerifyError};

/// [`MacroTokens`] over a connector-token [`Verifier`] (its issuer, audience
/// and public keys by `kid`), checking times against `clock`.
pub struct ConnectorTokens {
    verifier: Verifier,
    clock: Arc<dyn Clock>,
}

impl ConnectorTokens {
    /// Verifies with `verifier` at `clock`'s time.
    pub fn new(verifier: Verifier, clock: Arc<dyn Clock>) -> Self {
        ConnectorTokens { verifier, clock }
    }
}

impl std::fmt::Debug for ConnectorTokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectorTokens")
            .field("verifier", &self.verifier)
            .finish_non_exhaustive()
    }
}

impl MacroTokens for ConnectorTokens {
    fn verify(&self, bearer: &str) -> Result<MacroUserId, Error> {
        self.verify_caller(bearer).map(|caller| caller.user)
    }

    /// Every refusal is `Invalid`; the span records only its kind.
    fn verify_caller(&self, bearer: &str) -> Result<Caller, Error> {
        let claims = self
            .verifier
            .verify(bearer, self.clock.now())
            .map_err(|refusal| {
                tracing::info!(refusal = ?refusal, "connector token refused");
                match refusal {
                    VerifyError::Expired => Error::Invalid("the connector token is expired".into()),
                    _ => Error::Invalid("the connector token is invalid".into()),
                }
            })?;
        Ok(Caller {
            user: claims.sub,
            agent_id: claims.agent_id,
            routine_id: claims.routine_id,
            token_id: Some(claims.jti),
        })
    }
}
