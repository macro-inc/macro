#![deny(missing_docs)]
//! The connector service's axum edge over `connector_core::ports::inbound`.
//!
//! Two routers, bound on separate listeners by the binary:
//!
//! - [`private_router`]: Macro's network only. `Connect`, `Connections` and
//!   the `Proxy` route; every request carries a Macro user token.
//! - [`public_router`]: the internet. The hosted connect page, the OAuth
//!   callback and the Client ID Metadata Document; no Macro token.
//!
//! # Private routes
//!
//! Every route takes the user only from `Authorization: Bearer <Macro token>`
//! (`MacroTokens::verify_caller`; in production the connector token), never
//! from a path, query or body. The proxy route passes the whole `Caller`
//! (agent, routine, token ID) to `Proxy::call_as` for the audit.
//!
//! | Route | Port | Body → response |
//! | --- | --- | --- |
//! | `GET /providers` | `Connect::providers` | → `Vec<Provider>` |
//! | `POST /connect/{provider}` | `Connect::begin`, a catalog provider | `ConnectOptions` → `ConnectSession` |
//! | `POST /connect` | `Connect::begin`, an MCP server by URL | `{"mcp_server": url, ...ConnectOptions}` → `ConnectSession` |
//! | `GET /sessions/{session}` | `Connect::session` | → `SessionOutcome` |
//! | `POST /sessions/{session}/confirm` | `Connect::confirm` | `{"code": "..."}` (the one-time code from Macro's callback) → `Connection` |
//! | `GET /connections` | `Connections::list` | → `Vec<Connection>` |
//! | `GET /connections/{id}` | `Connections::get` | → `Connection` |
//! | `DELETE /connections/{id}` | `Connections::disconnect` | → `{"revoke": RevokeOutcome}` (`revoked`, `not_revocable`, `failed`: what became of the grant at the provider; the connection is gone either way) |
//! | `ANY /connections/{id}/proxy/{path…}` | `Proxy::call` | the provider request as-is → the provider response, streamed |
//!
//! The proxy sends the path and query exactly as the caller encoded them; an
//! empty path (`/proxy`, `/proxy/`) is `/` (an MCP provider's endpoint).
//! `Base-Url-Override: https://host[/base]` (as in Nango) makes the URI
//! absolute; the edge only builds it, the core enforces `allowed_hosts`.
//! Never forwarded: `Authorization`, `Base-Url-Override`, `Host`,
//! `x-request-id`, trace context (`traceparent`, `tracestate`, `baggage`) and
//! hop-by-hop headers (with any the `Connection` header names). The request
//! body is read whole, up to [`EdgeState::max_request_bytes`] (413 over it).
//! The response streams through chunk by chunk, minus hop-by-hop headers and
//! any `connector-error` header the provider sent.
//!
//! # Public routes
//!
//! | Route | Port |
//! | --- | --- |
//! | `GET /connect/{session}` | `HostedFlow::page(Input::Start)` |
//! | `POST /connect/{session}`, a urlencoded form | `HostedFlow::page(Input::Form)`, every value a `Secret` |
//! | `GET /v1/oauth/callback` | `HostedFlow::callback(query)` |
//! | `GET /installed` | none: a static page ("Installed. You can close this tab and return to Macro."), where a marketplace install's stateless callback lands |
//! | `GET /v1/oauth/client-metadata.json` | [`ClientMetadata`] for the request's `Host` (or HTTP/2 authority), byte for byte, as `application/json` |
//! | `GET /v1/oauth/clients/{partition}/client-metadata.json` | the same for one of Macro Connect's per-customer CIMD clients (migrated grants hold that URL as their client ID) |
//!
//! `Step(Form)` renders an HTML form (every label, note and name escaped;
//! secret fields `type=password`). `Step(Redirect)` and `Done` are a 303,
//! except in answer to a form post: browsers hold a redirect after a form post
//! to the form page's `form-action 'self'`, which would block the provider's
//! consent page and Macro's callback, so a post gets a page that navigates by
//! meta refresh. A redirect to a non-http(s) URL is `Unavailable`. The hosted
//! page, callback and installed page, errors included, carry `Cache-Control: no-store`,
//! `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY`,
//! `X-Content-Type-Options: nosniff` and a CSP of `default-src 'none'`,
//! `form-action 'self'`, `frame-ancestors 'none'`, `base-uri 'none'`, with the
//! one stylesheet allowed by its sha256. Every public response (CIMD and the
//! router's 404s too) carries `Strict-Transport-Security: max-age=31536000`.
//! A form post from another site (`Sec-Fetch-Site` other than `same-origin`
//! or `none`, or without it an `Origin` whose host isn't the request's) is
//! refused as `Invalid` before the port is called.
//!
//! # Errors
//!
//! Every service error is a status, the `model::Error` as JSON and the
//! `connector-error` header (its value the error's kind, e.g. `needs_reauth`):
//! `NotFound` 404, `NeedsReauth` 409, `MissingScope` 403, `RateLimited` 429
//! with `Retry-After`, `Invalid` 400, `Unavailable` 503. A JSON body that
//! doesn't parse is `Invalid` with a fixed message (never serde's text, which
//! can quote the body). The hosted pages answer the same status and headers
//! with a small HTML page whose text is fixed per kind. A missing, malformed
//! or refused Macro token is 401 with `WWW-Authenticate: Bearer` and `Invalid`
//! as the body; only `Unavailable` from `MacroTokens::verify_caller` is answered as
//! itself (503).
//!
//! # Tracing
//!
//! The private router uses `macro_tower_layers`' request span and adopts the
//! caller's `traceparent`; the public one uses the same span but adopts no
//! remote parent, since anyone on the internet can send one. The request span
//! carries `connector.surface` (`private` or `public`), so APM splits the two.
//! Each port call gets a `connector.*` child span with its outcome.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::routing::{any, get, post};
use bytes::Bytes;
use connector_core::model::Result;
use connector_core::ports::inbound::{Connect, Connections, HostedFlow, Proxy};
use connector_core::ports::outbound::MacroTokens;
use connector_core::service::{ConnectorService, INSTALLED_PATH};

