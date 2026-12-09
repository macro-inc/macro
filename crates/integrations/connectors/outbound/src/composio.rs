//! Composio as a source of connections: a user connects an app through one
//! of Composio's auth configs (Composio-managed OAuth apps), and Composio
//! keeps the grant.
//!
//! - Connecting: a connect link (`POST /api/v3.1/connected_accounts/link`)
//!   for the user's Composio id and the app's auth config opens Composio's
//!   hosted page ([`ConnectStep::OpenUrl`](connectors_core::models::ConnectStep));
//!   completing lists the user's active accounts under that auth config and
//!   keeps the newest. Nothing the browser reports is trusted.
//! - A connection is a row in `composio_connections` naming the auth config
//!   and connected account id; its grant follows the account's status at
//!   Composio (anything but active, or gone, needs reauth).
//! - API calls go through Composio's proxy (Composio keeps each to its
//!   toolkit's host); MCP through a tool router session pinned to the
//!   account and its toolkit, cached per process.
//! - Composio counts only with `connect-v2` and `composio` on, for the
//!   toolkits of the project's enabled auth configs, read from Composio
//!   ([`apps`]), and last in the shared source order, so never for an app
//!   another source serves.

pub(crate) mod api;
pub(crate) mod apps;
pub(crate) mod models;
pub(crate) mod repo;
pub(crate) mod source;

pub use api::ComposioConfig;
