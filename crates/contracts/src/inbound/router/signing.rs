//! The routes the holder of a signing link uses. No Macro account is
//! involved: the link's secret, sent in a header, is the credential.

use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::{FromRequestParts, Path, Request, State};
use axum::http::header::{CONTENT_TYPE, USER_AGENT};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use ip_extractor::ClientIp;
use rate_limit::inbound::{RateLimitExtractable, RateLimitExtractor};
use rate_limit::{RateLimitConfig, RateLimitKey, RateLimitService};
use uuid::Uuid;

use super::SIGNING_LINK_HEADER;
use super::error::{ApiError, ErrorResponse};
use super::packets::{PDF_CONTENT_TYPE, PdfBytes, ReasonBody};
use crate::domain::models::{ClientTrace, DocumentId, SigningInput};
use crate::domain::ports::ContractsError;
use crate::domain::service::ContractsService;
use crate::domain::views::SigningSession;

/// Longest user agent kept on a certificate.
const MAX_USER_AGENT: usize = 400;

/// The signing link's secret, from its header.
pub(super) struct LinkSecret(String);

impl<S: Send + Sync> FromRequestParts<S> for LinkSecret {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .headers
            .get(SIGNING_LINK_HEADER)
            .and_then(|value| value.to_str().ok())
            .map(|value| Self(value.to_owned()))
            .ok_or(ApiError(ContractsError::LinkUnavailable))
    }
}

/// Where the request came from, for the certificate. Either part may be
/// unknown; signing does not depend on them.
pub(super) struct Trace(ClientTrace);

impl<S: Send + Sync> FromRequestParts<S> for Trace {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let user_agent = user_agent(&parts.headers);
        let ip_address = ClientIp::from_request_parts(parts, state)
            .await
            .ok()
            .map(|client| client.origin_ip().to_string());
        Ok(Self(ClientTrace {
            user_agent,
            ip_address,
        }))
    }
}

fn user_agent(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(USER_AGENT)?.to_str().ok()?;
    Some(value.chars().take(MAX_USER_AGENT).collect())
}

/// Requests one network address may make to the signing routes. A signer
/// reads each page of each document, so the budget is generous; it exists to
/// keep one address from hammering the routes.
pub(super) struct SigningBudget(Option<ClientIp>);

impl<S: Send + Sync> RateLimitExtractable<S> for SigningBudget {
    fn config() -> RateLimitConfig {
        RateLimitConfig {
            max_count: 1200,
            window: Duration::from_mins(10),
        }
    }

    fn key(&self) -> RateLimitKey {
        let builder = RateLimitKey::builder(&"per-ip-contracts-signing");
        match &self.0 {
            Some(client) => builder.append(&client.origin_ip()).finish(),
            // Requests whose address is unknown share one budget.
            None => builder.finish(),
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for SigningBudget {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Ok(Self(ClientIp::from_request_parts(parts, state).await.ok()))
    }
}

/// Count the request against its address's budget before it runs.
pub(super) async fn limit<Limiter>(
    _permit: RateLimitExtractor<SigningBudget, Limiter>,
    request: Request,
    next: Next,
) -> Response
where
    Limiter: RateLimitService + Clone + Send + Sync + 'static,
{
    next.run(request).await
}

/// The service behind the signing routes.
type Service = State<Arc<ContractsService>>;

#[utoipa::path(get, tag = "contracts", operation_id = "get_contract_signing_session", path = "/contracts/signing/session",
    params(("x-macro-signing-link" = String, Header, description = "The signing link's secret")),
    responses((status = 200, body = SigningSession), (status = 404, body = ErrorResponse), (status = 429)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn session(
    State(service): Service,
    LinkSecret(secret): LinkSecret,
) -> Result<Json<SigningSession>, ApiError> {
    Ok(Json(service.session(&secret).await?))
}

#[utoipa::path(get, tag = "contracts", operation_id = "get_contract_signing_document", path = "/contracts/signing/documents/{document}",
    params(("document" = Uuid, Path, description = "One of the packet's documents"), ("x-macro-signing-link" = String, Header, description = "The signing link's secret")),
    responses((status = 200, body = PdfBytes, content_type = "application/pdf"), (status = 404, body = ErrorResponse), (status = 429)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn read_document(
    State(service): Service,
    LinkSecret(secret): LinkSecret,
    Path(document): Path<Uuid>,
) -> Result<Response, ApiError> {
    let bytes = service
        .session_document(&secret, DocumentId(document))
        .await?;
    Ok(([(CONTENT_TYPE, PDF_CONTENT_TYPE)], bytes).into_response())
}

#[utoipa::path(post, tag = "contracts", operation_id = "record_contract_signing_view", path = "/contracts/signing/view",
    params(("x-macro-signing-link" = String, Header, description = "The signing link's secret")),
    responses((status = 204), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse), (status = 429)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn record_view(
    State(service): Service,
    LinkSecret(secret): LinkSecret,
    Trace(trace): Trace,
) -> Result<StatusCode, ApiError> {
    service.record_view(&secret, trace).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, tag = "contracts", operation_id = "accept_contract_signing_disclosure", path = "/contracts/signing/disclosure",
    params(("x-macro-signing-link" = String, Header, description = "The signing link's secret")),
    responses((status = 204), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse), (status = 429)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn accept_disclosure(
    State(service): Service,
    LinkSecret(secret): LinkSecret,
) -> Result<StatusCode, ApiError> {
    service.accept_disclosure(&secret).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, tag = "contracts", operation_id = "sign_contract_packet", path = "/contracts/signing/sign",
    params(("x-macro-signing-link" = String, Header, description = "The signing link's secret")),
    request_body = SigningInput,
    responses((status = 200, body = SigningSession), (status = 400, body = ErrorResponse), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse), (status = 413, body = ErrorResponse), (status = 429)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn sign(
    State(service): Service,
    LinkSecret(secret): LinkSecret,
    Trace(trace): Trace,
    Json(input): Json<SigningInput>,
) -> Result<Json<SigningSession>, ApiError> {
    Ok(Json(service.sign(&secret, input, trace).await?))
}

#[utoipa::path(post, tag = "contracts", operation_id = "decline_contract_packet", path = "/contracts/signing/decline",
    params(("x-macro-signing-link" = String, Header, description = "The signing link's secret")),
    request_body = ReasonBody,
    responses((status = 204), (status = 400, body = ErrorResponse), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse), (status = 429)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn decline(
    State(service): Service,
    LinkSecret(secret): LinkSecret,
    Json(body): Json<ReasonBody>,
) -> Result<StatusCode, ApiError> {
    service.decline(&secret, body.reason).await?;
    Ok(StatusCode::NO_CONTENT)
}
