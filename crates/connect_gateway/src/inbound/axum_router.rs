//! The gateway's route, and what it needs.

use std::sync::Arc;

use axum::{Router, extract::Request, response::Response, routing::post};
use connect_core::domain::{ports::Grants, routes::MCP_ROUTE};
use uuid::Uuid;

use super::proxy::{self, ProxyState, proxy};
use crate::{domain::GatewayService, outbound::VendorMcp};

/// Connect's own MCP servers, for apps whose connector is an API: the
/// gateway hands each such request to them.
#[async_trait::async_trait]
pub trait ApiConnectors: Send + Sync {
    /// Answers one MCP request for the user's connection to `app_id`.
    async fn serve(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        request: Request,
    ) -> Response;
}

/// What the gateway needs: the apps, the users' grants, a client for vendors'
/// MCP servers, and Connect's own.
#[derive(Clone)]
pub struct GatewayState {
    /// The catalog's apps.
    pub apps: &'static [connect_registry::App],
    /// The users' grants.
    pub grants: Arc<dyn Grants>,
    /// The client for vendors' MCP servers.
    pub mcp_http: VendorMcp,
    /// Connect's own MCP servers.
    pub api_connectors: Arc<dyn ApiConnectors>,
}

/// The MCP gateway: `MCP_ROUTE` for POST, GET and DELETE, over one
/// [`GatewayService`] built here.
pub fn gateway_router<S: Clone + Send + Sync + 'static>(state: GatewayState) -> Router<S> {
    let state = ProxyState {
        gateway: Arc::new(GatewayService::new(
            state.apps,
            state.grants,
            state.mcp_http,
        )),
        api_connectors: state.api_connectors,
    };
    Router::new()
        .route(MCP_ROUTE, post(proxy).get(proxy).delete(proxy))
        .with_state(state)
}

/// The gateway's OpenAPI paths.
#[derive(utoipa::OpenApi)]
#[openapi(paths(proxy::proxy))]
pub struct GatewayApi;
