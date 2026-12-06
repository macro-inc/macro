//! The MCP gateway over HTTP: one route that forwards a user's MCP traffic
//! to the vendor's server with their grant, or to Connect's own servers.

mod axum_router;
mod proxy;

pub use axum_router::{ApiConnectors, GatewayApi, GatewayState, gateway_router};
#[cfg(feature = "test-support")]
pub use proxy::RETRY_BODY_LIMIT;
pub use proxy::{domain_error, error};
