#![deny(missing_docs)]
//! Composio as a source of connections: a user connects an app through one
//! of Composio's auth configs (Composio-managed OAuth apps), and Composio
//! keeps the grant.
//!
//! - Connecting: a connect link (`POST /api/v3.1/connected_accounts/link`)
//!   for the user's Composio id and the app's auth config opens Composio's
//!   hosted page ([`ConnectStep::OpenUrl`](integrations_core::models::ConnectStep)),
//!   and the account Composio made for the link is kept in Redis
//!   ([`links`]); completing lists the user's active accounts under that
//!   auth config and keeps only that one (or, when Composio named none, the
//!   newest made since the link). Nothing the browser reports is trusted.
//! - A connection is a row in `composio_connections` naming the auth config
//!   and connected account id; its grant follows the account's status at
//!   Composio (anything but active, or gone, needs reauth).
//! - API calls go through Composio's proxy (Composio keeps each to its
//!   toolkit's host); MCP through a tool router session pinned to the
//!   account and its toolkit, cached per process.
//! - Composio serves what the catalog's `composio` rows say (its source's
//!   status included); its own list, the toolkits of the project's enabled
//!   auth configs read from Composio ([`apps`]), only checks that a row's
//!   toolkit is there.
//! - Rows keep the app id a connect was made for (`app_slug`, the
//!   connection's handle); the catalog's `source_app` is the toolkit.

pub(crate) mod api;
pub(crate) mod apps;
pub(crate) mod links;
pub(crate) mod models;
pub(crate) mod repo;
pub(crate) mod source;

pub use api::{ComposioClient, ComposioConfig};
pub use apps::ComposioAppCatalog;
pub use links::RedisLinks;
pub use repo::ComposioRepo;
pub use source::{ComposioSource, ComposioVendor, ID, INFO};
