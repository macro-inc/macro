//! Composio as a source of connections: a user connects an app through one
//! of Composio's auth configs (Composio-managed OAuth apps), and Composio
//! keeps the grant.
//!
//! - Connecting: a connect link (`POST /api/v3.1/connected_accounts/link`)
//!   for the user's Composio id and the app's auth config opens Composio's
//!   hosted page ([`ConnectStep::OpenUrl`](connectors_core::models::ConnectStep)),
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
//! - Composio counts only with `connect-v2` and `composio` on, for the
//!   toolkits of the project's enabled auth configs, read from Composio
//!   ([`apps`]) under Macro's app ids, and last in the shared source order:
//!   never for an app the connector serves, and not for one Nango serves
//!   to a user on `nango`.

pub(crate) mod api;
pub(crate) mod apps;
pub(crate) mod links;
pub(crate) mod models;
pub(crate) mod repo;
pub(crate) mod source;

pub use api::ComposioConfig;
