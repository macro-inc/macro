#![deny(missing_docs)]
//! Part of `agent_correlation`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Optional attribution extraction and request-scoped propagation.

use agent_attribution::{
    Cascade, CascadePath,
    context::{Attribution, RoutineRun, SharingRefused},
    scope::{SessionScope, SignedScope},
};
use agent_correlation_core::{Correlation, CorrelationError, CorrelationRepository, validate};
use axum::{
    Json,
    extract::{FromRef, FromRequestParts, Request, State},
    http::{StatusCode, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use macro_auth::{
    credential::CredentialKind,
    macro_api_token::{MacroApiToken, RoutineCascade},
    middleware::decode_jwt::{JwtToken, JwtValidationArgs},
};
use serde::Serialize;
use std::sync::Arc;
use tracing::Instrument;
use uuid::Uuid;

/// Resources used exclusively for verifying optional attribution.
#[derive(Clone)]
pub struct CorrelationState {
    /// Existing JWT verifier configuration.
    pub jwt: JwtValidationArgs,
    /// Primary-database mapping lookup.
    pub repository: Arc<dyn CorrelationRepository>,
}

impl CorrelationState {
    /// Compose attribution validation from a mapping lookup (the primary
    /// database's, in services) and an existing verifier.
    pub fn new(repository: impl CorrelationRepository + 'static, jwt: JwtValidationArgs) -> Self {
        Self {
            jwt,
            repository: Arc::new(repository),
        }
    }
}

/// Optional signed invocation attribution. It grants no authorization.
pub struct AgentCorrelationExtractor(pub Option<Uuid>, pub Option<agent_attribution::AgentVerb>);

impl<S: Send + Sync> FromRequestParts<S> for AgentCorrelationExtractor
where
    CorrelationState: FromRef<S>,
{
    type Rejection = CorrelationRejection;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let state = CorrelationState::from_ref(state);
        let tokens = verified_api_tokens(parts, &state.jwt)?;
        other_tokens_scope(Some(&state), &tokens.others, parts).await?;
        let token = tokens.authenticating;
        checked_signed_scope(token.as_ref(), parts)?;
        let correlation = accept_correlation(&state, token.as_ref()).await?;
        if let Some((_, correlation)) = correlation
            && let Some(scope) = correlation.scope
            && !scope.allows(parts.method.as_str(), parts.uri.path())
        {
            return Err(CorrelationRejection(CorrelationError::OutOfScope));
        }
        let id = correlation.map(|(id, _)| id);
        Ok(Self(id, id.and_then(|_| sdk_verb(parts))))
    }
}

/// The request's Macro API tokens whose signatures verify, as
/// [`macro_auth::credential::request_credential`] reads them: the one the
/// request authenticates with, if it is one, and every other the request
/// carries. A request is held to every scope any of them is in, so sending
/// an unscoped token beside a scoped one gains nothing. Tokens of different
/// users, or credentials that can't be told apart, are refused.
struct VerifiedTokens {
    authenticating: Option<MacroApiToken>,
    others: Vec<MacroApiToken>,
}

fn verified_api_tokens(
    parts: &mut Parts,
    jwt: &JwtValidationArgs,
) -> Result<VerifiedTokens, CorrelationRejection> {
    let credential = macro_auth::credential::request_credential(parts)
        .map_err(|_| CorrelationRejection(CorrelationError::ConflictingCredentials))?;
    let authenticating_token = match &credential.kind {
        CredentialKind::UserToken { token, .. } => Some(token.as_str()),
        _ => None,
    };
    let mut verified = VerifiedTokens {
        authenticating: None,
        others: Vec::new(),
    };
    let mut users: Vec<String> = Vec::new();
    // Authentication remains the route's responsibility. Public webhooks and
    // non-Macro credentials may share the listener; only a verified Macro
    // JWT can introduce attribution, never an unsigned header or claim. A
    // token that doesn't verify (expired, or another kind of bearer) signs
    // nothing.
    for token in &credential.user_tokens {
        match macro_auth::middleware::decode_jwt::handler(jwt, token) {
            Ok(JwtToken::MacroApiToken(decoded)) => {
                users.push(decoded.macro_user_id.clone());
                if Some(token.as_str()) == authenticating_token {
                    verified.authenticating = Some(decoded);
                } else {
                    verified.others.push(decoded);
                }
            }
            Ok(JwtToken::MacroAccessToken(decoded)) => users.push(decoded.macro_user_id),
            Err(_) => {}
        }
    }
    users.sort();
    users.dedup();
    if users.len() > 1 {
        tracing::warn!(
            tokens = credential.user_tokens.len(),
            "refused a request carrying tokens of different users"
        );
        return Err(CorrelationRejection(
            CorrelationError::ConflictingCredentials,
        ));
    }
    Ok(verified)
}

/// The narrower of two scopes: the reads-only ones (a routine dry run's, a
/// page's at "Can view") are narrowest, then a generation session's, then a
/// page's at "Can use", then a run's that sends nothing.
fn narrowest(first: Option<SessionScope>, second: Option<SessionScope>) -> Option<SessionScope> {
    let rank = |scope: SessionScope| match scope {
        SessionScope::DryRun => 0,
        SessionScope::ArtifactView => 1,
        SessionScope::Generation => 2,
        SessionScope::ArtifactUse => 3,
        SessionScope::NoSend => 4,
    };
    match (first, second) {
        (Some(first), Some(second)) => Some(if rank(second) < rank(first) {
            second
        } else {
            first
        }),
        (first, second) => first.or(second),
    }
}

/// Hold the request to the scopes the tokens beside the authenticating one
/// sign or are stored with (`state`, when there is a database to look their
/// correlations up in), and name the narrowest of them.
async fn other_tokens_scope(
    state: Option<&CorrelationState>,
    others: &[MacroApiToken],
    parts: &Parts,
) -> Result<Option<SessionScope>, CorrelationRejection> {
    let mut scope = None;
    for token in others {
        let signed = checked_signed_scope(Some(token), parts)?;
        scope = narrowest(scope, signed.known());
        let Some(state) = state else {
            continue;
        };
        if let Some((_, correlation)) = accept_correlation(state, Some(token)).await?
            && let Some(stored) = correlation.scope
        {
            if !stored.allows(parts.method.as_str(), parts.uri.path()) {
                return Err(CorrelationRejection(CorrelationError::OutOfScope));
            }
            scope = narrowest(scope, Some(stored));
        }
    }
    Ok(scope)
}

/// The scope `token` signs. An artifact's credential that signs no scope is
/// held to reads, as a scope this build doesn't know is.
fn signed_scope(token: &MacroApiToken) -> SignedScope {
    match SignedScope::from_claim(token.agent_scope.as_deref()) {
        SignedScope::Unscoped if token.artifact_id.is_some() => SignedScope::Unknown,
        scope => scope,
    }
}

/// The scope `token` signs, or a refusal when the request is outside it. The
/// signature is the claim's authority, so this needs no lookup.
fn checked_signed_scope(
    token: Option<&MacroApiToken>,
    parts: &Parts,
) -> Result<SignedScope, CorrelationRejection> {
    let scope = token.map_or(SignedScope::Unscoped, signed_scope);
    if !scope.allows(parts.method.as_str(), parts.uri.path()) {
        tracing::warn!(
            ?scope,
            method = %parts.method,
            agent_correlation_id = ?token.and_then(|token| token.agent_correlation_id),
            agent_session_id = ?token.and_then(|token| token.agent_session_id),
            artifact_id = ?token.and_then(|token| token.artifact_id),
            "refused a request outside its credential's signed scope"
        );
        return Err(CorrelationRejection(CorrelationError::OutOfScope));
    }
    Ok(scope)
}

/// The SDK's display verb. Callers read it only after the correlation that
/// makes it meaningful has been validated; an unknown value is absent.
fn sdk_verb(parts: &Parts) -> Option<agent_attribution::AgentVerb> {
    parts
        .headers
        .get("x-macro-sdk-verb")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
}

/// Validate the token's correlation claim against its agent session.
async fn accept_correlation(
    state: &CorrelationState,
    token: Option<&MacroApiToken>,
) -> Result<Option<(Uuid, Correlation)>, CorrelationRejection> {
    let Some((id, agent)) =
        token.and_then(|token| Some((token.agent_correlation_id?, token.agent_id)))
    else {
        return Ok(None);
    };
    let correlation = validate(state.repository.as_ref(), id, agent)
        .await
        .map_err(CorrelationRejection)?;
    tracing::info!(agent_correlation_id = %id, agent_session_id = %correlation.session_id, "accepted agent attribution");
    Ok(Some((id, correlation)))
}

#[derive(Serialize)]
struct ErrorBody {
    message: String,
}

/// A client-safe attribution failure, separate from authorization failures.
#[derive(Debug)]
pub struct CorrelationRejection(CorrelationError);

impl IntoResponse for CorrelationRejection {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            CorrelationError::MissingAgent | CorrelationError::ConflictingCredentials => {
                StatusCode::BAD_REQUEST
            }
            CorrelationError::NotFound => StatusCode::NOT_FOUND,
            CorrelationError::AgentMismatch | CorrelationError::OutOfScope => StatusCode::FORBIDDEN,
            CorrelationError::Unavailable(error) => {
                tracing::error!(?error, "agent correlation lookup failed");
                StatusCode::SERVICE_UNAVAILABLE
            }
        };
        (
            status,
            Json(ErrorBody {
                message: self.0.to_string(),
            }),
        )
            .into_response()
    }
}

