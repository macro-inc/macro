#![deny(missing_docs)]
//! Macro's integrations: the apps and MCP servers a user connects, and how
//! agents, the sandbox proxy, imports and the web reach them.
//!
//! The three service traits ([`service::McpConnectionsService`],
//! [`service::ApiConnectionsService`], [`service::ConnectionManagementService`])
//! are the only way in, and [`service::Connectors`], built once per process by
//! `connectors_outbound::composition`, is their one implementation.
//!
//! This is the connectors domain, with no I/O: which connection counts for
//! each app, and the services that are the only way to use one. [`models`]
//! holds the public types, [`service`] the services, [`tools`] the tool
//! request/response types. The ports every source implements ([`ports`]) are
//! public only so the `connectors_*` crates can implement them; only those
//! crates name a source, and the proof handles have no public constructor.

pub mod catalog;
pub mod discovery;
pub mod models;
pub mod ports;
pub mod resolve;
pub mod service;
pub mod service_events;
pub mod sign_in;
pub mod tokens;
pub mod tools;
