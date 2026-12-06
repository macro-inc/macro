//! The gateway's policy, free of HTTP: which server answers an app, what a
//! request body says, and the vendor call with its one replay after a 401.

pub mod models;
pub mod negotiation;
pub mod ports;
pub mod service;

pub use models::{
    ForwardBody, McpCall, McpMethod, McpRequest, ProxyError, RETRY_BODY_LIMIT, RefreshRetry, Route,
    VendorUnreachable,
};
pub use ports::VendorMcpPort;
pub use service::GatewayService;