/// The 403 a request that refused a sharing change answers with.
fn sharing_refused_response() -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(ErrorBody {
            message: SharingRefused.to_string(),
        }),
    )
        .into_response()
}

/// Run a request's handling, and answer [`SharingRefused`] (403) when it
/// refused a sharing change and failed. The writes that grant access refuse
/// deep inside services, whose callers turn the refusal into errors of their
/// own; this keeps the answer the same on every route. A request that
/// refused a change and still succeeded keeps its answer.
pub async fn answer_sharing_refusals<F: Future<Output = Response>>(handling: F) -> Response {
    let (response, refused) =
        agent_attribution::context::recording_sharing_refusals(handling).await;
    let status = response.status();
    if refused && (status.is_client_error() || status.is_server_error()) {
        return sharing_refused_response();
    }
    response
}

/// Validate before invoking any handler, then isolate attribution to this request:
/// the code-mode correlation and the signed routine a request acts for.
/// A request that refused a sharing change and failed is answered 403
/// ([`answer_sharing_refusals`]).
pub fn propagate(
    state: State<CorrelationState>,
    request: Request,
    next: Next,
) -> impl Future<Output = Response> + Send {
    propagate_request(state, request, next)
}

async fn propagate_request(
    State(state): State<CorrelationState>,
    request: Request,
    next: Next,
) -> Response {
    let (mut parts, body) = request.into_parts();
    let tokens = match verified_api_tokens(&mut parts, &state.jwt) {
        Ok(tokens) => tokens,
        Err(rejection) => return rejection.into_response(),
    };
    let others_scope = match other_tokens_scope(Some(&state), &tokens.others, &parts).await {
        Ok(scope) => scope,
        Err(rejection) => return rejection.into_response(),
    };
    let token = tokens.authenticating;
    let program = token.as_ref().is_some_and(|token| {
        token.agent_id.is_some() || token.routine_id.is_some() || token.artifact_id.is_some()
    });
    let signed = match checked_signed_scope(token.as_ref(), &parts) {
        Ok(signed) => signed,
        Err(rejection) => return rejection.into_response(),
    };
    let correlation = match accept_correlation(&state, token.as_ref()).await {
        Ok(correlation) => correlation,
        Err(error) => return error.into_response(),
    };
    // A session minted with a scope makes only the requests inside it, on
    // every service that accepts its credential. The harness signs the same
    // scope, so this refuses only a credential that doesn't sign one.
    if let Some((id, correlation)) = correlation
        && let Some(scope) = correlation.scope
        && !scope.allows(parts.method.as_str(), parts.uri.path())
    {
        tracing::warn!(
            scope = scope.as_str(),
            method = %parts.method,
            agent_correlation_id = %id,
            agent_session_id = %correlation.session_id,
            "refused a request outside its session's scope"
        );
        return CorrelationRejection(CorrelationError::OutOfScope).into_response();
    }
    let correlation_id = correlation.map(|(id, _)| id);
    let artifact_id = token.as_ref().and_then(|token| token.artifact_id);
    // Handlers read the scope stored with the correlation, else the one the
    // credential signs (the harness signs the stored one).
    // The routine claim needs no lookup: the token's signature is its authority.
    let attribution = Attribution {
        correlation_id,
        routine_id: token.as_ref().and_then(|token| token.routine_id),
        routine_run: token
            .as_ref()
            .and_then(MacroApiToken::routine_run)
            .map(|run| RoutineRun {
                routine_id: run.routine_id,
                run_id: run.run_id,
                root_id: run.root_id,
                step: run.step,
            }),
        cascade: token
            .as_ref()
            .and_then(|token| token.routine_cascade.as_ref())
            .and_then(signed_cascade),
        program,
        session_id: correlation.map(|(_, correlation)| correlation.session_id),
        scope: narrowest(
            correlation
                .and_then(|(_, correlation)| correlation.scope)
                .or(signed.known()),
            others_scope,
        ),
        verb: correlation_id.and_then(|_| sdk_verb(&parts)),
    };
    let handling = answer_sharing_refusals(next.run(Request::from_parts(parts, body)));
    agent_attribution::context::scope_attribution(attribution, handling)
        .instrument(tracing::info_span!(
            "agent_sdk_request",
            agent_correlation_id = correlation_id.map(|id| id.to_string()),
            routine_id = attribution.routine_id.map(|id| id.to_string()),
            routine_run_id = attribution.routine_run.map(|run| run.run_id.to_string()),
            routine_cascade_id = attribution.cascade.map(|cascade| cascade.id.to_string()),
            routine_cascade_depth = attribution.cascade.map(|cascade| cascade.depth()),
            artifact_id = artifact_id.map(|id| id.to_string()),
        ))
        .await
}