pub use connector_core as core;

mod error;
mod hosted;
mod private;
mod proxy;
mod surface;

#[cfg(test)]
mod test;

/// The largest proxied request body taken by default. Request bodies are held
/// in memory so the core can resend them on a retry.
pub const DEFAULT_MAX_REQUEST_BYTES: usize = 32 * 1024 * 1024;

/// A request slower than this to answer (to its response head) is logged.
const SLOW_REQUEST: Duration = Duration::from_secs(2);

/// Serves the Client ID Metadata Documents. No inbound port carries them, so
/// the edge takes them through this trait; `ConnectorService` implements it.
pub trait ClientMetadata: Send + Sync {
    /// The document for `host` (the request's `Host`), as bytes to serve
    /// unchanged: the shared one when `partition` is `None`, else the
    /// per-customer one Macro Connect served at
    /// `/v1/oauth/clients/{partition}/client-metadata.json` (migrated grants
    /// hold that URL as their client ID). `NotFound` for a host or partition
    /// the deployment doesn't serve.
    fn client_metadata_document(&self, host: &str, partition: Option<&str>) -> Result<Bytes>;
}

impl ClientMetadata for ConnectorService {
    fn client_metadata_document(&self, host: &str, partition: Option<&str>) -> Result<Bytes> {
        ConnectorService::client_metadata_document(self, host, partition)
    }
}

