//! Macro Connect's MCP gateway: forwards a user's MCP requests to the
//! vendor's own MCP server with the user's grant, refreshing once on a 401,
//! and hands apps whose connector is an API to Connect's own MCP servers.

#![deny(missing_docs)]

pub mod domain;
#[cfg(feature = "inbound")]
pub mod inbound;
#[cfg(feature = "outbound")]
pub mod outbound;
#[cfg(feature = "test-support")]
pub mod test_support;
