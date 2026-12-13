#![recursion_limit = "256"]
//! Document storage service. The service binary and the OpenAPI generator both
//! link this library, so the service compiles once and caches as one rlib.

mod account_manager_notices;
mod agent_approvals_delivery;
mod api;
mod config;
mod db_pools;
mod external_chat;
mod imported_channel_updates;
mod mcp_subscription_sweep;
pub mod model;
mod outbound;
mod passwords_cleanup;
mod released_attachments;
mod rpc;
mod server;
mod service;
mod soup_source_items;
mod status_catalog_repoints;

/// The service's OpenAPI document, rendered by the `*_openapi` binary.
pub use api::swagger::ApiDoc;
pub use server::run;