/// What both routers call.
#[derive(Clone)]
pub struct EdgeState {
    /// `Connect`: providers, begin, session.
    pub connect: Arc<dyn Connect>,
    /// `Connections`: list, get, disconnect.
    pub connections: Arc<dyn Connections>,
    /// `Proxy`: calls on a connection.
    pub proxy: Arc<dyn Proxy>,
    /// `HostedFlow`: the hosted connect page and the OAuth callback.
    pub hosted: Arc<dyn HostedFlow>,
    /// Verifies the Macro user token on every private route.
    pub tokens: Arc<dyn MacroTokens>,
    /// The Client ID Metadata Document.
    pub client_metadata: Arc<dyn ClientMetadata>,
    /// The largest proxied request body; a bigger one is answered 413.
    pub max_request_bytes: usize,
}

impl EdgeState {
    /// Every port from one service (in production, `ConnectorService`), with
    /// [`DEFAULT_MAX_REQUEST_BYTES`].
    pub fn new<S>(service: Arc<S>, tokens: Arc<dyn MacroTokens>) -> Self
    where
        S: Connect + Connections + Proxy + HostedFlow + ClientMetadata + 'static,
    {
        EdgeState {
            connect: service.clone(),
            connections: service.clone(),
            proxy: service.clone(),
            hosted: service.clone(),
            tokens,
            client_metadata: service,
            max_request_bytes: DEFAULT_MAX_REQUEST_BYTES,
        }
    }
}

/// The private API, for Macro's network only. Every route takes the Macro
/// user from `Authorization: Bearer <Macro token>` and nowhere else.
///
/// Adopts the caller's W3C trace context. Must be built inside a tokio
/// runtime (the tracing layer starts a starvation detector).
pub fn private_router(state: EdgeState) -> Router {
    Router::new()
        .route("/providers", get(private::providers))
        .route("/connect", post(private::begin_mcp_server))
        .route("/connect/{provider}", post(private::begin_provider))
        .route("/sessions/{session_code}", get(private::session))
        .route("/sessions/{session_code}/confirm", post(private::confirm))
        .route("/connections", get(private::list))
        .route(
            "/connections/{id}",
            get(private::get).delete(private::disconnect),
        )
        .route("/connections/{id}/proxy/", any(proxy::call_root))
        .nest(
            proxy::PREFIX,
            Router::new()
                .route("/", any(proxy::call))
                .route("/{*path}", any(proxy::call)),
        )
        .with_state(state)
        .layer(axum::middleware::map_request(surface::private))
        .layer(macro_tower_layers::MacroRequestIdAndTracingLayer::new(SLOW_REQUEST).into_inner())
}

/// The public surface: the hosted connect page, the OAuth callback and the
/// Client ID Metadata Document. No Macro user token: the session in the path
/// (or the `state` on a callback) identifies the flow.
///
/// Does not adopt a caller's trace context: anyone on the internet can send one.
pub fn public_router(state: EdgeState) -> Router {
    let hosted_pages = Router::new()
        .route(
            "/connect/{session_code}",
            get(hosted::open).post(hosted::submit),
        )
        .route("/v1/oauth/callback", get(hosted::callback))
        .route(INSTALLED_PATH, get(hosted::installed))
        .route_layer(axum::middleware::map_response(hosted::security_headers));

    Router::new()
        .merge(hosted_pages)
        .route(
            "/v1/oauth/client-metadata.json",
            get(hosted::client_metadata),
        )
        .route(
            "/v1/oauth/clients/{partition}/client-metadata.json",
            get(hosted::partition_client_metadata),
        )
        .with_state(state)
        .layer(axum::middleware::map_response(
            hosted::strict_transport_security,
        ))
        .layer(axum::middleware::map_request(surface::public))
        .layer(
            tower_http::trace::TraceLayer::new_for_http()
                .make_span_with(macro_tower_layers::MakeHttpRequestSpan)
                .on_request(())
                .on_response(macro_tower_layers::CustomOnResponse::new_with_threshold(
                    SLOW_REQUEST,
                ))
                .on_failure(macro_tower_layers::CustomOnFailure),
        )
}
