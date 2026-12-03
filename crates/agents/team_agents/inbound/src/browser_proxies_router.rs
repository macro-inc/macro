//! The operator's routes for the residential proxy pool, for internal
//! callers only (the internal API key): `teammates_admin proxies` calls
//! them, so the pool's sign-ins are encrypted with the service's own KMS
//! grant and the operator needs no AWS or database access.
//!
//! - `POST /internal/browser-proxies/import`: add or update proxies from a
//!   provider's list; answers what the import did.
//! - `GET /internal/browser-proxies/status`: the pool's counts.
//! - `POST /internal/browser-proxies/drain`: serve the waiting line now.
//!
//! Every answer is counts only. The list is never logged or echoed: a
//! refused list names line numbers, never their text.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::NaiveDate;
use model_error_response::ErrorResponse;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
};

use team_agents_core::browser_network::{ProxyCountry, ProxyScheme};
use team_agents_core::browser_proxies::{
    BrowserProxyService, ImportReport, PoolCounts, lapses_after, parse_proxy_list,
};
use team_agents_core::models::TeamAgentError;

#[cfg(test)]
mod test;

/// Router state.
pub struct BrowserProxiesRouterState<S, Auth> {
    /// The pool.
    pub service: Arc<S>,
    /// State for request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<S, Auth> Clone for BrowserProxiesRouterState<S, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<S, Auth> FromRef<BrowserProxiesRouterState<S, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &BrowserProxiesRouterState<S, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// The operator's pool routes, for internal callers only.
pub fn browser_proxies_router<S, Auth>(state: BrowserProxiesRouterState<S, Auth>) -> Router
where
    S: BrowserProxyService,
    Auth: MacroAuthorizationService,
{
    Router::new()
        .route("/internal/browser-proxies/import", post(import::<S, Auth>))
        .route("/internal/browser-proxies/status", get(status::<S, Auth>))
        .route("/internal/browser-proxies/drain", post(drain::<S, Auth>))
        .with_state(state)
}

/// A provider's list to import.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportRequest {
    /// Where the list's exit IPs are (ISO 3166-1 alpha-2, e.g. `US`).
    pub country: ProxyCountry,
    /// How to talk to the proxies.
    pub scheme: ProxyScheme,
    /// The last day (UTC) the provider serves them; they lapse after.
    #[serde(default)]
    pub expires: Option<NaiveDate>,
    /// The list's lines: `host:port:username:password` each, blank lines and
    /// `#` comments skipped.
    pub lines: Vec<String>,
}

impl ImportRequest {
    /// The lines as one list, wiped when dropped.
    fn list(self) -> Zeroizing<String> {
        let lines = Zeroizing::new(self.lines);
        Zeroizing::new(lines.join("\n"))
    }
}

/// What an import did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportView {
    /// Proxies in the list, repeats dropped.
    pub read: u32,
    /// New proxies.
    pub added: u32,
    /// Proxies whose sign-in, country or expiry changed.
    pub rotated: u32,
    /// Bad proxies listed again unchanged, healthy again.
    pub revived: u32,
    /// Proxies already in the pool, unchanged.
    pub unchanged: u32,
    /// Waiting agents served afterwards.
    pub assigned: u32,
}

impl ImportView {
    fn new(read: u32, report: ImportReport) -> Self {
        Self {
            read,
            added: report.added,
            rotated: report.rotated,
            revived: report.revived,
            unchanged: report.unchanged,
            assigned: report.assigned,
        }
    }
}

/// The pool's counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusView {
    /// Healthy, unlapsed proxies.
    pub usable: u32,
    /// Of those, leased.
    pub leased: u32,
    /// Of those, free.
    pub free: u32,
    /// Bad proxies.
    pub bad: u32,
    /// Proxies past their provider's expiry.
    pub lapsed: u32,
    /// Agents in line for a proxy.
    pub waiting: u32,
    /// Of those, the ones whose computer is asking now.
    pub waiting_asking: u32,
}

impl From<PoolCounts> for StatusView {
    fn from(counts: PoolCounts) -> Self {
        Self {
            usable: counts.usable,
            leased: counts.leased,
            free: counts.free(),
            bad: counts.bad,
            lapsed: counts.lapsed,
            waiting: counts.waiting,
            waiting_asking: counts.waiting_asking,
        }
    }
}

/// What a drain did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrainView {
    /// Waiting agents served.
    pub assigned: u32,
    /// The pool's counts afterwards.
    pub status: StatusView,
}

/// A refused request: a bad list or expiry (400), or the pool's error.
enum ProxiesHttpError {
    BadRequest(String),
    Service(TeamAgentError),
}

impl IntoResponse for ProxiesHttpError {
    fn into_response(self) -> Response {
        match self {
            Self::BadRequest(message) => (
                StatusCode::BAD_REQUEST,
                Json(ErrorResponse {
                    message: message.into(),
                }),
            )
                .into_response(),
            Self::Service(error) => crate::axum_router::TeamAgentApiError(error).into_response(),
        }
    }
}

#[tracing::instrument(
    name = "team_agents.browser_proxies.import_request",
    skip_all,
    fields(lines = request.lines.len(), country = %request.country, scheme = %request.scheme, read),
)]
async fn import<S: BrowserProxyService, Auth: MacroAuthorizationService>(
    State(state): State<BrowserProxiesRouterState<S, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Json(request): Json<ImportRequest>,
) -> Result<Json<ImportView>, ProxiesHttpError> {
    let (country, scheme) = (request.country, request.scheme);
    let expires_at =
        match request.expires {
            Some(last_day) => Some(lapses_after(last_day).ok_or_else(|| {
                ProxiesHttpError::BadRequest("expires is out of range".to_owned())
            })?),
            None => None,
        };
    let list = request.list();
    let proxies = parse_proxy_list(&list, country, scheme, expires_at)
        .map_err(|error| ProxiesHttpError::BadRequest(error.to_string()))?;
    let read = u32::try_from(proxies.len()).unwrap_or(u32::MAX);
    tracing::Span::current().record("read", read);
    let report = state
        .service
        .import(proxies)
        .await
        .map_err(ProxiesHttpError::Service)?;
    Ok(Json(ImportView::new(read, report)))
}

#[tracing::instrument(name = "team_agents.browser_proxies.status_request", skip_all)]
async fn status<S: BrowserProxyService, Auth: MacroAuthorizationService>(
    State(state): State<BrowserProxiesRouterState<S, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
) -> Result<Json<StatusView>, ProxiesHttpError> {
    let counts = state
        .service
        .counts()
        .await
        .map_err(ProxiesHttpError::Service)?;
    Ok(Json(counts.into()))
}

#[tracing::instrument(name = "team_agents.browser_proxies.drain_request", skip_all)]
async fn drain<S: BrowserProxyService, Auth: MacroAuthorizationService>(
    State(state): State<BrowserProxiesRouterState<S, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
) -> Result<Json<DrainView>, ProxiesHttpError> {
    let assigned = state
        .service
        .drain()
        .await
        .map_err(ProxiesHttpError::Service)?;
    let counts = state
        .service
        .counts()
        .await
        .map_err(ProxiesHttpError::Service)?;
    Ok(Json(DrainView {
        assigned,
        status: counts.into(),
    }))
}