/// The signed `routine_cascade` claim as a [`Cascade`]. A claim whose path is
/// empty or longer than a stamp can hold is dropped and logged, never
/// trusted.
pub fn signed_cascade(claim: &RoutineCascade) -> Option<Cascade> {
    match CascadePath::new(&claim.path) {
        Ok(path) => Some(Cascade {
            id: claim.id,
            run_id: claim.run_id,
            path,
        }),
        Err(error) => {
            tracing::warn!(
                routine_cascade_id = %claim.id,
                routine_run_id = %claim.run_id,
                error = %error,
                "dropped a malformed routine cascade claim"
            );
            None
        }
    }
}

/// The scope check for a service with no database to look a correlation up
/// in: refuse a request outside the scope its credential signs before any
/// handler runs. Install it wherever a code-mode credential is accepted and
/// [`propagate`] is not.
pub fn enforce_signed_scope(
    state: State<JwtValidationArgs>,
    request: Request,
    next: Next,
) -> impl Future<Output = Response> + Send {
    enforce_signed_scope_request(state, request, next)
}

async fn enforce_signed_scope_request(
    State(jwt): State<JwtValidationArgs>,
    request: Request,
    next: Next,
) -> Response {
    let (mut parts, body) = request.into_parts();
    let tokens = match verified_api_tokens(&mut parts, &jwt) {
        Ok(tokens) => tokens,
        Err(rejection) => return rejection.into_response(),
    };
    if let Err(rejection) = other_tokens_scope(None, &tokens.others, &parts).await {
        return rejection.into_response();
    }
    let token = tokens.authenticating;
    if let Err(rejection) = checked_signed_scope(token.as_ref(), &parts) {
        return rejection.into_response();
    }
    next.run(Request::from_parts(parts, body)).await
}

