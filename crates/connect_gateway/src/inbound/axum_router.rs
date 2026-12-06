//! The gateway's route, and what it needs.

use std::sync::Arc;

use axum::{Router, extract::Request, response::Response, routing::post};
use connect_core::domain::{ports::Grants, routes::MCP_ROUTE};
use uuid::Uuid;

use super::proxy::{self, proxy};
use crate::outbound::VendorMcp;

/// Connect's own MCP servers, for apps whose connector is an API: the
/// gateway hands each such request to them.
#[async_trait::async_trait]
pub trait ApiConnectors: Send + Sync {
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
    pub apps: &'static [connect_registry::App],
    pub grants: Arc<dyn Grants>,
    pub mcp_http: VendorMcp,
    pub api_connectors: Arc<dyn ApiConnectors>,
}

/// The MCP gateway: `MCP_ROUTE` for POST, GET and DELETE.
pub fn gateway_router<S: Clone + Send + Sync + 'static>(state: GatewayState) -> Router<S> {
    Router::new()
        .route(MCP_ROUTE, post(proxy).get(proxy).delete(proxy))
        .with_state(state)
}

/// The gateway's OpenAPI paths.
#[derive(utoipa::OpenApi)]
#[openapi(paths(proxy::proxy))]
pub struct GatewayApi;
