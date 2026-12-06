//! Who a customer-key request is, and what it counts for: authentication,
//! the verified-email gate, and metering.

use axum::{
    Json,
    extract::{FromRequestParts as _, MatchedPath, Path, Request, State},
    http::{Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use connect_client::wire::ErrorResponse;
use connect_core::domain::{
    Error,
    routes::{CONNECT_SESSIONS_ROUTE, MCP_ROUTE, TOKEN_ROUTE},
};
use uuid::Uuid;

use super::AccountsState;
use crate::domain::{UsageKind, service::error_kind};

/// The customer key a request authenticated with.
#[derive(Clone, Copy, Debug)]
pub struct ApiKeyId(pub Uuid);

fn usage_kind(method: &Method, route: Option<&str>) -> UsageKind {
    match route {
        Some(MCP_ROUTE) => UsageKind::McpRequest,
        Some(TOKEN_ROUTE) => UsageKind::TokenExport,
        Some(CONNECT_SESSIONS_ROUTE) if method == Method::POST => UsageKind::ConnectSession,
        _ => UsageKind::ApiRequest,
    }
}

/// Counts each successful request on the customer-key router, and the user of
/// a gateway request or token export as active this month. Runs inside
/// `customer_auth`. A count that can't be written is logged, never the
/// request's failure.
pub async fn meter(State(state): State<AccountsState>, request: Request, next: Next) -> Response {
    let key = request
        .extensions()
        .get::<Uuid>()
        .copied()
        .zip(request.extensions().get::<ApiKeyId>().copied());
    let route = request.extensions().get::<MatchedPath>().cloned();
    let kind = usage_kind(request.method(), route.as_ref().map(MatchedPath::as_str));
    let (mut parts, body) = request.into_parts();
    let user_id = match kind {
        UsageKind::McpRequest | UsageKind::TokenExport => {
            Path::<(String, String)>::from_request_parts(&mut parts, &())
                .await
                .ok()
                .map(|Path((user_id, _))| user_id)
        }
        UsageKind::ConnectSession | UsageKind::ApiRequest => None,
    };
    let response = next.run(Request::from_parts(parts, body)).await;
    if response.status().is_success()
        && let Some((customer_id, ApiKeyId(key_id))) = key
        && let Err(error) = state
            .accounts
            .record_usage(customer_id, key_id, kind, user_id.as_deref())
            .await
    {
        tracing::warn!(
            error.kind = error_kind(&error),
            %customer_id,
            kind = kind.as_str(),
            "usage was not recorded"
        );
    }
    response
}

/// Authenticates a customer key; the request carries its customer id,
/// key id and whether its email is still unproven.
pub async fn customer_auth(
    State(state): State<AccountsState>,
    mut request: Request,
    next: Next,
) -> Response {
    let Some(key) = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    match state.accounts.authenticate_key(key).await {
        Ok(key) if key.suspended => (
            StatusCode::FORBIDDEN,
            Json(ErrorResponse {
                error: "customer_suspended".to_owned(),
            }),
        )
            .into_response(),
        Ok(key) => {
            request.extensions_mut().insert(key.customer_id);
            request.extensions_mut().insert(ApiKeyId(key.key_id));
            request
                .extensions_mut()
                .insert(EmailUnverified(key.email_unverified));
            next.run(request).await
        }
        Err(Error::InvalidKey) => StatusCode::UNAUTHORIZED.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// Whether the authenticated customer still has to prove its email.
#[derive(Clone, Copy, Debug)]
pub struct EmailUnverified(bool);

/// Refuses a self-serve customer that hasn't proven its account email.
/// Runs inside `customer_auth`.
pub async fn require_verified_email(request: Request, next: Next) -> Response {
    match request.extensions().get::<EmailUnverified>() {
        Some(EmailUnverified(false)) => next.run(request).await,
        _ => (
            StatusCode::FORBIDDEN,
            Json(ErrorResponse {
                error: "email_unverified".to_owned(),
            }),
        )
            .into_response(),
    }
}
