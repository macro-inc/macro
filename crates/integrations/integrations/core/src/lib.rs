#![deny(missing_docs)]
//! Macro's integrations: the apps and MCP servers a user connects, and how
//! agents, the sandbox proxy, imports and the web reach them.
//!
//! The service traits ([`service::McpConnectionsService`],
//! [`service::ApiConnectionsService`], [`service::ConnectionManagementService`],
//! [`discovery::ConnectorCatalogService`]) are the only way in, and
//! [`service::Connectors`], built once per process by `integration_catalog`,
//! is their one implementation.
//!
//! This is the integrations domain, with no I/O: which connection counts for
//! each app, where a new one goes, and the services that are the only way to
//! use one. [`models`] holds the public types, [`service`] the services,
//! [`tools`] the tool request/response types. The source contract
//! ([`source`]) and the other ports ([`ports`]) are public only so the
//! source crates (`crates/integrations/sources`) and `integration_catalog`
//! can implement them; only those crates name a source, nothing here
//! matches on one, and the proof handles have no public constructor.

pub mod catalog_admin;
pub mod discovery;
pub mod mcp_runtime;
pub mod models;
pub mod ports;
pub mod resolve;
pub mod served;
pub mod service;
pub mod serving;
pub mod source;
#[cfg(test)]
mod test_support;
pub mod tools;
