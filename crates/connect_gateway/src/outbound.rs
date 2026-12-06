//! The gateway's client for vendors' MCP servers.

mod vendor_mcp;

pub use vendor_mcp::{ForwardedRequest, VendorAnswer, VendorMcp, error_kind};