/// For a service no session scope may reach at all, such as one that fetches
/// whatever its caller names: refuse every request carrying a verified token
/// that signs a scope, a newer one included, before any handler runs.
/// Requests with no Macro API token are the route's own to authenticate.
pub fn refuse_signed_scopes(
    state: State<JwtValidationArgs>,
    request: Request,
    next: Next,
) -> impl Future<Output = Response> + Send {
    refuse_signed_scopes_request(state, request, next)
}

async fn refuse_signed_scopes_request(
    State(jwt): State<JwtValidationArgs>,
    request: Request,
    next: Next,
) -> Response {
    let (mut parts, body) = request.into_parts();
    let tokens = match verified_api_tokens(&mut parts, &jwt) {
        Ok(tokens) => tokens,
        Err(rejection) => return rejection.into_response(),
    };
    // Every verified token the request carries, so an unscoped one beside a
    // scoped one gains nothing.
    for token in tokens.authenticating.iter().chain(&tokens.others) {
        let scope = signed_scope(token);
        if scope != SignedScope::Unscoped {
            tracing::warn!(
                ?scope,
                method = %parts.method,
                agent_correlation_id = ?token.agent_correlation_id,
                "refused a scoped credential at a service no scope reaches"
            );
            return CorrelationRejection(CorrelationError::OutOfScope).into_response();
        }
    }
    next.run(Request::from_parts(parts, body)).await
}

#[cfg(test)]
mod test;
