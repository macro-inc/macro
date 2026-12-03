//! Issues short-lived assertions for the analytics proxy's macrod log intake.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, State},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::post,
};
use harness_id::HarnessId;
use harnesses_core::ports::HarnessRepo;
use hosted_runtimes_core::ids::ComputerId;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::Serialize;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::axum::HarnessOnly,
    macro_authorization_inbound::axum::MacroAuthorizationExtractor,
    macro_authorization_inbound::axum::MacroAuthorizationState,
};

use crate::config::Environment;

const ISSUER: &str = "agent-harness-service";
const AUDIENCE: &str = "macrod-telemetry";
const LIFETIME_SECONDS: u64 = 900;

#[cfg(test)]
mod test;

struct Signer {
    key: EncodingKey,
    header: Header,
    environment: Environment,
}

#[derive(Serialize)]
struct Claims {
    iss: &'static str,
    aud: &'static str,
    env: String,
    harness_id: HarnessId,
    #[serde(skip_serializing_if = "Option::is_none")]
    computer_id: Option<ComputerId>,
    iat: u64,
    nbf: u64,
    exp: u64,
    jti: macro_uuid::Uuid,
}

#[derive(Serialize)]
struct Assertion {
    token: String,
    expires_in: u64,
}

impl Signer {
    fn new(pem: &str, key_id: &str, environment: Environment) -> anyhow::Result<Self> {
        anyhow::ensure!(
            (1..=32).contains(&key_id.len())
                && key_id.bytes().all(|byte| byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'_' | b'-')),
            "MACROD_TELEMETRY_SIGNING_KEY_ID is missing or invalid",
        );
        let mut header = Header::new(Algorithm::EdDSA);
        header.kid = Some(key_id.to_owned());
        Ok(Self {
            key: EncodingKey::from_ed_pem(pem.as_bytes()).map_err(|_| {
                tracing::error!(
                    error_class = "invalid_signing_key",
                    "macrod telemetry issuer configuration failed"
                );
                anyhow::anyhow!("invalid Ed25519 PKCS#8 signing key")
            })?,
            header,
            environment,
        })
    }

    fn sign(
        &self,
        harness_id: HarnessId,
        computer_id: Option<ComputerId>,
    ) -> jsonwebtoken::errors::Result<Assertion> {
        let now = jsonwebtoken::get_current_timestamp();
        let claims = Claims {
            iss: ISSUER,
            aud: AUDIENCE,
            env: self.environment.to_string(),
            harness_id,
            computer_id: computer_id.filter(|id| !id.as_uuid().is_nil()),
            iat: now,
            nbf: now,
            exp: now + LIFETIME_SECONDS,
            jti: macro_uuid::Uuid::new_v4(),
        };
        let token = jsonwebtoken::encode(&self.header, &claims, &self.key)?;
        Ok(Assertion {
            token,
            expires_in: LIFETIME_SECONDS,
        })
    }
}

struct Issuer<R> {
    signer: Signer,
    harnesses: R,
}

enum IssueError {
    HarnessMissing,
    Unavailable,
}

impl<R: HarnessRepo> Issuer<R> {
    async fn issue(&self, id: HarnessId) -> Result<Assertion, IssueError> {
        if id.as_uuid().is_nil() {
            return Err(IssueError::HarnessMissing);
        }
        let harness = self
            .harnesses
            .get_harness(id)
            .await
            .map_err(|_| {
                tracing::error!(
                    error_class = "harness_lookup",
                    "macrod telemetry assertion unavailable"
                );
                IssueError::Unavailable
            })?
            .ok_or(IssueError::HarnessMissing)?;
        self.signer.sign(id, harness.computer_id).map_err(|_| {
            tracing::error!(
                error_class = "signing",
                "macrod telemetry assertion unavailable"
            );
            IssueError::Unavailable
        })
    }
}

struct RouteState<R, A> {
    issuer: Arc<Issuer<R>>,
    auth: MacroAuthorizationState<A>,
}

impl<R, A> Clone for RouteState<R, A> {
    fn clone(&self) -> Self {
        Self {
            issuer: self.issuer.clone(),
            auth: self.auth.clone(),
        }
    }
}

impl<R, A> FromRef<RouteState<R, A>> for MacroAuthorizationState<A> {
    fn from_ref(state: &RouteState<R, A>) -> Self {
        state.auth.clone()
    }
}

pub(crate) fn router<R: HarnessRepo, A: MacroAuthorizationService>(
    pem: Option<&str>,
    key_id: Option<&str>,
    environment: Environment,
    harnesses: R,
    auth: MacroAuthorizationState<A>,
) -> anyhow::Result<Router> {
    let Some(pem) = pem.filter(|pem| !pem.trim().is_empty()) else {
        return Ok(Router::new());
    };
    let issuer = Arc::new(Issuer {
        signer: Signer::new(pem, key_id.unwrap_or_default(), environment)?,
        harnesses,
    });
    Ok(Router::new()
        .route("/runtime/telemetry-assertion", post(assertion))
        .with_state(RouteState { issuer, auth }))
}

async fn assertion<R: HarnessRepo, A: MacroAuthorizationService>(
    State(state): State<RouteState<R, A>>,
    caller: MacroAuthorizationExtractor<A, HarnessOnly>,
) -> Result<impl IntoResponse, StatusCode> {
    let token = state
        .issuer
        .issue(caller.authorization.harness_id)
        .await
        .map_err(|error| match error {
            IssueError::HarnessMissing => StatusCode::UNAUTHORIZED,
            IssueError::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        })?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(token)))
}
